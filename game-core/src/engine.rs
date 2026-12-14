use crate::commands::{
    apply, edge_ticks, embark_ticks_for, shortest_distance_km, Command, CommandError,
};
use crate::model::*;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

mod air;
mod air_intercept;
mod combat;
mod conquest;
pub(crate) mod economy;
mod movement;
mod ordnance;
#[cfg(test)]
mod tests;

use air::{passive_aa_defense, resolve_air_mission_arrival, start_air_return_or_crash};
use combat::{combat, missiles};
use conquest::{capture, check_victory};
pub(crate) use economy::province_income_and_unit_upkeep;
use economy::{construction, economy_and_supply, production, research};
use movement::movement;

/// Intervalo padrão de renda (também configurável via `GameConfig::income_interval`).
pub const INCOME_INTERVAL: u64 = 10;

fn force_edge_position(state: &GameState, army: &Army) -> Option<((ProvinceId, ProvinceId), u32)> {
    let movement = army.movement.as_ref()?;
    let next = *movement.path.front()?;
    let edge_km = movement.leg_km(&state.provinces, army.location)?;
    let total = movement.ticks_total.max(1);
    let elapsed = total.saturating_sub(movement.ticks_left.min(total));
    let traveled = ((u64::from(edge_km) * u64::from(elapsed)) / u64::from(total)) as u32;
    let edge = if army.location < next {
        (army.location, next)
    } else {
        (next, army.location)
    };
    let from_first = if army.location == edge.0 {
        traveled
    } else {
        edge_km.saturating_sub(traveled)
    };
    Some((edge, from_first))
}

fn force_position_anchors(state: &GameState, army: &Army) -> Vec<(ProvinceId, u32)> {
    let Some(movement) = army.movement.as_ref() else {
        return vec![(army.location, 0)];
    };
    let Some(&next) = movement.path.front() else {
        return vec![(army.location, 0)];
    };
    let Some(edge_km) = movement.leg_km(&state.provinces, army.location) else {
        return vec![(army.location, 0)];
    };
    let total = movement.ticks_total.max(1);
    let elapsed = total.saturating_sub(movement.ticks_left.min(total));
    let traveled = ((u64::from(edge_km) * u64::from(elapsed)) / u64::from(total)) as u32;
    vec![
        (army.location, traveled),
        (next, edge_km.saturating_sub(traveled)),
    ]
}

/// Distância entre as posições interpoladas de dois exércitos. No mesmo trecho,
/// usa diretamente a diferença entre os marcadores; em trechos distintos, usa
/// a menor combinação entre as extremidades e a malha de províncias.
fn army_distance_km(state: &GameState, first: &Army, second: &Army) -> Option<u32> {
    if let (Some((first_edge, first_pos)), Some((second_edge, second_pos))) = (
        force_edge_position(state, first),
        force_edge_position(state, second),
    ) {
        if first_edge == second_edge {
            return Some(first_pos.abs_diff(second_pos));
        }
    }
    force_position_anchors(state, first)
        .into_iter()
        .flat_map(|(first_anchor, first_offset)| {
            force_position_anchors(state, second)
                .into_iter()
                .filter_map(move |(second_anchor, second_offset)| {
                    shortest_distance_km(&state.provinces, first_anchor, second_anchor).map(
                        |between| {
                            first_offset
                                .saturating_add(between)
                                .saturating_add(second_offset)
                        },
                    )
                })
        })
        .min()
}

/// Províncias que podem estar dentro do raio de uma força, considerando sua
/// posição atual no trecho. A busca para assim que ultrapassa o alcance, em vez
/// de percorrer o mapa inteiro.
fn provinces_in_army_range(state: &GameState, army: &Army, range_km: u32) -> BTreeSet<ProvinceId> {
    let max_id = state.provinces.keys().next_back().copied().unwrap_or(0) as usize;
    let mut distances = vec![u32::MAX; max_id + 1];
    let mut reached = BTreeSet::new();
    let mut heap: BinaryHeap<Reverse<(u32, ProvinceId)>> = BinaryHeap::new();
    for (anchor, offset) in force_position_anchors(state, army) {
        let idx = anchor as usize;
        if idx <= max_id && offset <= range_km && offset < distances[idx] {
            distances[idx] = offset;
            reached.insert(anchor);
            heap.push(Reverse((offset, anchor)));
        }
    }
    while let Some(Reverse((distance, province_id))) = heap.pop() {
        let idx = province_id as usize;
        if distance > range_km || idx > max_id || distance > distances[idx] {
            continue;
        }
        let Some(province) = state.provinces.get(&province_id) else {
            continue;
        };
        for neighbor in &province.neighbors {
            let nb_idx = neighbor.id as usize;
            if nb_idx > max_id {
                continue;
            }
            let next = distance.saturating_add(neighbor.km);
            if next <= range_km && next < distances[nb_idx] {
                distances[nb_idx] = next;
                reached.insert(neighbor.id);
                heap.push(Reverse((next, neighbor.id)));
            }
        }
    }
    reached
}

/// Repara partidas antigas nas quais unidades terrestres, navais e aéreas foram
/// gravadas dentro do mesmo exército. Cada domínio volta a ter um exército
/// próprio, mantendo dono, posição e ordem de movimento.
fn split_mixed_domain_armies(state: &mut GameState) {
    let army_ids: Vec<ArmyId> = state.armies.keys().copied().collect();
    let mut next_army_id = state
        .next_army_id
        .max(state.armies.keys().next_back().copied().unwrap_or(0) + 1)
        .max(1);
    let mut additions = Vec::new();

    for army_id in army_ids {
        let Some(source) = state.armies.get(&army_id).cloned() else {
            continue;
        };
        let mut by_domain: BTreeMap<UnitDomain, Vec<UnitId>> = BTreeMap::new();
        for unit_id in &source.units {
            if let Some(unit) = state.units.get(unit_id) {
                by_domain
                    .entry(unit.kind.domain())
                    .or_default()
                    .push(*unit_id);
            }
        }
        if by_domain.len() <= 1 {
            continue;
        }

        let keep_domain = if by_domain.contains_key(&UnitDomain::Land) {
            UnitDomain::Land
        } else if by_domain.contains_key(&UnitDomain::Naval) {
            UnitDomain::Naval
        } else {
            UnitDomain::Air
        };

        for (domain, units) in by_domain {
            let mut separated = source.clone();
            separated.units = units;
            match domain {
                UnitDomain::Land => {
                    separated.home_base = None;
                    separated.air_mission = None;
                    separated.bombard_target = None;
                }
                UnitDomain::Naval => {
                    separated.home_base = None;
                    separated.air_mission = None;
                    separated.amphibious = AmphibiousState::OnLand;
                    separated.embark_canceling = false;
                }
                UnitDomain::Air => {
                    if separated.home_base.is_none() {
                        separated.home_base = Some(separated.location);
                    }
                    separated.bombard_target = None;
                    separated.amphibious = AmphibiousState::OnLand;
                    separated.embark_canceling = false;
                }
            }

            if domain == keep_domain {
                separated.id = army_id;
                state.armies.insert(army_id, separated);
            } else {
                separated.id = next_army_id;
                next_army_id += 1;
                additions.push(separated);
            }
        }
    }

    for army in additions {
        state.armies.insert(army.id, army);
    }
    state.next_army_id = state.next_army_id.max(next_army_id);
}

/// Avança o mundo em 1 tick.
/// Ordem: economia/suprimento/moral, construções, pesquisa, produção, movimento/aéreo,
/// mísseis, combate/bombardeio naval, conquista/ocupação, vitória.
pub fn tick(state: &mut GameState) {
    split_mixed_domain_armies(state);
    if state.finished {
        return;
    }
    state.tick += 1;
    occupation_and_recon_decay(state);
    economy_and_supply(state);
    construction(state);
    ordnance::production(state);
    research(state);
    production(state);
    movement(state);
    missiles(state);
    combat(state);
    capture(state);
    state.sample_boss_air_detection();
    check_victory(state);
}

fn occupation_and_recon_decay(state: &mut GameState) {
    // Expira revelações de reconhecimento/espionagem vencidas.
    let now = state.tick;
    for pl in state.players.values_mut() {
        pl.recon_reveals.retain(|_, &mut until| until > now);
    }

    // Decrementa ticks de ocupação (mais rápido com guarnição amiga presente na província).
    let mut garrisoned: BTreeSet<(ProvinceId, PlayerId)> = BTreeSet::new();
    for u in state.units.values() {
        garrisoned.insert((u.location, u.owner));
    }
    let contested = contested_provinces(state);
    let low_thresh = state.config.low_morale_uprising_threshold;

    let mut revolted_provs: Vec<ProvinceId> = Vec::new();
    for p in state.provinces.values_mut() {
        if p.is_sea {
            continue;
        }
        let Some(owner) = p.owner else {
            p.occupation_ticks = 0;
            continue;
        };
        if contested.contains(&p.id) {
            continue;
        }
        let has_garrison = garrisoned.contains(&(p.id, owner));
        if p.occupation_ticks > 0 {
            let step = if has_garrison { 2 } else { 1 };
            p.occupation_ticks = p.occupation_ticks.saturating_sub(step);
            // Revolta em província recém-ocupada sem guarnição se moral cair abaixo do limite.
            if !has_garrison && p.morale < low_thresh {
                p.owner = None;
                p.occupation_ticks = 0;
                p.morale = 50;
                revolted_provs.push(p.id);
            }
        }
    }
    if !revolted_provs.is_empty() {
        state
            .production
            .retain(|o| !revolted_provs.contains(&o.province));
        state
            .constructions
            .retain(|c| !revolted_provs.contains(&c.province));
    }
}

fn has_hostiles(state: &GameState, owners: &BTreeSet<PlayerId>) -> bool {
    for &a in owners {
        for &b in owners {
            if !state.are_allied(a, b) {
                return true;
            }
        }
    }
    false
}

fn embarked_units(state: &GameState) -> BTreeSet<UnitId> {
    state
        .armies
        .values()
        .filter(|army| army.amphibious != AmphibiousState::OnLand)
        .flat_map(|army| army.units.iter().copied())
        .collect()
}

fn contested_provinces(state: &GameState) -> BTreeSet<ProvinceId> {
    let airborne: BTreeSet<_> = state
        .armies
        .values()
        .filter(|army| army.air_mission.is_some())
        .flat_map(|army| army.units.iter().copied())
        .collect();
    let mut owners_by_prov: BTreeMap<ProvinceId, BTreeSet<PlayerId>> = BTreeMap::new();
    for u in state.units.values() {
        if u.hp <= 0
            || (u.kind == UnitKind::Aircraft && airborne.contains(&u.id))
            || u.movement.as_ref().is_some_and(Movement::is_between_nodes)
        {
            continue;
        }
        owners_by_prov
            .entry(u.location)
            .or_default()
            .insert(u.owner);
    }
    owners_by_prov
        .into_iter()
        .filter(|(_, owners)| has_hostiles(state, owners))
        .map(|(pid, _)| pid)
        .collect()
}

fn prune_dead_units_and_empty_armies(state: &mut GameState) {
    let losses: Vec<_> = state
        .units
        .values()
        .filter(|unit| unit.hp <= 0)
        .map(|unit| (unit.id, unit.owner, unit.location))
        .collect();
    for (id, owner, province) in losses {
        let prefix = format!("#{id} · ");
        let reported = state.players.get(&owner).is_some_and(|player| {
            player
                .intel_reports
                .iter()
                .rev()
                .take_while(|report| report.tick == state.tick)
                .any(|report| {
                    report.category == "Baixa Própria" && report.detail.starts_with(&prefix)
                })
        });
        if !reported {
            state.push_intel_report(owner, province, "Baixa Própria", false, format!("#{id}"));
        }
    }
    state.units.retain(|_, u| u.hp > 0);
    let alive = &state.units;
    for army in state.armies.values_mut() {
        army.units.retain(|uid| alive.contains_key(uid));
    }
    state.armies.retain(|_, a| !a.units.is_empty());
}

fn apply_combat_damage(
    state: &mut GameState,
    unit_id: UnitId,
    damage: i32,
    province: ProvinceId,
    attackers: impl IntoIterator<Item = (PlayerId, Option<ArmyId>)>,
) {
    let Some(unit) = state.units.get(&unit_id) else {
        return;
    };
    let hp_before = unit.hp;
    if hp_before <= 0 || damage <= 0 {
        return;
    }
    let hp_after = hp_before.saturating_sub(damage);
    let hp_lost = hp_before - hp_after.max(0);
    let owner = unit.owner;
    let lethal = hp_after <= 0;
    let mut hostile = attackers
        .into_iter()
        .filter(|(attacker, _)| !state.are_allied(*attacker, owner));
    let source = hostile.next();
    let attackers = if lethal {
        source.into_iter().chain(hostile).collect::<BTreeSet<_>>()
    } else {
        BTreeSet::new()
    };
    let air_source = source.and_then(|(player, army)| Some((player, army?)));
    let army = if lethal {
        state.army_of_unit(unit_id)
    } else {
        None
    };
    if lethal && !attackers.is_empty() {
        let name = state
            .unit_definition_id(unit_id)
            .and_then(|id| state.config.unit_definitions.get(id))
            .map(|definition| definition.name.as_str())
            .unwrap_or(match unit.kind {
                UnitKind::Infantry => "Infantaria",
                UnitKind::Mechanized => "Brigada mecanizada",
                UnitKind::Tank => "Blindado",
                UnitKind::Artillery => "Artilharia",
                UnitKind::AntiAir => "Antiaérea",
                UnitKind::Aircraft => "Aeronave",
                UnitKind::Navy => "Embarcação",
            });
        let army_label = army
            .map(|id| format!(" · Exército #{id}"))
            .unwrap_or_default();
        let identified = format!("#{unit_id} · {name}{army_label} · −{hp_lost} HP");
        let viewers: BTreeSet<_> = attackers.into_iter().map(|(p, _)| p).collect();
        for viewer in viewers {
            let visible = state.visible_for(viewer).units.contains_key(&unit_id);
            let detail = if visible {
                identified.clone()
            } else {
                format!("Unidade não identificada · −{hp_lost} HP")
            };
            state.push_intel_report(viewer, province, "Baixa Inimiga", true, detail);
        }
        state.push_intel_report(owner, province, "Baixa Própria", false, identified);
    }
    state.record_air_damage(unit_id, hp_lost as u64, air_source);
    if let Some(unit) = state.units.get_mut(&unit_id) {
        unit.hp = hp_after;
    }
    if !lethal {
        let until = state
            .tick
            .saturating_add(u64::from(state.config.combat_recovery_delay_ticks));
        state.recovery_blocked_until.insert(unit_id, until);
    }
}
