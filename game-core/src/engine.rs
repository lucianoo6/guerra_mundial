use crate::commands::{
    air_direct_ticks, apply, army_edge_ticks_for_player, edge_ticks, embark_ticks_for,
    shortest_distance_km, Command, CommandError,
};
use crate::model::*;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

mod air_intercept;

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
    research(state);
    production(state);
    movement(state);
    missiles(state);
    combat(state);
    capture(state);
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

fn contested_provinces(state: &GameState) -> BTreeSet<ProvinceId> {
    let mut owners_by_prov: BTreeMap<ProvinceId, BTreeSet<PlayerId>> = BTreeMap::new();
    for u in state.units.values() {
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

/// Conjunto de províncias com linha de suprimento ativa para o jogador.
fn supplied_provinces(
    state: &GameState,
    player: PlayerId,
    contested: &BTreeSet<ProvinceId>,
) -> BTreeSet<ProvinceId> {
    let mut seeds: Vec<ProvinceId> = state
        .players
        .get(&player)
        .map(|pl| {
            pl.core_provinces
                .iter()
                .copied()
                .filter(|pid| {
                    !contested.contains(pid)
                        && state
                            .provinces
                            .get(pid)
                            .is_some_and(|p| p.owner == Some(player))
                })
                .collect()
        })
        .unwrap_or_default();

    // Depósitos de suprimento operacionais (J5) atuam como centros avançados de abastecimento.
    for p in state.provinces.values() {
        if p.owner == Some(player) && !contested.contains(&p.id) {
            let has_hub = p
                .buildings
                .values()
                .any(|b| b.hp > 0 && state.config.building(b.kind).is_supply_hub);
            if has_hub && !seeds.contains(&p.id) {
                seeds.push(p.id);
            }
        }
    }

    // Fallback caso o jogador tenha perdido todas as províncias iniciais.
    if seeds.is_empty() {
        seeds = state
            .provinces
            .values()
            .filter(|p| p.owner == Some(player) && !contested.contains(&p.id))
            .map(|p| p.id)
            .collect();
    }

    let max_id = state.provinces.keys().next_back().copied().unwrap_or(0) as usize;
    let mut visited = vec![false; max_id + 1];
    let mut reached = BTreeSet::new();
    let mut queue = VecDeque::new();
    for s in seeds {
        let idx = s as usize;
        if idx <= max_id && !visited[idx] {
            visited[idx] = true;
            reached.insert(s);
            queue.push_back(s);
        }
    }
    while let Some(cur) = queue.pop_front() {
        let Some(p) = state.provinces.get(&cur) else {
            continue;
        };
        let cur_has_port = !p.is_sea && p.has_operational_building(BuildingKind::Port);
        for nb in &p.neighbors {
            let nb_idx = nb.id as usize;
            if nb_idx > max_id || visited[nb_idx] || contested.contains(&nb.id) {
                continue;
            }
            let Some(np) = state.provinces.get(&nb.id) else {
                continue;
            };
            let can_propagate = if np.is_sea {
                // Suprimento marítimo propaga a partir de Porto operacional ou entre zonas marítimas livres.
                p.is_sea || cur_has_port
            } else if p.is_sea {
                // Do mar para terra: exige província aliada com Porto operacional.
                np.owner.is_some_and(|o| state.are_allied(player, o))
                    && np.has_operational_building(BuildingKind::Port)
            } else {
                // Terra para terra: província aliada.
                np.owner.is_some_and(|o| state.are_allied(player, o))
            };
            if can_propagate {
                visited[nb_idx] = true;
                reached.insert(nb.id);
                queue.push_back(nb.id);
            }
        }
    }
    reached
}

fn prune_dead_units_and_empty_armies(state: &mut GameState) {
    state.units.retain(|_, u| u.hp > 0);
    let alive = &state.units;
    for army in state.armies.values_mut() {
        army.units.retain(|uid| alive.contains_key(uid));
    }
    state.armies.retain(|_, a| !a.units.is_empty());
}

fn economy_and_supply(state: &mut GameState) {
    let interval = state.config.income_interval.max(1);
    if !state.tick.is_multiple_of(interval) {
        return;
    }

    let mut gains: BTreeMap<PlayerId, Resources> = BTreeMap::new();
    for p in state.provinces.values() {
        if p.is_sea {
            continue;
        }
        if let Some(owner) = p.owner {
            let mut raw = p.income;
            for b in p.buildings.values() {
                if b.hp > 0 {
                    raw.add(state.config.building(b.kind).income_bonus);
                }
            }
            // J8: renda efetiva escalada pela moral local (e reduzida pela metade sob ocupação).
            // Usa arredondamento para o inteiro mais próximo para não zerar províncias com renda 1.
            let morale_pct = i64::from(p.morale.max(10));
            let occ_div = if p.occupation_ticks > 0 { 200 } else { 100 };
            let scaled = Resources {
                money: (raw.money * morale_pct + occ_div / 2) / occ_div,
                metal: (raw.metal * morale_pct + occ_div / 2) / occ_div,
                oil: ((raw.oil * morale_pct + occ_div / 2) / occ_div).saturating_mul(1_000),
            };
            gains.entry(owner).or_default().add(scaled);
        }
    }

    let mut upkeeps: BTreeMap<PlayerId, Resources> = BTreeMap::new();
    for u in state.units.values() {
        let mut up = state.stats_for_unit(u).upkeep;
        // Combustível é gasto durante deslocamentos, não como manutenção passiva.
        up.oil = 0;
        upkeeps.entry(u.owner).or_default().add(up);
    }

    let mut upkeep_shortfall: BTreeSet<PlayerId> = BTreeSet::new();
    let player_ids: Vec<PlayerId> = state.players.keys().copied().collect();
    let refining_caps: BTreeMap<PlayerId, RefiningCapabilities> = player_ids
        .iter()
        .map(|&pid| (pid, state.refining_capabilities_for(pid)))
        .collect();
    let refining_cfg = state.config.refining.clone();
    for (&pid, pl) in state.players.iter_mut() {
        if let Some(g) = gains.get(&pid) {
            pl.resources.add(*g);
        }
        if let Some(up) = upkeeps.get(&pid) {
            if !pl.resources.sub_upkeep(up) {
                upkeep_shortfall.insert(pid);
            }
        }
        // Refino automático: consome diretamente do estoque de petróleo bruto (até `barrels_per_cycle`),
        // preservando uma reserva estratégica mínima de 10 barris para indústria/pesquisa.
        if let Some(&caps) = refining_caps.get(&pid) {
            let eff_g = if pl.refining.auto_ground {
                i64::from(pl.refining.ground_rate_pct.min(100))
            } else {
                0
            };
            let eff_a = if pl.refining.auto_aviation && caps.can_aviation {
                i64::from(pl.refining.aviation_rate_pct.min(100))
            } else {
                0
            };
            let eff_b = if pl.refining.auto_byproducts && caps.can_byproducts {
                i64::from(pl.refining.byproducts_rate_pct.min(100))
            } else {
                0
            };
            let max_rate = eff_g.max(eff_a).max(eff_b);
            if max_rate > 0 {
                let lpb = i64::from(caps.liters_per_barrel);
                let max_batch =
                    lpb.saturating_mul(i64::from(refining_cfg.barrels_per_cycle.max(1)));
                let desired_crude = (max_batch.saturating_mul(max_rate)) / 100;
                let strategic_reserve = lpb.saturating_mul(10);
                let available_stock = pl.resources.oil.saturating_sub(strategic_reserve).max(0);
                let crude = desired_crude.min(available_stock);
                if crude > 0 {
                    pl.resources.oil -= crude;
                    if eff_g > 0 {
                        let g_liters = (crude
                            .saturating_mul(i64::from(caps.ground_pct))
                            .saturating_mul(eff_g))
                            / (100 * max_rate);
                        pl.fuel_ground = pl.fuel_ground.saturating_add(g_liters);
                    }
                    if eff_a > 0 {
                        let a_liters = (crude
                            .saturating_mul(i64::from(caps.aviation_pct))
                            .saturating_mul(eff_a))
                            / (100 * max_rate);
                        pl.fuel_aviation = pl.fuel_aviation.saturating_add(a_liters);
                    }
                    if eff_b > 0 {
                        let by_liters = (crude
                            .saturating_mul(i64::from(caps.byproducts_pct))
                            .saturating_mul(eff_b))
                            / (100 * max_rate);
                        let money_gain = by_liters
                            .saturating_mul(i64::from(refining_cfg.byproduct_money_per_liter_milli))
                            .saturating_mul(100 + i64::from(caps.byproduct_bonus_pct))
                            / 100_000;
                        pl.resources.money = pl.resources.money.saturating_add(money_gain);
                    }
                }
            }
        }
    }

    // Atualiza linha de suprimento por exército (e unidades soltas legadas) e aplica atrito.
    let contested = contested_provinces(state);

    // J8: recupera moral em províncias pacíficas cujo dono não está falido.
    let rec = state.config.morale_recovery_per_interval;
    if rec > 0 {
        for p in state.provinces.values_mut() {
            if !p.is_sea && !contested.contains(&p.id) {
                if let Some(owner) = p.owner {
                    if !upkeep_shortfall.contains(&owner) {
                        p.morale = p.morale.saturating_add(rec).min(100);
                    }
                }
            }
        }
    }
    let mut supply_nets: BTreeMap<PlayerId, BTreeSet<ProvinceId>> = BTreeMap::new();
    for &pid in state.players.keys() {
        supply_nets.insert(pid, supplied_provinces(state, pid, &contested));
    }

    let is_supplied = |owner: PlayerId, loc: ProvinceId| -> bool {
        if let Some(net) = supply_nets.get(&owner) {
            let in_net = net.contains(&loc);
            let adj_to_net = state
                .provinces
                .get(&loc)
                .is_some_and(|p| p.neighbors.iter().any(|nb| net.contains(&nb.id)));
            in_net || adj_to_net
        } else {
            false
        }
    };

    let attrition = state.config.unsupplied_attrition;
    let heal = state.config.base_heal_per_interval;
    let mut in_army: BTreeSet<UnitId> = BTreeSet::new();
    let army_updates: Vec<(ArmyId, PlayerId, ProvinceId, bool, bool, Vec<UnitId>)> = state
        .armies
        .values()
        .map(|a| {
            (
                a.id,
                a.owner,
                a.location,
                is_supplied(a.owner, a.location),
                a.movement.is_none() && a.air_mission.is_none() && !contested.contains(&a.location),
                a.units.clone(),
            )
        })
        .collect();

    for (aid, owner, loc, sup, can_heal_pos, members) in army_updates {
        if let Some(a) = state.armies.get_mut(&aid) {
            a.supplied = sup;
        }
        let prov_ref = state.provinces.get(&loc);
        let land_base_ok = prov_ref.is_some_and(|p| {
            !p.is_sea
                && p.owner.is_some_and(|o| state.are_allied(owner, o))
                && (p.has_operational_building(BuildingKind::SupplyDepot)
                    || state
                        .players
                        .get(&owner)
                        .is_some_and(|pl| pl.core_provinces.contains(&loc)))
        });
        let air_base_ok = prov_ref.is_some_and(|p| {
            !p.is_sea
                && p.owner.is_some_and(|o| state.are_allied(owner, o))
                && p.has_operational_building(BuildingKind::Airbase)
        });
        let naval_base_ok = prov_ref.is_some_and(|p| {
            if !p.is_sea {
                p.owner.is_some_and(|o| state.are_allied(owner, o))
                    && p.has_operational_building(BuildingKind::Port)
            } else {
                p.neighbors.iter().any(|nb| {
                    state.provinces.get(&nb.id).is_some_and(|np| {
                        !np.is_sea
                            && np.owner.is_some_and(|o| state.are_allied(owner, o))
                            && np.has_operational_building(BuildingKind::Port)
                    })
                })
            }
        });
        for uid in members {
            in_army.insert(uid);
            let max_hp = state
                .units
                .get(&uid)
                .map(|unit| state.stats_for_unit(unit).max_hp)
                .unwrap_or(0);
            if let Some(u) = state.units.get_mut(&uid) {
                u.supplied = sup;
                if !sup && attrition > 0 {
                    u.hp -= attrition;
                } else if sup && can_heal_pos && heal > 0 {
                    let base_ok = match u.kind.domain() {
                        UnitDomain::Land => land_base_ok,
                        UnitDomain::Naval => naval_base_ok,
                        UnitDomain::Air => air_base_ok,
                    };
                    if base_ok && u.hp < max_hp {
                        u.hp = (u.hp + heal).min(max_hp);
                    }
                }
            }
        }
    }

    // Compatibilidade para unidades criadas fora de exército em testes legados.
    let loose_updates: Vec<(UnitId, bool)> = state
        .units
        .values()
        .filter(|u| !in_army.contains(&u.id))
        .map(|u| (u.id, is_supplied(u.owner, u.location)))
        .collect();
    for (uid, sup) in loose_updates {
        if let Some(u) = state.units.get_mut(&uid) {
            u.supplied = sup;
            if !sup && attrition > 0 {
                u.hp -= attrition;
            }
        }
    }

    prune_dead_units_and_empty_armies(state);
}

fn construction(state: &mut GameState) {
    // Cancela obras cuja província foi perdida para outro jogador.
    state.constructions.retain(|c| {
        state
            .provinces
            .get(&c.province)
            .is_some_and(|p| p.owner == Some(c.owner))
    });
    for c in state.constructions.iter_mut() {
        c.ticks_left = c.ticks_left.saturating_sub(1);
    }
    let orders = std::mem::take(&mut state.constructions);
    let (ready, pending): (Vec<_>, Vec<_>) = orders.into_iter().partition(|o| o.ticks_left == 0);
    state.constructions = pending;
    for o in ready {
        let max_hp = state.config.building(o.kind).max_hp;
        if let Some(prov) = state.provinces.get_mut(&o.province) {
            if prov.owner == Some(o.owner) {
                prov.buildings.insert(
                    o.kind,
                    BuildingInstance {
                        kind: o.kind,
                        hp: max_hp,
                        max_hp,
                    },
                );
            }
        }
    }
}

fn research(state: &mut GameState) {
    for pl in state.players.values_mut() {
        let finished_id = if let Some(ref mut order) = pl.active_research {
            order.ticks_left = order.ticks_left.saturating_sub(1);
            if order.ticks_left == 0 {
                Some(order.tech_id.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(tid) = finished_id {
            pl.researched_techs.insert(tid);
            pl.active_research = None;
        }
    }
}

fn production(state: &mut GameState) {
    // Cancela ordens de produção em províncias perdidas pelo dono.
    state.production.retain(|o| {
        state
            .provinces
            .get(&o.province)
            .is_some_and(|p| p.owner == Some(o.owner))
    });
    for o in state.production.iter_mut() {
        o.ticks_left = o.ticks_left.saturating_sub(1);
    }
    let orders = std::mem::take(&mut state.production);
    let (ready, pending): (Vec<_>, Vec<_>) = orders.into_iter().partition(|o| o.ticks_left == 0);
    state.production = pending;
    for o in ready {
        let stats = state
            .config
            .definition_stats(o.definition_id.as_deref(), o.kind);
        let can_spawn = state.provinces.get(&o.province).is_some_and(|p| {
            p.owner == Some(o.owner)
                && stats
                    .required_building
                    .is_none_or(|req| p.has_operational_building(req))
        });
        if !can_spawn {
            continue;
        }
        let id = state.next_unit_id;
        state.next_unit_id += 1;
        let max_hp = stats.max_hp;
        let unit = Unit {
            id,
            owner: o.owner,
            kind: o.kind,
            hp: max_hp,
            location: o.province,
            movement: None,
            supplied: true,
        };
        if let Some(definition_id) = o.definition_id {
            state.unit_definitions.insert(id, definition_id);
        }
        state.spawn_army_for_unit(unit);
    }
}

fn movement(state: &mut GameState) {
    let contested = contested_provinces(state);
    let mut in_army: BTreeSet<UnitId> = BTreeSet::new();
    let mut arrived_armies: Vec<ArmyId> = Vec::new();
    let mut air_arrivals: Vec<(ArmyId, AirMission)> = Vec::new();

    // 0) Atualiza timers de reabastecimento aéreo, cooldown AA, cancelamento de embarque e patrulhas aéreas.
    air_intercept::tick_intercept_cooldowns(state);
    let mut patrol_returns: Vec<(ArmyId, AirMission)> = Vec::new();
    for a in state.armies.values_mut() {
        a.refuel_ticks_left = a.refuel_ticks_left.saturating_sub(1);
        a.aa_cooldown = a.aa_cooldown.saturating_sub(1);
        a.ranged_cooldown_ticks = a.ranged_cooldown_ticks.saturating_sub(1);
        if a.embark_canceling {
            if let AmphibiousState::Embarking {
                ref mut progress_ticks,
                ..
            } = a.amphibious
            {
                *progress_ticks = progress_ticks.saturating_sub(1);
                if *progress_ticks == 0 {
                    a.amphibious = AmphibiousState::OnLand;
                    a.embark_canceling = false;
                }
            } else {
                a.embark_canceling = false;
            }
        }
        if a.movement.is_none() {
            if let Some(ref mut am) = a.air_mission {
                if am.kind.loiters() && !am.returning {
                    am.patrol_fuel_ticks = am.patrol_fuel_ticks.saturating_sub(1);
                    if am.patrol_fuel_ticks == 0 {
                        patrol_returns.push((a.id, am.clone()));
                    }
                }
            }
        }
    }

    // Ataques aéreos repetidos: pousa, conclui o reabastecimento e decola
    // novamente. A ordem é descartada se o contato deixar de ser válido.
    let repeat_strikes: Vec<(ArmyId, PlayerId, ProvinceId)> = state
        .armies
        .values()
        .filter_map(|army| {
            (army.refuel_ticks_left == 0 && army.air_mission.is_none() && army.movement.is_none())
                .then_some((army.id, army.owner, army.repeat_air_strike_target?))
        })
        .collect();
    for (army, owner, target) in repeat_strikes {
        let target_still_exists = state.units.values().any(|unit| {
            unit.location == target && unit.hp > 0 && !state.are_allied(owner, unit.owner)
        });
        if target_still_exists {
            // A missão repetida mantém o contato original durante o ciclo de
            // pouso/reabastecimento; não exige que outro radar o redescubra.
            if let Some(player) = state.players.get_mut(&owner) {
                player.recon_reveals.insert(target, state.tick + 2);
            }
        } else {
            if let Some(army) = state.armies.get_mut(&army) {
                army.repeat_air_strike_target = None;
            }
            continue;
        }
        let result = apply(
            state,
            owner,
            Command::LaunchAirMission {
                army,
                target,
                mission: AirMissionKind::Strike,
            },
        );
        if result.is_err() && !matches!(result, Err(CommandError::NotEnoughResources)) {
            if let Some(army) = state.armies.get_mut(&army) {
                army.repeat_air_strike_target = None;
            }
        }
    }

    // Saves anteriores à fusão no pouso podem conter vários esquadrões de uma
    // aeronave já reabastecendo na mesma base. Trata-os como recém-chegados para
    // formar um único exército aéreo real. Depois do reabastecimento, uma divisão
    // manual permanece separada normalmente.
    arrived_armies.extend(state.armies.values().filter_map(|army| {
        let pure_air = !army.units.is_empty()
            && army.units.iter().all(|uid| {
                state
                    .units
                    .get(uid)
                    .is_some_and(|u| u.kind == UnitKind::Aircraft)
            });
        (pure_air
            && army.movement.is_none()
            && army.air_mission.is_none()
            && army.refuel_ticks_left > 0)
            .then_some(army.id)
    }));
    // Consolida exércitos ociosos que ainda não foram separados manualmente.
    // Isso migra saves antigos e faz unidades recém-produzidas no mesmo ponto
    // adotarem o mesmo modelo de exército real usado pelos grupos tradicionais.
    arrived_armies.extend(state.armies.values().filter_map(|army| {
        (!army.keep_separate
            && army.movement.is_none()
            && army.air_mission.is_none()
            && army.bombard_target.is_none())
        .then_some(army.id)
    }));

    // Forças terrestres hostis em sentidos opostos da mesma estrada entram em
    // combate assim que suas posições se encontram. Aeronaves podem sobrevoar.
    let crossing_plans: Vec<(ArmyId, PlayerId, ProvinceId, ProvinceId, u32, u32, bool)> = state
        .armies
        .values()
        .filter_map(|army| {
            let movement = army.movement.as_ref()?;
            if movement.retreating || army.air_mission.is_some() {
                return None;
            }
            let is_land = army.units.iter().any(|unit_id| {
                state
                    .units
                    .get(unit_id)
                    .is_some_and(|unit| unit.kind.domain() == UnitDomain::Land)
            });
            is_land.then_some((
                army.id,
                army.owner,
                army.location,
                *movement.path.front()?,
                movement.ticks_left,
                movement.ticks_total.max(1),
                army.paused,
            ))
        })
        .collect();
    let mut crossing_intercepts: BTreeMap<ArmyId, ProvinceId> = BTreeMap::new();
    for (index, &(a_id, a_owner, a_from, a_to, a_left, a_total, a_paused)) in
        crossing_plans.iter().enumerate()
    {
        for &(b_id, b_owner, b_from, b_to, b_left, b_total, b_paused) in
            crossing_plans.iter().skip(index + 1)
        {
            let a_step_left = if a_paused {
                a_left
            } else {
                a_left.saturating_sub(1)
            };
            let b_step_left = if b_paused {
                b_left
            } else {
                b_left.saturating_sub(1)
            };
            let a_next = 1.0 - (a_step_left as f64 / a_total as f64);
            let b_next = 1.0 - (b_step_left as f64 / b_total as f64);
            let opposite_meeting = a_from == b_to && a_to == b_from && a_next + b_next >= 1.0;
            let a_current = 1.0 - (a_left as f64 / a_total as f64);
            let b_current = 1.0 - (b_left as f64 / b_total as f64);
            let same_direction_meeting = a_from == b_from
                && a_to == b_to
                && ((a_current - b_current) * (a_next - b_next) <= 0.0)
                && (a_current != b_current || a_next != b_next);
            if !state.are_allied(a_owner, b_owner) && (opposite_meeting || same_direction_meeting) {
                let battle_province = if a_id < b_id { a_to } else { b_to };
                crossing_intercepts.insert(a_id, battle_province);
                crossing_intercepts.insert(b_id, battle_province);
            }
        }
    }

    // 1) Move exércitos inteiros na velocidade da unidade mais lenta (com FSM anfíbia, pesquisa e pausa J4).
    let army_ids: Vec<ArmyId> = state.armies.keys().copied().collect();
    for aid in army_ids {
        let Some((owner, loc, paused, on_air_mission, embark_canceling, members)) =
            state.armies.get(&aid).map(|a| {
                (
                    a.owner,
                    a.location,
                    a.paused,
                    a.air_mission.is_some(),
                    a.embark_canceling,
                    a.units.clone(),
                )
            })
        else {
            continue;
        };
        for &uid in &members {
            in_army.insert(uid);
        }
        let is_moving = state
            .armies
            .get(&aid)
            .is_some_and(|army| army.movement.is_some());
        if (paused && !crossing_intercepts.contains_key(&aid)) || embark_canceling {
            continue;
        }
        if crossing_intercepts.contains_key(&aid) {
            if let Some(army) = state.armies.get_mut(&aid) {
                army.paused = false;
            }
        }
        let kinds: Vec<UnitKind> = members
            .iter()
            .filter_map(|uid| state.units.get(uid).map(|u| u.kind))
            .collect();
        if kinds.is_empty() {
            continue;
        }
        // Missões aéreas já reservam todo o combustível antes da decolagem.
        // Forças terrestres, navais e rebases aéreos comuns pagam enquanto avançam.
        if is_moving && !on_air_mission {
            let liters_per_km: u64 = members
                .iter()
                .filter_map(|uid| state.units.get(uid))
                .map(|unit| u64::from(state.stats_for_unit(unit).movement_fuel_liters_per_km()))
                .sum();
            let liters_this_tick = state
                .armies
                .get(&aid)
                .and_then(|army| {
                    let movement = army.movement.as_ref()?;
                    let next = movement.path.front().copied()?;
                    let km = state
                        .provinces
                        .get(&army.location)?
                        .neighbors
                        .iter()
                        .find(|neighbor| neighbor.id == next)?
                        .km;
                    let total_ticks = u64::from(movement.ticks_total.max(1));
                    let before_ticks =
                        u64::from(movement.ticks_total.saturating_sub(movement.ticks_left));
                    let after_ticks = (before_ticks + 1).min(total_ticks);
                    let leg_liters = u64::from(km).saturating_mul(liters_per_km);
                    Some(
                        (leg_liters.saturating_mul(after_ticks) / total_ticks)
                            .saturating_sub(leg_liters.saturating_mul(before_ticks) / total_ticks),
                    )
                })
                .unwrap_or(0)
                .min(i64::MAX as u64) as i64;
            if liters_this_tick > 0 {
                let is_air_army = kinds.iter().all(|&k| k == UnitKind::Aircraft);
                let Some(player) = state.players.get_mut(&owner) else {
                    continue;
                };
                let tank = if is_air_army {
                    &mut player.fuel_aviation
                } else {
                    &mut player.fuel_ground
                };
                if *tank < liters_this_tick {
                    continue;
                }
                *tank -= liters_this_tick;
            }
        }
        let has_land = kinds.iter().any(|k| k.domain() == UnitDomain::Land);

        // FSM Anfíbia: processa Embarking/Disembarking antes de avançar o deslocamento.
        if has_land {
            let amp_state = state.armies.get(&aid).map(|a| a.amphibious.clone());
            let next_hop = state
                .armies
                .get(&aid)
                .and_then(|a| a.movement.as_ref()?.path.front().copied());
            match amp_state {
                Some(AmphibiousState::OnLand) => {
                    if let Some(nh) = next_hop {
                        if state.edge_type(loc, nh) == Some(EdgeType::AmphibiousLink)
                            && state.provinces.get(&nh).is_some_and(|p| p.is_sea)
                        {
                            let total = embark_ticks_for(state, owner, loc);
                            if let Some(a) = state.armies.get_mut(&aid) {
                                a.amphibious = AmphibiousState::Embarking {
                                    progress_ticks: 1,
                                    total_ticks: total,
                                };
                                if total <= 1 {
                                    a.amphibious = AmphibiousState::TransportShip;
                                }
                            }
                            continue;
                        }
                    }
                }
                Some(AmphibiousState::Embarking {
                    progress_ticks,
                    total_ticks,
                }) => {
                    let next_p = progress_ticks + 1;
                    if let Some(a) = state.armies.get_mut(&aid) {
                        if next_p >= total_ticks {
                            a.amphibious = AmphibiousState::TransportShip;
                        } else {
                            a.amphibious = AmphibiousState::Embarking {
                                progress_ticks: next_p,
                                total_ticks,
                            };
                        }
                    }
                    continue;
                }
                Some(AmphibiousState::Disembarking {
                    progress_ticks,
                    total_ticks,
                }) => {
                    let next_p = progress_ticks + 1;
                    if let Some(a) = state.armies.get_mut(&aid) {
                        if next_p >= total_ticks {
                            a.amphibious = AmphibiousState::OnLand;
                        } else {
                            a.amphibious = AmphibiousState::Disembarking {
                                progress_ticks: next_p,
                                total_ticks,
                            };
                        }
                    }
                    continue;
                }
                _ => {}
            }
        }

        // Pré-calcula a duração do próximo trecho caso o exército conclua o trecho atual neste tick.
        let next_leg_ticks: Option<u32> = state.armies.get(&aid).and_then(|a| {
            let mv = a.movement.as_ref()?;
            if mv.ticks_left <= 1 && mv.path.len() >= 2 {
                army_edge_ticks_for_player(state, owner, mv.path[0], mv.path[1], &kinds)
            } else {
                None
            }
        });

        let mut new_loc = loc;
        let mut finished_march = false;
        let mut completed_mission: Option<AirMission> = None;
        let updated_mv = {
            let Some(army) = state.armies.get_mut(&aid) else {
                continue;
            };
            let Some(mv) = army.movement.as_mut() else {
                continue;
            };
            if contested.contains(&army.location)
                && !mv.retreating
                && !on_air_mission
                && !crossing_intercepts.contains_key(&aid)
            {
                continue;
            }
            let intercept_at_current_location = crossing_intercepts
                .get(&aid)
                .is_some_and(|battle_province| *battle_province == loc);
            if crossing_intercepts.contains_key(&aid) && !intercept_at_current_location {
                // O encontro aconteceu no interior da estrada neste tick.
                mv.ticks_left = 1;
            }
            if !intercept_at_current_location {
                mv.ticks_left = mv.ticks_left.saturating_sub(1);
            }
            let reached_scheduled_stop = mv.stop.as_ref().is_some_and(|stop| {
                stop.from == loc
                    && mv.path.front().copied() == Some(stop.to)
                    && (u64::from(mv.ticks_total.saturating_sub(mv.ticks_left)) * 1000)
                        >= u64::from(stop.progress_per_mille) * u64::from(mv.ticks_total.max(1))
            });
            if reached_scheduled_stop && mv.ticks_left > 0 {
                army.paused = true;
            }
            if mv.ticks_left == 0 {
                if let Some(&battle_province) = crossing_intercepts.get(&aid) {
                    mv.path.pop_front();
                    army.previous_location = Some(loc);
                    army.location = battle_province;
                    new_loc = battle_province;
                    mv.stop = None;
                    match mv.path.front().copied() {
                        Some(_) => match next_leg_ticks {
                            Some(t) => {
                                let t = t.max(1);
                                mv.ticks_left = t;
                                mv.ticks_total = t;
                            }
                            None => {
                                army.movement = None;
                                finished_march = true;
                            }
                        },
                        None => {
                            army.movement = None;
                            finished_march = true;
                        }
                    }
                } else {
                    match mv.path.pop_front() {
                        Some(next) => {
                            army.previous_location = Some(loc);
                            army.location = next;
                            new_loc = next;
                            mv.retreating = false;
                            match mv.path.front().copied() {
                                None => {
                                    army.movement = None;
                                    finished_march = true;
                                    if let Some(am) = army.air_mission.clone() {
                                        completed_mission = Some(am);
                                    }
                                }
                                Some(_) => match next_leg_ticks {
                                    Some(t) => {
                                        let t = t.max(1);
                                        mv.ticks_left = t;
                                        mv.ticks_total = t;
                                    }
                                    None => {
                                        army.movement = None;
                                        finished_march = true;
                                    }
                                },
                            }
                        }
                        None => {
                            army.movement = None;
                            finished_march = true;
                        }
                    }
                }
            }
            army.movement.clone()
        };

        // Se tropa terrestre em TransportShip chegou a província terrestre, entra em Disembarking!
        if has_land
            && new_loc != loc
            && state.provinces.get(&new_loc).is_some_and(|p| !p.is_sea)
            && state
                .armies
                .get(&aid)
                .is_some_and(|a| a.amphibious == AmphibiousState::TransportShip)
        {
            let total = embark_ticks_for(state, owner, new_loc);
            if let Some(a) = state.armies.get_mut(&aid) {
                a.amphibious = AmphibiousState::Disembarking {
                    progress_ticks: 0,
                    total_ticks: total,
                };
            }
        }

        for uid in members {
            if let Some(u) = state.units.get_mut(&uid) {
                u.location = new_loc;
                u.movement = updated_mv.clone();
            }
        }
        if let Some(am) = completed_mission {
            air_arrivals.push((aid, am));
        } else if finished_march {
            // Rebase aéreo: se esquadrão pousou em província aliada com Base Aérea, atualiza home_base.
            if kinds.iter().all(|&k| k == UnitKind::Aircraft) {
                let is_friendly_airbase = state.provinces.get(&new_loc).is_some_and(|p| {
                    p.owner.is_some_and(|o| state.are_allied(owner, o))
                        && p.has_operational_building(BuildingKind::Airbase)
                });
                if is_friendly_airbase {
                    if let Some(a) = state.armies.get_mut(&aid) {
                        a.home_base = Some(new_loc);
                    }
                }
            }
            arrived_armies.push(aid);
        }
    }

    // 1b) Defesa AA passiva dispara contra aeronaves que entraram no envelope AA antes da resolução do alvo.
    passive_aa_defense(state);
    // 1b') Caças em patrulha interceptam aeronaves hostis dentro do raio de patrulha.
    air_intercept::air_patrol_interception(state);

    // 1c) J7: Resolução de missões aéreas (ataque/reconhecimento/patrulha/ferry) e retorno obrigatório à base.
    for (aid, mission) in air_arrivals {
        resolve_air_mission_arrival(state, aid, mission);
        if state.armies.get(&aid).is_some_and(|a| {
            a.movement.is_none() && a.air_mission.is_none() && a.bombard_target.is_none()
        }) {
            arrived_armies.push(aid);
        }
    }
    for (aid, mission) in patrol_returns {
        start_air_return_or_crash(state, aid, mission);
        if state.armies.get(&aid).is_some_and(|a| {
            a.movement.is_none() && a.air_mission.is_none() && a.bombard_target.is_none()
        }) {
            arrived_armies.push(aid);
        }
    }

    // 2) Ao chegar ao destino, exércitos do mesmo dono e mesmo domínio (terra/mar/ar) parados se juntam.
    let army_domain = |st: &GameState, units: &[UnitId]| -> u8 {
        // 1 = Land, 2 = Navy, 3 = Aircraft, 0 = Mixed/Empty
        let mut dom = 0u8;
        for uid in units {
            let Some(u) = st.units.get(uid) else {
                continue;
            };
            let d = match u.kind {
                UnitKind::Navy => 2,
                UnitKind::Aircraft => 3,
                _ => 1,
            };
            if dom == 0 {
                dom = d;
            } else if dom != d {
                return 0;
            }
        }
        dom
    };
    for aid in arrived_armies {
        let Some((owner, loc, dom)) = state
            .armies
            .get(&aid)
            .map(|a| (a.owner, a.location, army_domain(state, &a.units)))
        else {
            continue;
        };
        if dom == 0 {
            continue;
        }
        let target = state
            .armies
            .values()
            .find(|a| {
                a.id != aid
                    && a.owner == owner
                    && a.location == loc
                    && a.movement.is_none()
                    && a.air_mission.is_none()
                    && a.bombard_target.is_none()
                    && !a.keep_separate
                    && army_domain(state, &a.units) == dom
            })
            .map(|a| a.id);
        if let Some(other_id) = target {
            let (keep_id, drop_id) = if other_id < aid {
                (other_id, aid)
            } else {
                (aid, other_id)
            };
            if let Some(dropped) = state.armies.remove(&drop_id) {
                if let Some(kept) = state.armies.get_mut(&keep_id) {
                    kept.units.extend(dropped.units);
                    kept.units.sort_unstable();
                    kept.units.dedup();
                    kept.supplied = kept.supplied && dropped.supplied;
                    kept.refuel_ticks_left = kept.refuel_ticks_left.max(dropped.refuel_ticks_left);
                    kept.aa_cooldown = kept.aa_cooldown.max(dropped.aa_cooldown);
                    kept.ranged_cooldown_ticks = kept
                        .ranged_cooldown_ticks
                        .max(dropped.ranged_cooldown_ticks);
                    kept.keep_separate = kept.keep_separate || dropped.keep_separate;
                    kept.paused = false;
                }
            }
        }
    }

    // 3) Unidades soltas legadas (fora de exército).
    let provinces = &state.provinces;
    let config = &state.config;
    let loose_ids: Vec<UnitId> = state
        .units
        .values()
        .filter(|unit| !in_army.contains(&unit.id) && unit.movement.is_some())
        .map(|unit| unit.id)
        .collect();
    for unit_id in loose_ids {
        let Some((owner, liters_per_km, location, movement)) =
            state.units.get(&unit_id).and_then(|unit| {
                Some((
                    unit.owner,
                    u64::from(state.stats_for_unit(unit).movement_fuel_liters_per_km()),
                    unit.location,
                    unit.movement.clone()?,
                ))
            })
        else {
            continue;
        };
        let next = movement.path.front().copied();
        let liters_this_tick = next
            .and_then(|next| {
                state.provinces.get(&location).and_then(|province| {
                    province
                        .neighbors
                        .iter()
                        .find(|neighbor| neighbor.id == next)
                        .map(|neighbor| {
                            let total_ticks = u64::from(movement.ticks_total.max(1));
                            let before_ticks =
                                u64::from(movement.ticks_total.saturating_sub(movement.ticks_left));
                            let after_ticks = (before_ticks + 1).min(total_ticks);
                            let leg_liters = u64::from(neighbor.km).saturating_mul(liters_per_km);
                            (leg_liters.saturating_mul(after_ticks) / total_ticks).saturating_sub(
                                leg_liters.saturating_mul(before_ticks) / total_ticks,
                            )
                        })
                })
            })
            .unwrap_or(0)
            .min(i64::MAX as u64) as i64;
        if liters_this_tick > 0 {
            let is_air_unit = state
                .units
                .get(&unit_id)
                .is_some_and(|u| u.kind == UnitKind::Aircraft);
            let Some(player) = state.players.get_mut(&owner) else {
                continue;
            };
            let tank = if is_air_unit {
                &mut player.fuel_aviation
            } else {
                &mut player.fuel_ground
            };
            if *tank < liters_this_tick {
                continue;
            }
            *tank -= liters_this_tick;
        }
        let Some(unit) = state.units.get_mut(&unit_id) else {
            continue;
        };
        let Some(mv) = unit.movement.as_mut() else {
            continue;
        };
        if contested.contains(&unit.location) && !mv.retreating {
            continue;
        }
        mv.ticks_left = mv.ticks_left.saturating_sub(1);
        if mv.ticks_left > 0 {
            continue;
        }
        match mv.path.pop_front() {
            Some(next) => {
                unit.location = next;
                mv.retreating = false;
                match mv.path.front().copied() {
                    None => unit.movement = None,
                    Some(after) => match edge_ticks(provinces, next, after, unit.kind, config) {
                        Some(t) => {
                            let t = t.max(1);
                            mv.ticks_left = t;
                            mv.ticks_total = t;
                        }
                        None => unit.movement = None,
                    },
                }
            }
            None => unit.movement = None,
        }
    }
}

fn resolve_air_mission_arrival(state: &mut GameState, aid: ArmyId, mission: AirMission) {
    let Some((owner, loc, members)) = state
        .armies
        .get(&aid)
        .map(|a| (a.owner, a.location, a.units.clone()))
    else {
        return;
    };

    if mission.returning {
        // Retorno à base concluído: verifica se a base de destino ainda está operacional (>=40% HP e aliada).
        let base_ok = state.provinces.get(&loc).is_some_and(|p| {
            !p.is_sea
                && p.owner.is_some_and(|o| state.are_allied(owner, o))
                && p.has_operational_building(BuildingKind::Airbase)
        });
        if base_ok {
            if let Some(a) = state.armies.get_mut(&aid) {
                a.air_mission = None;
                a.home_base = Some(loc);
                a.refuel_ticks_left = state.config.air_refuel_ticks;
            }
            return;
        }
        // Base destruída ou capturada durante o voo de retorno -> tenta fallback dentro do ferry_radius!
        start_air_return_or_crash(state, aid, mission);
        return;
    }

    let target = mission.target;
    let target_name = state
        .provinces
        .get(&target)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| format!("#{target}"));

    match mission.kind {
        AirMissionKind::Ferry => {
            let base_ok = state.provinces.get(&loc).is_some_and(|p| {
                !p.is_sea
                    && p.owner.is_some_and(|o| state.are_allied(owner, o))
                    && p.has_operational_building(BuildingKind::Airbase)
            });
            if base_ok {
                if let Some(a) = state.armies.get_mut(&aid) {
                    a.air_mission = None;
                    a.home_base = Some(loc);
                    a.refuel_ticks_left = state.config.air_refuel_ticks;
                }
            } else {
                start_air_return_or_crash(state, aid, mission);
            }
            return;
        }
        AirMissionKind::Patrol | AirMissionKind::Intercept => {
            let until = state.tick + mission.patrol_fuel_ticks.max(1) as u64;
            if let Some(pl) = state.players.get_mut(&owner) {
                pl.recon_reveals
                    .entry(target)
                    .and_modify(|t| *t = (*t).max(until))
                    .or_insert(until);
            }
            // Permanece em patrulha sobre o alvo enquanto houver combustível.
            if mission.patrol_fuel_ticks > 0 {
                return;
            }
        }
        AirMissionKind::Recon => {
            let until = state.tick + state.config.air_recon_duration_ticks as u64;
            if let Some(pl) = state.players.get_mut(&owner) {
                pl.recon_reveals
                    .entry(target)
                    .and_modify(|t| *t = (*t).max(until))
                    .or_insert(until);
            }
            state.push_intel_report(
                owner,
                target,
                "Reconhecimento Aéreo",
                true,
                format!("Sobrevoo em {target_name} concluído (área revelada até T:{until})."),
            );
        }
        AirMissionKind::Strike => {
            // Dano aéreo imediato nas forças hostis em `target` + dano às construções + fogo AA de resposta.
            let hostile_ids: Vec<UnitId> = state
                .units
                .values()
                .filter(|u| u.location == target && !state.are_allied(u.owner, owner))
                .map(|u| u.id)
                .collect();

            let mut dmg_to_hostiles: Vec<(UnitId, i32)> = Vec::new();
            let mut dmg_to_air: Vec<(UnitId, i32)> = Vec::new();

            if !hostile_ids.is_empty() {
                let tech_att_pct =
                    100i64 + state.tech_attack_bonus_percent(owner, UnitKind::Aircraft) as i64;
                let target_count = (hostile_ids.len() as i64).max(1);
                for &hid in &hostile_ids {
                    let h = &state.units[&hid];
                    let mut total_eff: i64 = 0;
                    for &uid in &members {
                        if let Some(au) = state.units.get(&uid) {
                            let air_stats = state.stats_for_unit(au);
                            let bonus = air_stats.bonus_against(h.kind) as i64;
                            let sup = if au.supplied {
                                100i64
                            } else {
                                state.config.unsupplied_attack_percent as i64
                            };
                            total_eff +=
                                (air_stats.attack as i64 * bonus * sup * tech_att_pct) / 1_000_000;
                        }
                    }
                    let total_inc = ((total_eff + target_count / 2) / target_count) as i32;
                    let def =
                        state.stats_for_unit(h).defense + state.tech_defense_bonus(h.owner, h.kind);
                    dmg_to_hostiles.push((hid, (total_inc - def).max(1)));
                }

                // Defesa antiaérea (AntiAir e Aircraft inimigos em `target`) responde ao ataque aéreo.
                let aa_defenders: Vec<UnitId> = hostile_ids
                    .iter()
                    .copied()
                    .filter(|id| {
                        matches!(
                            state.units[id].kind,
                            UnitKind::AntiAir | UnitKind::Aircraft | UnitKind::Navy
                        )
                    })
                    .collect();
                if !aa_defenders.is_empty() {
                    let air_count = (members.len() as i64).max(1);
                    for &uid in &members {
                        let mut total_flak: i64 = 0;
                        for &did in &aa_defenders {
                            let d = &state.units[&did];
                            let ds = state.stats_for_unit(d);
                            let bonus = ds.bonus_against(UnitKind::Aircraft) as i64;
                            total_flak += (ds.attack as i64 * bonus) / 100;
                        }
                        let raw_flak = ((total_flak + air_count / 2) / air_count) as i32;
                        let is_stealth = state
                            .units
                            .get(&uid)
                            .is_some_and(|unit| state.unit_is_stealth(unit));
                        let flak = if is_stealth {
                            ((raw_flak as i64 * 35 + 50) / 100).max(1) as i32
                        } else {
                            raw_flak
                        };
                        let air_def = state
                            .units
                            .get(&uid)
                            .map(|unit| state.stats_for_unit(unit).defense)
                            .unwrap_or(0)
                            + state.tech_defense_bonus(owner, UnitKind::Aircraft);
                        dmg_to_air.push((uid, (flak - air_def).max(1)));
                    }
                }
            }

            for (id, d) in dmg_to_hostiles {
                if let Some(u) = state.units.get_mut(&id) {
                    u.hp -= d;
                }
            }
            for (id, d) in dmg_to_air {
                if let Some(u) = state.units.get_mut(&id) {
                    u.hp -= d;
                }
            }
            let m_pen = state.config.morale_combat_penalty;
            let hostile_target = state
                .provinces
                .get(&target)
                .and_then(|p| p.owner)
                .is_some_and(|po| !state.are_allied(po, owner));
            if hostile_target {
                if let Some(p) = state.provinces.get_mut(&target) {
                    p.morale = p.morale.saturating_sub(m_pen);
                }
            }
            prune_dead_units_and_empty_armies(state);
            state.push_intel_report(
                owner,
                target,
                "Ataque Aéreo",
                true,
                format!("Ataque aéreo executado sobre {target_name}; retornando à base."),
            );
            // Mantém o contato conhecido durante o reabastecimento, permitindo
            // que a ordem automática repita a missão se ainda houver inimigos.
            if let Some(player) = state.players.get_mut(&owner) {
                player.recon_reveals.insert(
                    target,
                    state.tick + u64::from(state.config.air_refuel_ticks.max(1)) + 1,
                );
            }
        }
    }

    // Se o esquadrão sobreviveu ao fogo AA, inicia retorno obrigatório à base de origem (ou fallback dentro do ferry_radius)!
    start_air_return_or_crash(state, aid, mission);
}

fn start_air_return_or_crash(state: &mut GameState, aid: ArmyId, mission: AirMission) {
    let Some((owner, loc, surviving_members)) = state
        .armies
        .get(&aid)
        .map(|a| (a.owner, a.location, a.units.clone()))
    else {
        return;
    };
    let ferry_max = state.config.air_mission_max_km.saturating_mul(2);
    let is_valid_base = |pid: ProvinceId| -> bool {
        state.provinces.get(&pid).is_some_and(|p| {
            !p.is_sea
                && p.owner.is_some_and(|o| state.are_allied(owner, o))
                && p.has_operational_building(BuildingKind::Airbase)
        })
    };

    let return_dest: Option<ProvinceId> = if is_valid_base(mission.home_base) {
        Some(mission.home_base)
    } else {
        // Fallback: Base Aérea aliada operacional mais próxima dentro do ferry_radius (2x combat_radius).
        let mut best: Option<(u32, ProvinceId)> = None;
        for (&pid, p) in &state.provinces {
            if !p.is_sea
                && p.owner.is_some_and(|o| state.are_allied(owner, o))
                && p.has_operational_building(BuildingKind::Airbase)
            {
                if let Some(d) = shortest_distance_km(&state.provinces, loc, pid) {
                    if d <= ferry_max && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, pid));
                    }
                }
            }
        }
        best.map(|(_, pid)| pid)
    };

    let Some(dest) = return_dest else {
        // Sem base aliada operacional dentro do ferry_radius -> esquadrão perde combustível e é destruído!
        for uid in surviving_members {
            if let Some(u) = state.units.get_mut(&uid) {
                u.hp = 0;
            }
        }
        prune_dead_units_and_empty_armies(state);
        state.push_intel_report(
            owner,
            loc,
            "Esquadrão Perdido",
            false,
            "Base aérea destruída sem alternativa no alcance de traslado; esquadrão perdido."
                .into(),
        );
        return;
    };

    if dest == loc {
        if let Some(a) = state.armies.get_mut(&aid) {
            a.air_mission = None;
            a.home_base = Some(loc);
            a.refuel_ticks_left = state.config.air_refuel_ticks;
        }
        return;
    }

    if let Some(ticks) = air_direct_ticks(state, owner, loc, dest, &surviving_members) {
        let km = shortest_distance_km(&state.provinces, loc, dest).unwrap_or(0);
        let mv = Movement::direct(dest, ticks, km);
        if let Some(a) = state.armies.get_mut(&aid) {
            a.movement = Some(mv.clone());
            a.air_mission = Some(AirMission {
                kind: mission.kind,
                home_base: dest,
                target: mission.target,
                returning: true,
                patrol_fuel_ticks: 0,
                intercept_cooldown_ticks: 0,
            });
        }
        for uid in surviving_members {
            if let Some(u) = state.units.get_mut(&uid) {
                u.movement = Some(mv.clone());
            }
        }
        return;
    }
    if let Some(a) = state.armies.get_mut(&aid) {
        a.air_mission = None;
    }
}

/// Defesa Antiaérea (AA) passiva por envelope (`aa_radius` = própria província + vizinhas) com cooldown.
fn passive_aa_defense(state: &mut GameState) {
    let cooldown_cfg = state.config.aa_cooldown_ticks.max(1);
    let aa_armies: Vec<(ArmyId, PlayerId, ProvinceId, Vec<UnitId>)> = state
        .armies
        .values()
        .filter(|a| a.aa_cooldown == 0)
        .filter_map(|a| {
            let aa_units: Vec<UnitId> = a
                .units
                .iter()
                .copied()
                .filter(|uid| {
                    state
                        .units
                        .get(uid)
                        .is_some_and(|u| u.hp > 0 && u.kind == UnitKind::AntiAir)
                })
                .collect();
            if aa_units.is_empty() {
                None
            } else {
                Some((a.id, a.owner, a.location, aa_units))
            }
        })
        .collect();

    if aa_armies.is_empty() {
        return;
    }

    let mut fired_armies: Vec<ArmyId> = Vec::new();
    let mut air_dmg: Vec<(UnitId, i32)> = Vec::new();
    let mut missile_dmg: Vec<(MissileId, i32)> = Vec::new();

    for (aid, owner, loc, aa_units) in aa_armies {
        let mut envelope: BTreeSet<ProvinceId> = BTreeSet::new();
        envelope.insert(loc);
        if let Some(p) = state.provinces.get(&loc) {
            for nb in &p.neighbors {
                envelope.insert(nb.id);
            }
        }
        let total_air_power: i64 = aa_units
            .iter()
            .filter_map(|uid| state.units.get(uid))
            .map(|unit| {
                let aa_stats = state.stats_for_unit(unit);
                (aa_stats.attack as i64
                    * aa_stats.bonus_against_armor(UnitKind::AntiAir, ArmorClass::Air) as i64)
                    / 100
            })
            .sum();

        // 1) Dispara contra esquadrões aéreos hostis em voo dentro do envelope AA.
        // Esquadrões furtivos (stealth) só podem ser engajados na mesma província (curta distância)
        // e recebem dano reduzido a 35% pela baixa assinatura radar.
        let mut fired = false;
        let hostile_air_units: Vec<(UnitId, bool)> = state
            .armies
            .values()
            .filter(|a| {
                a.air_mission.is_some()
                    && !state.are_allied(a.owner, owner)
                    && if state.army_is_stealth(a) {
                        a.location == loc
                    } else {
                        envelope.contains(&a.location)
                    }
            })
            .flat_map(|a| {
                let stealth = state.army_is_stealth(a);
                a.units.iter().copied().map(move |uid| (uid, stealth))
            })
            .collect();
        if !hostile_air_units.is_empty() {
            fired = true;
            let cnt = (hostile_air_units.len() as i64).max(1);
            let dmg_each = ((total_air_power + cnt / 2) / cnt).max(1) as i32;
            for (uid, stealth) in hostile_air_units {
                let eff_dmg = if stealth {
                    ((dmg_each as i64 * 35 + 50) / 100).max(1) as i32
                } else {
                    dmg_each
                };
                air_dmg.push((uid, eff_dmg));
            }
        }

        // 2) Dispara contra mísseis hostis dentro do envelope AA (reduz HP do míssil em voo).
        let total_msl_power: i64 = aa_units
            .iter()
            .filter_map(|uid| state.units.get(uid))
            .map(|unit| {
                let aa_stats = state.stats_for_unit(unit);
                (aa_stats.attack as i64
                    * aa_stats.bonus_against_armor(UnitKind::AntiAir, ArmorClass::Missile) as i64)
                    / 100
            })
            .sum();
        for m in &state.missiles {
            if !state.are_allied(m.owner, owner) && envelope.contains(&m.target) {
                fired = true;
                missile_dmg.push((m.id, total_msl_power.max(1) as i32));
            }
        }

        if fired {
            fired_armies.push(aid);
        }
    }

    for aid in fired_armies {
        if let Some(a) = state.armies.get_mut(&aid) {
            a.aa_cooldown = cooldown_cfg;
        }
    }
    for (uid, d) in air_dmg {
        if let Some(u) = state.units.get_mut(&uid) {
            u.hp -= d;
        }
    }
    for (mid, d) in missile_dmg {
        if let Some(m) = state.missiles.iter_mut().find(|x| x.id == mid) {
            m.hp -= d;
        }
    }
    // Remove mísseis destruídos em voo pelo fogo AA antes do impacto.
    let destroyed_missiles: Vec<MissileFlight> = state
        .missiles
        .iter()
        .filter(|m| m.hp <= 0)
        .cloned()
        .collect();
    state.missiles.retain(|m| m.hp > 0);
    for dm in destroyed_missiles {
        let target_name = state
            .provinces
            .get(&dm.target)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("#{}", dm.target));
        state.push_intel_report(
            dm.owner,
            dm.target,
            "Míssil Interceptado",
            false,
            format!("Míssil tático rumo a {target_name} foi abatido em voo pela Defesa Antiaérea!"),
        );
    }
    prune_dead_units_and_empty_armies(state);
}

fn missiles(state: &mut GameState) {
    for m in state.missiles.iter_mut() {
        m.ticks_left = m.ticks_left.saturating_sub(1);
    }
    let flights = std::mem::take(&mut state.missiles);
    let (arrived, pending): (Vec<_>, Vec<_>) = flights.into_iter().partition(|m| m.ticks_left == 0);
    state.missiles = pending;

    for m in arrived {
        let target_name = state
            .provinces
            .get(&m.target)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("#{}", m.target));
        let target_owner = state.provinces.get(&m.target).and_then(|p| p.owner);

        // Defesa Antiaérea no alvo tenta interceptar o míssil (determinístico via PRNG).
        let aa_count = state
            .units
            .values()
            .filter(|u| {
                u.location == m.target
                    && u.kind == UnitKind::AntiAir
                    && !state.are_allied(u.owner, m.owner)
            })
            .count() as u32;
        let intercept_chance = (aa_count * state.config.antiair_intercept_chance_percent).min(90);
        let intercepted = if intercept_chance > 0 {
            ((state.next_rand_u64() % 100) as u32) < intercept_chance
        } else {
            false
        };

        if intercepted {
            state.push_intel_report(
                m.owner,
                m.target,
                "Míssil Interceptado",
                false,
                format!("Míssil tático sobre {target_name} foi abatido pela Defesa Antiaérea!"),
            );
            if let Some(def_owner) = target_owner {
                state.push_intel_report(
                    def_owner,
                    m.target,
                    "Defesa Antiaérea",
                    true,
                    format!("Bateria Antiaérea interceptou míssil inimigo em {target_name}!"),
                );
            }
            continue;
        }

        // Impacto convencional: dano em unidades hostis e moral. Construções
        // permanecem até uma eventual conquista da província.
        let u_dmg = state.config.missile_unit_damage;
        let m_drop = state.config.missile_morale_drop;

        let hostile_ids: Vec<UnitId> = state
            .units
            .values()
            .filter(|u| u.location == m.target && !state.are_allied(u.owner, m.owner))
            .map(|u| u.id)
            .collect();
        for uid in hostile_ids {
            if let Some(u) = state.units.get_mut(&uid) {
                u.hp -= u_dmg;
            }
        }
        let hostile_target = target_owner.is_some_and(|po| !state.are_allied(po, m.owner));
        if hostile_target {
            if let Some(p) = state.provinces.get_mut(&m.target) {
                p.morale = p.morale.saturating_sub(m_drop);
            }
        }
        prune_dead_units_and_empty_armies(state);

        state.push_intel_report(
            m.owner,
            m.target,
            "Impacto de Míssil",
            true,
            format!(
                "Míssil tático atingiu {target_name} (-{u_dmg} HP nas unidades; construções preservadas)."
            ),
        );
        if let Some(def_owner) = target_owner {
            if def_owner != m.owner {
                state.push_intel_report(
                    def_owner,
                    m.target,
                    "Alerta de Ataque",
                    false,
                    format!("{target_name} foi atingida por míssil tático inimigo!"),
                );
            }
        }
    }
}

fn combat(state: &mut GameState) {
    // Resolve salvas cujo tempo de viagem terminou. A aproximação usada no mapa
    // é 5 s de preparação balística + 1 s para cada 5 km, a 10 ticks/s em 10x.
    let pending = std::mem::take(&mut state.ranged_impacts);
    for impact in pending {
        if impact.impact_tick > state.tick {
            state.ranged_impacts.push(impact);
            continue;
        }
        for (unit_id, damage) in impact.damage {
            if let Some(unit) = state.units.get_mut(&unit_id) {
                unit.hp -= damage;
            }
        }
    }

    // Aeronaves em missão aérea (sobrevoo/retorno) não entram em combate terrestre corpo a corpo.
    let air_mission_units: BTreeSet<UnitId> = state
        .armies
        .values()
        .filter(|a| a.air_mission.is_some())
        .flat_map(|a| a.units.iter().copied())
        .collect();
    let mut by_province: BTreeMap<ProvinceId, Vec<UnitId>> = BTreeMap::new();
    for u in state.units.values() {
        if air_mission_units.contains(&u.id) {
            continue;
        }
        by_province.entry(u.location).or_default().push(u.id);
    }

    // Mapeia postura, alvo de assalto e estado anfíbio do exército de cada unidade (J4 + FSM).
    let mut unit_army_flags: BTreeMap<UnitId, (bool, Option<ProvinceId>, AmphibiousState)> =
        BTreeMap::new();
    for a in state.armies.values() {
        let fortified = a.stance == ArmyStance::Fortified
            && a.movement.is_none()
            && a.amphibious == AmphibiousState::OnLand;
        for &uid in &a.units {
            unit_army_flags.insert(uid, (fortified, a.attack_target, a.amphibious.clone()));
        }
    }

    let mut damage: Vec<(UnitId, i32)> = Vec::new();
    let mut combat_provinces: Vec<ProvinceId> = Vec::new();
    for (&pid, ids) in &by_province {
        let owners: BTreeSet<PlayerId> = ids.iter().map(|id| state.units[id].owner).collect();
        if !has_hostiles(state, &owners) {
            continue; // só aliados (ou um dono) na província: sem combate
        }
        combat_provinces.push(pid);
        let (prov_terrain, prov_owner, building_def) = state
            .provinces
            .get(&pid)
            .map(|p| {
                let b_def: i32 = p
                    .buildings
                    .values()
                    .filter(|b| b.hp > 0)
                    .map(|b| state.config.building(b.kind).defense_bonus)
                    .sum();
                (p.terrain, p.owner, b_def)
            })
            .unwrap_or((Terrain::Plains, None, 0));

        // Conta unidades por jogador na província para penalidade de empilhamento (Stacking).
        let mut count_by_owner: BTreeMap<PlayerId, usize> = BTreeMap::new();
        for &uid in ids {
            *count_by_owner.entry(state.units[&uid].owner).or_default() += 1;
        }

        for &target_id in ids {
            let target = &state.units[&target_id];
            // Acumula ataque em milésimos antes de arredondar para evitar truncamento a 0 em exércitos grandes.
            let mut incoming_milli: i64 = 0;
            let mut attacked = false;

            for &att_id in ids {
                let att = &state.units[&att_id];
                if state.are_allied(att.owner, target.owner) {
                    continue;
                }
                attacked = true;
                let enemy_targets = ids
                    .iter()
                    .filter(|id| !state.are_allied(state.units[id].owner, att.owner))
                    .count() as i64;
                let att_stats = state.stats_for_unit(att);
                let bonus =
                    att_stats.bonus_against_armor(att.kind, target.kind.armor_class()) as i64;
                let supply_pct = if att.supplied {
                    100i64
                } else {
                    state.config.unsupplied_attack_percent as i64
                };
                let tech_att_pct =
                    100i64 + state.tech_attack_bonus_percent(att.owner, att.kind) as i64;
                let (is_assault, att_amp) = unit_army_flags
                    .get(&att_id)
                    .map(|(_, tgt, amp)| (*tgt == Some(pid), amp.clone()))
                    .unwrap_or((false, AmphibiousState::OnLand));
                let assault_pct = if is_assault {
                    state.config.assault_attack_percent as i64
                } else {
                    100i64
                };
                let (terrain_att_pct, _) = state
                    .config
                    .terrain_combat_modifiers(prov_terrain, att.kind);
                let stack_cnt = count_by_owner.get(&att.owner).copied().unwrap_or(1);
                let stack_eff = state
                    .config
                    .stacking_efficiency_percent(stack_cnt, att.kind == UnitKind::Aircraft);
                // Tropas em navio de transporte ou embarcando têm ataque quase nulo (10%).
                let amp_att_pct = match att_amp {
                    AmphibiousState::OnLand => 100i64,
                    _ => 10i64,
                };
                let eff_milli =
                    (att_stats.attack as i64 * bonus * supply_pct * tech_att_pct * assault_pct)
                        / 100_000;
                let eff_milli = (eff_milli * terrain_att_pct * stack_eff * amp_att_pct) / 1_000_000;
                incoming_milli += eff_milli / enemy_targets.max(1);
            }

            if attacked {
                let incoming = ((incoming_milli + 500) / 1000) as i32;
                let tech_def = state.tech_defense_bonus(target.owner, target.kind);
                let (_, terrain_def) = state
                    .config
                    .terrain_combat_modifiers(prov_terrain, target.kind);
                let (fortified, target_amp) = unit_army_flags
                    .get(&target_id)
                    .map(|(f, _, amp)| (*f, amp.clone()))
                    .unwrap_or((false, AmphibiousState::OnLand));
                let fortify_def = if fortified {
                    state.config.fortify_defense_bonus
                } else {
                    0
                };
                let prov_b_def = if prov_owner.is_some_and(|po| state.are_allied(po, target.owner))
                {
                    building_def
                } else {
                    0
                };
                let raw_def = state.stats_for_unit(target).defense
                    + terrain_def
                    + tech_def
                    + fortify_def
                    + prov_b_def;
                // Vulnerabilidade anfíbia: 0.25x defesa durante Embarking/Disembarking/TransportShip!
                let def = match target_amp {
                    AmphibiousState::OnLand => raw_def,
                    _ => raw_def / 4,
                };
                damage.push((target_id, (incoming - def).max(1)));
            }
        }
    }

    for (id, d) in damage {
        if let Some(u) = state.units.get_mut(&id) {
            u.hp -= d;
        }
    }

    // Combates reduzem a moral, mas não danificam construções. Elas só são
    // removidas quando a província é efetivamente conquistada.
    let m_pen = state.config.morale_combat_penalty;
    let mut attack_alerts: Vec<(PlayerId, ProvinceId, String)> = Vec::new();
    for pid in combat_provinces {
        if let Some(prov) = state.provinces.get_mut(&pid) {
            if !prov.is_sea && m_pen > 0 {
                prov.morale = prov.morale.saturating_sub(m_pen);
            }
            if let Some(po) = prov.owner {
                attack_alerts.push((po, pid, prov.name.clone()));
            }
        }
    }
    for (owner, pid, pname) in attack_alerts {
        // Evita flood: só registra novo alerta de combate se não houve alerta nessa província nos últimos 10 ticks.
        let recent = state.players.get(&owner).is_some_and(|pl| {
            pl.intel_reports.iter().any(|r| {
                r.province == pid
                    && r.category == "Alerta de Ataque"
                    && state.tick.saturating_sub(r.tick) < 10
            })
        });
        if !recent {
            state.push_intel_report(
                owner,
                pid,
                "Alerta de Ataque",
                false,
                format!("Suas forças em {pname} estão sob ataque!"),
            );
        }
    }

    // Aquisição automática: artilharia e forças navais paradas escolhem o
    // contato hostil visível mais próximo que esteja dentro do alcance.
    // Cada exército procura a cada cinco ticks, mas em fases diferentes. Um
    // índice por província restringe os candidatos à área coberta pelo radar.
    const AUTO_TARGET_SCAN_INTERVAL: u64 = 5;
    let scan_phase = state.tick % AUTO_TARGET_SCAN_INTERVAL;
    let mut armies_by_province: BTreeMap<ProvinceId, Vec<ArmyId>> = BTreeMap::new();
    let mut armies_by_edge: BTreeMap<(ProvinceId, ProvinceId), Vec<ArmyId>> = BTreeMap::new();
    for army in state.armies.values() {
        for (province_id, _) in force_position_anchors(state, army) {
            armies_by_province
                .entry(province_id)
                .or_default()
                .push(army.id);
        }
        if let Some((edge, _)) = force_edge_position(state, army) {
            armies_by_edge.entry(edge).or_default().push(army.id);
        }
    }
    let auto_targets: Vec<(ArmyId, Option<ProvinceId>)> = state
        .armies
        .values()
        .filter(|army| army.id % AUTO_TARGET_SCAN_INTERVAL == scan_phase)
        .filter(|army| army.movement.is_none() || army.paused || army.attack_target.is_some())
        .filter_map(|army| {
            if state
                .players
                .get(&army.owner)
                .is_none_or(|player| player.resources.metal <= 0)
            {
                return Some((army.id, None));
            }
            let max_range = army
                .units
                .iter()
                .filter_map(|uid| state.units.get(uid))
                .filter(|unit| unit.hp > 0 && unit.kind != UnitKind::Aircraft)
                .map(|unit| state.stats_for_unit(unit).attack_range_km)
                .max()
                .unwrap_or(0);
            if max_range == 0 {
                return None;
            }
            let max_radar = army
                .units
                .iter()
                .filter_map(|uid| state.units.get(uid))
                .filter(|unit| unit.hp > 0)
                .map(|unit| state.stats_for_unit(unit).effective_radar_range_km())
                .max()
                .unwrap_or(0);
            let mut nearby_ids: BTreeSet<ArmyId> =
                provinces_in_army_range(state, army, max_range.min(max_radar))
                    .into_iter()
                    .filter_map(|province_id| armies_by_province.get(&province_id))
                    .flatten()
                    .copied()
                    .collect();
            // Forças podem estar próximas no meio de um trecho longo, mesmo
            // quando ambas ainda estão longe dos centroides das extremidades.
            if let Some((edge, _)) = force_edge_position(state, army) {
                if let Some(ids) = armies_by_edge.get(&edge) {
                    nearby_ids.extend(ids.iter().copied());
                }
            }
            let target = nearby_ids
                .into_iter()
                .filter_map(|army_id| state.armies.get(&army_id))
                .filter(|hostile| !state.are_allied(army.owner, hostile.owner))
                .filter(|hostile| {
                    army.attack_target
                        .is_none_or(|target| hostile.location == target)
                })
                .filter_map(|hostile| {
                    let distance = army_distance_km(state, army, hostile)?;
                    (distance <= max_range && distance <= max_radar)
                        .then_some((distance, hostile.location))
                })
                .min();
            Some((army.id, target.map(|(_, province)| province)))
        })
        .collect();
    for (army_id, target) in auto_targets {
        let stop_to_fire = target.is_some()
            && state
                .armies
                .get(&army_id)
                .is_some_and(|army| army.movement.is_some());
        if let Some(army) = state.armies.get_mut(&army_id) {
            army.bombard_target = target;
            if stop_to_fire {
                army.attack_target = None;
                // Mantém o progresso do trecho e apenas pausa no ponto atual;
                // remover o movimento faria a unidade voltar ao centro anterior.
                army.paused = true;
            }
        }
    }

    // Ataques à distância de artilharia e forças navais contra contatos visíveis.
    let bombardments: Vec<(ArmyId, PlayerId, ProvinceId, ProvinceId, Vec<UnitId>)> = state
        .armies
        .values()
        .filter_map(|a| {
            let tgt = a.bombard_target?;
            Some((a.id, a.owner, a.location, tgt, a.units.clone()))
        })
        .collect();
    let mut clear_bombard: Vec<ArmyId> = Vec::new();
    let mut new_impacts: Vec<RangedImpact> = Vec::new();
    for (aid, owner, loc, tgt, members) in bombardments {
        if state
            .armies
            .get(&aid)
            .is_some_and(|army| army.ranged_cooldown_ticks > 0)
        {
            continue;
        }
        let hostile_armies_in_range: Vec<(ArmyId, u32)> = state
            .armies
            .values()
            .filter(|hostile| {
                hostile.location == tgt
                    && !state.are_allied(owner, hostile.owner)
                    && hostile
                        .units
                        .iter()
                        .any(|uid| state.units.get(uid).is_some_and(|unit| unit.hp > 0))
            })
            .filter_map(|hostile| {
                let attacker = state.armies.get(&aid)?;
                army_distance_km(state, attacker, hostile).map(|distance| (hostile.id, distance))
            })
            .collect();
        let distance_km = hostile_armies_in_range
            .iter()
            .map(|(_, distance)| *distance)
            .min()
            .or_else(|| shortest_distance_km(&state.provinces, loc, tgt));
        let max_range = members
            .iter()
            .filter_map(|uid| state.units.get(uid))
            .map(|unit| state.stats_for_unit(unit).attack_range_km)
            .max()
            .unwrap_or(0);
        let valid_pos = distance_km.is_some_and(|distance| max_range > 0 && distance <= max_range);
        if !valid_pos {
            clear_bombard.push(aid);
            continue;
        }
        let ranged_members: Vec<UnitId> = members
            .into_iter()
            .filter(|uid| {
                state.units.get(uid).is_some_and(|unit| {
                    unit.hp > 0
                        && distance_km.is_some_and(|distance| {
                            state.stats_for_unit(unit).attack_range_km >= distance
                        })
                })
            })
            .collect();
        if ranged_members.is_empty() {
            clear_bombard.push(aid);
            continue;
        }
        let hostile_army_ids: BTreeSet<ArmyId> = hostile_armies_in_range
            .iter()
            .filter(|(_, distance)| *distance <= max_range)
            .map(|(army_id, _)| *army_id)
            .collect();
        let hostile_ids: Vec<UnitId> = state
            .armies
            .values()
            .filter(|army| hostile_army_ids.contains(&army.id))
            .flat_map(|army| army.units.iter().copied())
            .filter(|uid| state.units.get(uid).is_some_and(|unit| unit.hp > 0))
            .collect();
        let mut salvo_damage: Vec<(UnitId, i32)> = Vec::new();
        if !hostile_ids.is_empty() {
            let cnt = (hostile_ids.len() as i64).max(1);
            for &hid in &hostile_ids {
                let h = &state.units[&hid];
                let mut total_eff: i64 = 0;
                for &attacker_id in &ranged_members {
                    let attacker = &state.units[&attacker_id];
                    let attacker_stats = state.stats_for_unit(attacker);
                    let bonus = attacker_stats.bonus_against(h.kind) as i64;
                    let sup = if attacker.supplied {
                        100i64
                    } else {
                        state.config.unsupplied_attack_percent as i64
                    };
                    let tech_att =
                        100i64 + state.tech_attack_bonus_percent(owner, attacker.kind) as i64;
                    total_eff +=
                        (attacker_stats.attack as i64 * bonus * sup * tech_att) / 1_000_000;
                }
                let inc = ((total_eff + cnt / 2) / cnt) as i32;
                let def =
                    state.stats_for_unit(h).defense + state.tech_defense_bonus(h.owner, h.kind);
                salvo_damage.push((hid, (inc - def).max(1)));
            }
        }
        if !salvo_damage.is_empty() {
            let distance = distance_km.unwrap_or(0);
            let travel_ticks = 50u64.saturating_add(u64::from(distance).saturating_mul(2));
            new_impacts.push(RangedImpact {
                impact_tick: state.tick.saturating_add(travel_ticks.max(1)),
                attacker: owner,
                target_province: tgt,
                damage: salvo_damage,
            });
            let is_navy = ranged_members.iter().any(|uid| {
                state
                    .units
                    .get(uid)
                    .is_some_and(|unit| unit.kind == UnitKind::Navy)
            });
            if let Some(army) = state.armies.get_mut(&aid) {
                // 15 s para artilharia e 20 s para navios em velocidade 10x.
                army.ranged_cooldown_ticks = if is_navy { 200 } else { 150 };
            }
        }
        let coast_info = state
            .provinces
            .get(&tgt)
            .and_then(|tp| tp.owner.map(|po| (po, tp.name.clone())));
        let hostile_coast = coast_info
            .as_ref()
            .is_some_and(|(po, _)| !state.are_allied(*po, owner));
        if hostile_coast {
            if let Some(tp) = state.provinces.get_mut(&tgt) {
                tp.morale = tp.morale.saturating_sub(m_pen.min(5));
            }
            if let Some((def_owner, pname)) = coast_info {
                let recent = state.players.get(&def_owner).is_some_and(|pl| {
                    pl.intel_reports.iter().any(|r| {
                        r.province == tgt
                            && r.category == "Alerta de Ataque"
                            && state.tick.saturating_sub(r.tick) < 10
                    })
                });
                if !recent {
                    state.push_intel_report(
                        def_owner,
                        tgt,
                        "Alerta de Ataque",
                        false,
                        format!("{pname} está sob ataque inimigo à distância!"),
                    );
                }
            }
        } else if hostile_ids.is_empty() {
            // Alvo tornou-se aliado e não há hostis: encerra bombardeio automaticamente.
            clear_bombard.push(aid);
        }
    }
    for aid in clear_bombard {
        if let Some(a) = state.armies.get_mut(&aid) {
            a.bombard_target = None;
        }
    }
    state.ranged_impacts.extend(new_impacts);

    // Informa explicitamente a perda do exército; sem isso o marcador apenas
    // desaparecia e uma derrota na estrada parecia teleport ou falha visual.
    let destroyed_armies: Vec<(ArmyId, PlayerId, ProvinceId)> = state
        .armies
        .values()
        .filter(|army| {
            !army.units.is_empty()
                && army
                    .units
                    .iter()
                    .all(|uid| state.units.get(uid).is_none_or(|unit| unit.hp <= 0))
        })
        .map(|army| (army.id, army.owner, army.location))
        .collect();
    for (army, owner, province) in destroyed_armies {
        let place = state
            .provinces
            .get(&province)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("#{province}"));
        state.push_intel_report(
            owner,
            province,
            "Relatório de Combate",
            false,
            format!("Exército #{army} foi destruído em {place}."),
        );
    }

    prune_dead_units_and_empty_armies(state);
}

fn capture(state: &mut GameState) {
    // Somente infantaria ocupa e conquista território; as demais armas apenas apoiam.
    let mut owners: BTreeMap<ProvinceId, BTreeSet<PlayerId>> = BTreeMap::new();
    let mut infantry_owners: BTreeMap<ProvinceId, BTreeSet<PlayerId>> = BTreeMap::new();
    for u in state.units.values() {
        owners.entry(u.location).or_default().insert(u.owner);
        if u.kind == UnitKind::Infantry {
            infantry_owners
                .entry(u.location)
                .or_default()
                .insert(u.owner);
        }
    }
    let init_morale = state.config.conquest_initial_morale;
    let occ_ticks = state.config.occupation_duration_ticks;
    for (pid, set) in owners {
        if has_hostiles(state, &set) {
            continue;
        }
        if state.provinces.get(&pid).is_none_or(|p| p.is_sea) {
            for a in state.armies.values_mut() {
                if a.location == pid && a.attack_target == Some(pid) {
                    a.attack_target = None;
                }
            }
            continue;
        }
        let Some(captors) = infantry_owners.get(&pid) else {
            for a in state.armies.values_mut() {
                if a.location == pid && a.attack_target == Some(pid) {
                    a.attack_target = None;
                }
            }
            continue;
        };
        let Some(&captor) = captors.iter().next() else {
            continue;
        };
        let already_ally = state
            .provinces
            .get(&pid)
            .and_then(|p| p.owner)
            .is_some_and(|cur| captors.iter().any(|&owner| state.are_allied(cur, owner)));
        if !already_ally {
            let is_core = state
                .players
                .get(&captor)
                .is_some_and(|pl| pl.core_provinces.contains(&pid));
            if let Some(p) = state.provinces.get_mut(&pid) {
                p.owner = Some(captor);
                p.buildings.clear();
                if !is_core {
                    p.morale = init_morale;
                    p.occupation_ticks = occ_ticks;
                }
            }
            // Cancela ordens de produção e construção do antigo dono nesta província.
            state
                .production
                .retain(|o| o.province != pid || o.owner == captor);
            state
                .constructions
                .retain(|c| c.province != pid || c.owner == captor);
        }
        for a in state.armies.values_mut() {
            if a.location == pid && a.attack_target == Some(pid) {
                a.attack_target = None;
            }
        }
    }
}

fn check_victory(state: &mut GameState) {
    let total_vp = state.total_victory_points() as u64;
    if total_vp == 0 || state.players.is_empty() {
        return;
    }

    let mut owned_vp: BTreeMap<PlayerId, u64> = BTreeMap::new();
    let mut owned_counts: BTreeMap<PlayerId, u64> = BTreeMap::new();
    for p in state.provinces.values() {
        if !p.is_sea {
            if let Some(owner) = p.owner {
                *owned_counts.entry(owner).or_default() += 1;
                *owned_vp.entry(owner).or_default() += p.victory_points as u64;
            }
        }
    }

    // Condição 1 (E3): Vitória por Pontos de Vitória (meta fixa do cenário ou % do total de VP).
    if let Some(target_vp) = state.victory_points_target {
        let tgt = target_vp.max(1) as u64;
        for (&pid, &vp) in &owned_vp {
            if vp >= tgt {
                state.finished = true;
                state.winner = Some(pid);
                return;
            }
        }
    } else {
        let threshold = state.config.victory_control_percent as u64;
        for (&pid, &vp) in &owned_vp {
            if vp * 100 >= total_vp * threshold {
                state.finished = true;
                state.winner = Some(pid);
                return;
            }
        }
    }

    // Condição 2: eliminação de todos os adversários (em partidas com 2+ jogadores).
    if state.players.len() >= 2 {
        let mut active: Vec<PlayerId> = Vec::new();
        for &pid in state.players.keys() {
            let has_prov = owned_counts.get(&pid).copied().unwrap_or(0) > 0;
            let has_unit = state.units.values().any(|u| u.owner == pid);
            if has_prov || has_unit {
                active.push(pid);
            }
        }
        if active.len() == 1 {
            state.finished = true;
            state.winner = Some(active[0]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{apply, Command, CommandError};

    fn run(s: &mut GameState, n: u32) {
        for _ in 0..n {
            tick(s);
        }
    }

    fn resolve_next_ranged_impact(s: &mut GameState) {
        let impact_tick = s
            .ranged_impacts
            .iter()
            .map(|impact| impact.impact_tick)
            .min()
            .expect("uma salva deve estar em voo");
        while s.tick <= impact_tick {
            tick(s);
        }
    }

    #[test]
    fn save_antigo_separa_exercito_misto_por_dominio() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        let land = s.spawn_army_for_unit(Unit {
            id: 100,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.units.insert(
            101,
            Unit {
                id: 101,
                owner: 1,
                kind: UnitKind::Aircraft,
                hp: 100,
                location: 1,
                movement: None,
                supplied: true,
            },
        );
        s.armies.get_mut(&land).unwrap().units.push(101);

        tick(&mut s);

        let same_owner: Vec<&Army> = s.armies.values().filter(|a| a.owner == 1).collect();
        assert_eq!(same_owner.len(), 2);
        assert_eq!(s.armies[&land].units, vec![100]);
        let air = same_owner
            .iter()
            .find(|a| a.units == vec![101])
            .expect("aeronave deve ganhar um exército separado");
        assert_ne!(air.id, land);
        assert_eq!(air.location, 1);
        assert_eq!(air.home_base, Some(1));
    }

    #[test]
    fn formar_exercito_nao_aceita_dominios_diferentes() {
        let mut s = GameState::demo();
        let land = Unit {
            id: 100,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        };
        let air = Unit {
            id: 101,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        };
        s.units.insert(land.id, land);
        s.units.insert(air.id, air);

        assert_eq!(
            apply(
                &mut s,
                1,
                Command::FormArmy {
                    units: vec![100, 101]
                }
            ),
            Err(CommandError::InvalidTarget)
        );
    }

    #[test]
    fn esquadroes_aereos_se_fundem_em_exercito_real_ao_pousar() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::Airbase,
            BuildingInstance {
                kind: BuildingKind::Airbase,
                hp: 100,
                max_hp: 100,
            },
        );

        for uid in [100, 101] {
            let aid = s.spawn_army_for_unit(Unit {
                id: uid,
                owner: 1,
                kind: UnitKind::Aircraft,
                hp: 100,
                location: 2,
                movement: None,
                supplied: true,
            });
            let movement = Movement::new(VecDeque::from([1]), 1, false);
            let army = s.armies.get_mut(&aid).unwrap();
            army.movement = Some(movement.clone());
            army.air_mission = Some(AirMission {
                kind: AirMissionKind::Strike,
                home_base: 1,
                target: 2,
                returning: true,
                patrol_fuel_ticks: 0,
                intercept_cooldown_ticks: 0,
            });
            s.units.get_mut(&uid).unwrap().movement = Some(movement);
        }

        tick(&mut s);

        let air_armies: Vec<&Army> = s
            .armies
            .values()
            .filter(|army| {
                army.owner == 1
                    && army
                        .units
                        .iter()
                        .all(|uid| s.units[uid].kind == UnitKind::Aircraft)
            })
            .collect();
        assert_eq!(air_armies.len(), 1);
        assert_eq!(air_armies[0].units, vec![100, 101]);
        assert_eq!(air_armies[0].location, 1);
        assert!(air_armies[0].refuel_ticks_left > 0);
    }

    #[test]
    fn renda_e_paga_a_cada_intervalo() {
        let mut s = GameState::demo();
        run(&mut s, INCOME_INTERVAL as u32);
        assert_eq!(s.players[&1].resources.money, 1050);
    }

    #[test]
    fn producao_cria_unidade_e_cobra_custo() {
        let mut s = GameState::demo();
        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        )
        .unwrap();
        assert_eq!(s.players[&1].resources.money, 900);
        let build = s.config.unit(UnitKind::Infantry).build_ticks;
        run(&mut s, build);
        assert_eq!(s.units.len(), 1);
    }

    #[test]
    fn unidade_especifica_usa_atributos_proprios_sem_quebrar_categoria() {
        let mut s = GameState::demo();
        let mut stats = s.config.unit(UnitKind::Infantry).clone();
        stats.cost = Resources {
            money: 7,
            metal: 0,
            oil: 0,
        };
        stats.max_hp = 333;
        stats.build_ticks = 1;
        s.config.unit_definitions.insert(
            "infantaria-teste".into(),
            crate::UnitDefinition {
                id: "infantaria-teste".into(),
                name: "Infantaria Teste".into(),
                kind: UnitKind::Infantry,
                stats,
            },
        );
        apply(
            &mut s,
            1,
            Command::ProduceUnit {
                province: 1,
                definition_id: "infantaria-teste".into(),
            },
        )
        .unwrap();
        assert_eq!(s.players[&1].resources.money, 993);
        tick(&mut s);
        let unit = s.units.values().find(|unit| unit.hp == 333).unwrap();
        assert_eq!(unit.kind, UnitKind::Infantry);
        assert_eq!(s.unit_definition_id(unit.id), Some("infantaria-teste"));
    }

    #[test]
    fn nao_produz_em_provincia_alheia() {
        let mut s = GameState::demo();
        let r = apply(
            &mut s,
            1,
            Command::Produce {
                province: 4,
                kind: UnitKind::Infantry,
            },
        );
        assert_eq!(r, Err(CommandError::NotYourProvince));
    }

    #[test]
    fn unidade_anda_e_conquista() {
        let mut s = GameState::demo();
        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        )
        .unwrap();
        let build = s.config.unit(UnitKind::Infantry).build_ticks;
        run(&mut s, build);
        apply(&mut s, 1, Command::Move { unit: 1, to: 3 }).unwrap();
        let leg = s.config.unit(UnitKind::Infantry).travel_ticks(400, false);
        run(&mut s, leg * 2);
        assert_eq!(s.units[&1].location, 3);
        assert_eq!(s.provinces[&2].owner, Some(1));
        assert_eq!(s.provinces[&3].owner, Some(1));
    }

    #[test]
    fn unidade_lenta_leva_mais_ticks_que_rapida_na_mesma_rota() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        s.units.insert(
            1,
            Unit {
                id: 1,
                owner: 1,
                kind: UnitKind::Infantry,
                hp: s.config.unit(UnitKind::Infantry).max_hp,
                location: 1,
                movement: None,
                supplied: true,
            },
        );
        s.units.insert(
            2,
            Unit {
                id: 2,
                owner: 1,
                kind: UnitKind::Tank,
                hp: s.config.unit(UnitKind::Tank).max_hp,
                location: 1,
                movement: None,
                supplied: true,
            },
        );
        apply(&mut s, 1, Command::Move { unit: 1, to: 3 }).unwrap();
        apply(&mut s, 1, Command::Move { unit: 2, to: 3 }).unwrap();

        // 2 arestas de 400 km: Tanque leva 4 ticks (2+2), Infantaria leva 8 ticks (4+4).
        run(&mut s, 4);
        assert_eq!(s.units[&2].location, 3);
        assert_eq!(s.units[&1].location, 2);

        run(&mut s, 4);
        assert_eq!(s.units[&1].location, 3);
    }

    #[test]
    fn dijkstra_minimiza_tempo_e_nao_numero_de_saltos() {
        let income = Resources::default();
        let nb = |id, km| Neighbor { id, km, sea: false };
        let mut s = GameState::default();
        for (id, neighbors) in [
            (1, vec![nb(3, 1000), nb(2, 150)]),
            (2, vec![nb(1, 150), nb(3, 150)]),
            (3, vec![nb(1, 1000), nb(2, 150)]),
        ] {
            s.provinces.insert(
                id,
                Province {
                    id,
                    name: format!("P{id}"),
                    owner: Some(1),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors,
                    income,
                    buildings: BTreeMap::new(),
                    morale: 100,
                    occupation_ticks: 0,
                    victory_points: 1,
                    is_key_province: false,
                },
            );
        }
        let path =
            crate::commands::find_path(&s.provinces, 1, 3, UnitKind::Infantry, &s.config).unwrap();
        assert_eq!(path.into_iter().collect::<Vec<_>>(), vec![2, 3]);
    }

    #[test]
    fn combate_causa_dano_aos_dois_lados() {
        let mut s = GameState::demo();
        for (id, owner) in [(1u64, 1u32), (2, 2)] {
            s.units.insert(
                id,
                Unit {
                    id,
                    owner,
                    kind: UnitKind::Infantry,
                    hp: 100,
                    location: 2,
                    movement: None,
                    supplied: true,
                },
            );
        }
        tick(&mut s);
        assert!(s.units[&1].hp < 100);
        assert!(s.units[&2].hp < 100);
    }

    #[test]
    fn contra_ataque_artilharia_causa_mais_dano_em_tanque_que_infantaria() {
        let mut s1 = GameState::demo();
        s1.units.insert(
            1,
            Unit {
                id: 1,
                owner: 1,
                kind: UnitKind::Artillery,
                hp: 90,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
        s1.units.insert(
            2,
            Unit {
                id: 2,
                owner: 2,
                kind: UnitKind::Tank,
                hp: 200,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
        tick(&mut s1);
        let dmg_by_artillery = 200 - s1.units[&2].hp;

        let mut s2 = GameState::demo();
        s2.units.insert(
            1,
            Unit {
                id: 1,
                owner: 1,
                kind: UnitKind::Infantry,
                hp: 100,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
        s2.units.insert(
            2,
            Unit {
                id: 2,
                owner: 2,
                kind: UnitKind::Tank,
                hp: 200,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
        tick(&mut s2);
        let dmg_by_infantry = 200 - s2.units[&2].hp;

        assert!(dmg_by_artillery > dmg_by_infantry * 5);
    }

    #[test]
    fn retirada_desengaja_unidade_em_combate() {
        let mut s = GameState::demo();
        s.units.insert(
            1,
            Unit {
                id: 1,
                owner: 1,
                kind: UnitKind::Tank,
                hp: 200,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
        s.units.insert(
            2,
            Unit {
                id: 2,
                owner: 2,
                kind: UnitKind::Infantry,
                hp: 100,
                location: 2,
                movement: None,
                supplied: true,
            },
        );

        // Movimento normal fica bloqueado enquanto há inimigo na província.
        apply(&mut s, 1, Command::Move { unit: 1, to: 1 }).unwrap();
        run(&mut s, 2);
        assert_eq!(s.units[&1].location, 2);

        // Retirada tática para província adjacente segura (1) funciona.
        apply(&mut s, 1, Command::Retreat { unit: 1, to: 1 }).unwrap();
        run(&mut s, 2);
        assert_eq!(s.units[&1].location, 1);
    }

    #[test]
    fn unidade_cercada_perde_suprimento_e_sofre_atrito() {
        let mut s = GameState::demo();
        // Jogador 1 está apenas na província 1; colocamos unidade dele isolada na província 3
        // (sem adjacência a províncias supridas de J1).
        s.units.insert(
            1,
            Unit {
                id: 1,
                owner: 1,
                kind: UnitKind::Infantry,
                hp: 100,
                location: 3,
                movement: None,
                supplied: true,
            },
        );
        // Bloqueia província 2 com inimigo para garantir isolamento.
        s.provinces.get_mut(&2).unwrap().owner = Some(2);
        run(&mut s, INCOME_INTERVAL as u32);
        assert!(!s.units[&1].supplied);
        assert!(s.units[&1].hp < 100);
    }

    #[test]
    fn petroleo_so_e_consumido_em_movimento_e_retomada_e_automatica() {
        let mut s = GameState::demo();
        for province in s.provinces.values_mut() {
            province.income.oil = 0;
        }
        s.players.get_mut(&1).unwrap().fuel_ground = 0;
        let army = s.spawn_army_for_unit(Unit {
            id: 701,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });

        apply(&mut s, 1, Command::MoveArmy { army, to: 2 }).unwrap();
        let before = s.armies[&army].movement.as_ref().unwrap().ticks_left;
        tick(&mut s);
        assert_eq!(
            s.armies[&army].movement.as_ref().unwrap().ticks_left,
            before
        );

        s.players.get_mut(&1).unwrap().fuel_ground = 1_000;
        tick(&mut s);
        assert!(s.armies[&army].movement.as_ref().unwrap().ticks_left < before);
        assert!(s.players[&1].fuel_ground < 1_000);

        if let Some(a) = s.armies.get_mut(&army) {
            a.movement = None;
        }
        s.units.get_mut(&701).unwrap().movement = None;
        let stopped_fuel = s.players[&1].fuel_ground;
        s.players.get_mut(&1).unwrap().resources.oil = 0;
        run(&mut s, INCOME_INTERVAL as u32);
        assert_eq!(s.players[&1].fuel_ground, stopped_fuel);
        assert_eq!(s.units[&701].hp, 100);
        assert!(s.units[&701].supplied);
    }

    #[test]
    fn aeronave_reserva_combustivel_de_ida_e_volta_antes_de_decolar() {
        let mut s = GameState::demo();
        s.config.air_mission_max_km = 10_000;
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::Airbase,
            BuildingInstance {
                kind: BuildingKind::Airbase,
                hp: 100,
                max_hp: 100,
            },
        );
        let army = s.spawn_army_for_unit(Unit {
            id: 702,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 120,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.players.get_mut(&1).unwrap().fuel_aviation = 0;
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::LaunchAirMission {
                    army,
                    target: 2,
                    mission: AirMissionKind::Recon,
                },
            ),
            Err(CommandError::NotEnoughResources)
        );

        s.players.get_mut(&1).unwrap().fuel_aviation = 100_000;
        let before = s.players[&1].fuel_aviation;
        apply(
            &mut s,
            1,
            Command::LaunchAirMission {
                army,
                target: 2,
                mission: AirMissionKind::Recon,
            },
        )
        .unwrap();
        assert_eq!(before - s.players[&1].fuel_aviation, 4_000);

        // Mesmo zerando o estoque depois da decolagem, a reserva já paga garante o retorno.
        s.players.get_mut(&1).unwrap().fuel_aviation = 0;
        for _ in 0..2_000 {
            tick(&mut s);
            if s.armies[&army].air_mission.is_none() {
                break;
            }
        }
        assert!(s.armies[&army].air_mission.is_none());
        assert_eq!(s.armies[&army].location, 1);
    }

    #[test]
    fn consumo_terrestre_e_distancia_vezes_litros_por_km() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        for province in s.provinces.values_mut() {
            province.income.oil = 0;
        }
        s.players.get_mut(&1).unwrap().fuel_ground = 10_000;
        let army = s.spawn_army_for_unit(Unit {
            id: 703,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });

        apply(&mut s, 1, Command::MoveArmy { army, to: 2 }).unwrap();
        for _ in 0..2_000 {
            tick(&mut s);
            if s.armies[&army].movement.is_none() {
                break;
            }
        }

        assert_eq!(s.armies[&army].location, 2);
        assert_eq!(s.players[&1].fuel_ground, 10_000 - (400 * 7));
    }

    #[test]
    fn artilharia_ataca_contato_visivel_sem_entrar_na_provincia() {
        let mut s = GameState::demo();
        s.config
            .units
            .get_mut(&UnitKind::Artillery)
            .unwrap()
            .attack_range_km = 500;
        s.config
            .units
            .get_mut(&UnitKind::Artillery)
            .unwrap()
            .radar_range_km = 500;
        let artillery = s.spawn_army_for_unit(Unit {
            id: 704,
            owner: 1,
            kind: UnitKind::Artillery,
            hp: 90,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.spawn_army_for_unit(Unit {
            id: 705,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });

        apply(
            &mut s,
            1,
            Command::AttackProvince {
                army: artillery,
                target: 2,
            },
        )
        .unwrap();
        assert_eq!(s.armies[&artillery].location, 1);
        assert!(s.armies[&artillery].movement.is_none());
        assert_eq!(s.armies[&artillery].bombard_target, Some(2));

        tick(&mut s);
        resolve_next_ranged_impact(&mut s);
        assert!(s.units.get(&705).is_none_or(|unit| unit.hp < 200));
        assert_eq!(s.armies[&artillery].location, 1);
    }

    #[test]
    fn artilharia_adquire_e_ataca_alvo_visivel_automaticamente() {
        let mut s = GameState::demo();
        s.config
            .units
            .get_mut(&UnitKind::Artillery)
            .unwrap()
            .attack_range_km = 500;
        s.config
            .units
            .get_mut(&UnitKind::Artillery)
            .unwrap()
            .radar_range_km = 500;
        let artillery = s.spawn_army_for_unit(Unit {
            id: 706,
            owner: 1,
            kind: UnitKind::Artillery,
            hp: 90,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.spawn_army_for_unit(Unit {
            id: 707,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });

        for _ in 0..5 {
            tick(&mut s);
            if s.armies[&artillery].bombard_target.is_some() {
                break;
            }
        }
        assert_eq!(s.armies[&artillery].bombard_target, Some(2));
        assert_eq!(s.units[&707].hp, 200, "dano não pode ser instantâneo");
        assert_eq!(s.armies[&artillery].ranged_cooldown_ticks, 150);
        resolve_next_ranged_impact(&mut s);
        assert!(s.units.get(&707).is_none_or(|unit| unit.hp < 200));
        assert_eq!(s.armies[&artillery].location, 1);
    }

    #[test]
    fn artilharia_avanca_e_para_no_alcance_ao_atacar_provincia_distante() {
        let mut s = GameState::demo();
        let stats = s.config.units.get_mut(&UnitKind::Artillery).unwrap();
        stats.attack_range_km = 150;
        stats.radar_range_km = 150;
        let artillery = s.spawn_army_for_unit(Unit {
            id: 7_080,
            owner: 1,
            kind: UnitKind::Artillery,
            hp: 90,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.spawn_army_for_unit(Unit {
            id: 7_090,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });

        apply(
            &mut s,
            1,
            Command::AttackProvince {
                army: artillery,
                target: 2,
            },
        )
        .expect("ataque distante deve criar rota para a artilharia");
        assert!(s.armies[&artillery].movement.is_some());
        assert_eq!(s.armies[&artillery].attack_target, Some(2));
        // Mantém a unidade tempo suficiente no trecho para validar a parada
        // intermediária, independentemente da escala curta do cenário demo.
        if let Some(movement) = s.armies.get_mut(&artillery).unwrap().movement.as_mut() {
            movement.ticks_left = 100;
            movement.ticks_total = 100;
        }
        if let Some(movement) = s.units.get_mut(&7_080).unwrap().movement.as_mut() {
            movement.ticks_left = 100;
            movement.ticks_total = 100;
        }

        for _ in 0..500 {
            tick(&mut s);
            if s.armies[&artillery].bombard_target == Some(2) {
                break;
            }
        }
        let army = &s.armies[&artillery];
        assert_eq!(army.bombard_target, Some(2));
        assert!(army.paused, "deve parar no ponto atual para disparar");
        assert!(
            army.movement.is_some(),
            "deve preservar a posição no trecho"
        );
        assert_eq!(army.attack_target, None);
    }

    #[test]
    fn alcance_na_estrada_usa_distancia_entre_marcadores() {
        let mut s = GameState::demo();
        let stats = s.config.units.get_mut(&UnitKind::Artillery).unwrap();
        stats.attack_range_km = 150;
        stats.radar_range_km = 150;
        let artillery = s.spawn_army_for_unit(Unit {
            id: 708,
            owner: 1,
            kind: UnitKind::Artillery,
            hp: 90,
            location: 1,
            movement: None,
            supplied: true,
        });
        let enemy = s.spawn_army_for_unit(Unit {
            id: 709,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });
        let artillery_move = Movement {
            path: VecDeque::from([2]),
            ticks_left: 200,
            ticks_total: 400,
            retreating: false,
            stop: None,
            direct_km: None,
        };
        let enemy_move = Movement {
            path: VecDeque::from([1]),
            ticks_left: 300,
            ticks_total: 400,
            retreating: false,
            stop: None,
            direct_km: None,
        };
        s.armies.get_mut(&artillery).unwrap().movement = Some(artillery_move.clone());
        s.armies.get_mut(&artillery).unwrap().paused = true;
        s.units.get_mut(&708).unwrap().movement = Some(artillery_move);
        s.armies.get_mut(&enemy).unwrap().movement = Some(enemy_move.clone());
        s.units.get_mut(&709).unwrap().movement = Some(enemy_move);

        assert_eq!(
            shortest_distance_km(&s.provinces, 1, 2),
            Some(400),
            "os centros continuam separados por 400 km"
        );
        assert_eq!(
            army_distance_km(&s, &s.armies[&artillery], &s.armies[&enemy]),
            Some(100),
            "os marcadores na estrada estão separados por somente 100 km"
        );

        for _ in 0..5 {
            tick(&mut s);
            if s.armies[&artillery].bombard_target.is_some() {
                break;
            }
        }
        assert_eq!(s.armies[&artillery].bombard_target, Some(2));
        assert_eq!(s.units[&709].hp, 200, "dano não pode ser instantâneo");
        resolve_next_ranged_impact(&mut s);
        assert!(s.units.get(&709).is_none_or(|unit| unit.hp < 200));
    }

    #[test]
    fn falta_de_metal_bloqueia_ataque_mas_preserva_defesa() {
        let mut s = GameState::demo();
        s.players.get_mut(&1).unwrap().resources.metal = 0;
        s.players.get_mut(&1).unwrap().resources.oil = 100;
        let mover = s.spawn_army_for_unit(Unit {
            id: 710,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        assert_eq!(
            apply(&mut s, 1, Command::MoveArmy { army: mover, to: 2 }),
            Ok(())
        );
        if let Some(army) = s.armies.get_mut(&mover) {
            army.movement = None;
        }
        s.units.get_mut(&710).unwrap().movement = None;
        let attacker = s.spawn_army_for_unit(Unit {
            id: 711,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.spawn_army_for_unit(Unit {
            id: 712,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        });

        assert_eq!(
            apply(
                &mut s,
                1,
                Command::AttackProvince {
                    army: attacker,
                    target: 2,
                },
            ),
            Err(CommandError::NotEnoughResources)
        );

        s.armies.get_mut(&attacker).unwrap().location = 2;
        s.units.get_mut(&711).unwrap().location = 2;
        tick(&mut s);
        assert!(
            s.units[&712].hp < 100,
            "a defesa deve continuar causando dano"
        );
    }

    #[test]
    fn condicao_de_vitoria_encerra_partida_e_bloqueia_comandos() {
        let mut s = GameState::demo();
        // Jogador 1 controla 3 de 4 províncias (75% >= 60%).
        s.provinces.get_mut(&2).unwrap().owner = Some(1);
        s.provinces.get_mut(&3).unwrap().owner = Some(1);
        tick(&mut s);
        assert!(s.finished);
        assert_eq!(s.winner, Some(1));
        let t = s.tick;
        tick(&mut s);
        assert_eq!(s.tick, t); // tick não avança após fim de partida

        let err = apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        );
        assert_eq!(err, Err(CommandError::GameFinished));
    }

    #[test]
    fn terreno_montanha_reduz_velocidade_terrestre_e_da_bonus_de_defesa() {
        let mut s_plains = GameState::demo();
        let mut s_mtn = GameState::demo();
        s_mtn.provinces.get_mut(&2).unwrap().terrain = Terrain::Mountain;

        // Velocidade terrestre: Infantaria leva mais ticks para entrar em Montanha do que em Planície.
        let t_plains = edge_ticks(
            &s_plains.provinces,
            1,
            2,
            UnitKind::Infantry,
            &s_plains.config,
        )
        .unwrap();
        let t_mtn = edge_ticks(&s_mtn.provinces, 1, 2, UnitKind::Infantry, &s_mtn.config).unwrap();
        assert!(t_mtn > t_plains);

        // Aviação ignora penalidade de terreno terrestre.
        let air_plains = edge_ticks(
            &s_plains.provinces,
            1,
            2,
            UnitKind::Aircraft,
            &s_plains.config,
        )
        .unwrap();
        let air_mtn =
            edge_ticks(&s_mtn.provinces, 1, 2, UnitKind::Aircraft, &s_mtn.config).unwrap();
        assert_eq!(air_plains, air_mtn);

        // Combate: bônus de defesa da Montanha reduz o dano sofrido.
        for state in [&mut s_plains, &mut s_mtn] {
            for (id, owner) in [(1u64, 1u32), (2, 2)] {
                state.units.insert(
                    id,
                    Unit {
                        id,
                        owner,
                        kind: UnitKind::Tank,
                        hp: 200,
                        location: 2,
                        movement: None,
                        supplied: true,
                    },
                );
            }
            tick(state);
        }
        assert!(s_mtn.units[&1].hp > s_plains.units[&1].hp);
    }

    #[test]
    fn exercito_formar_mover_na_velocidade_da_mais_lenta_e_dividir() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        // Produz 1 Infantaria (lenta: 4 ticks/400km) e 1 Tanque (rápido: 2 ticks/400km) em 1.
        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        )
        .unwrap();
        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Tank,
            },
        )
        .unwrap();
        run(&mut s, 10);
        assert_eq!(s.units.len(), 2);
        // Unidades ociosas produzidas no mesmo ponto formam um exército real.
        assert_eq!(s.armies.len(), 1);
        let army_id = *s.armies.keys().next().unwrap();
        assert_eq!(s.armies[&army_id].units, vec![1, 2]);

        // Move o exército para província 3 (2 arestas de 400km).
        apply(
            &mut s,
            1,
            Command::MoveArmy {
                army: army_id,
                to: 3,
            },
        )
        .unwrap();
        // Verifica ticks_total da etapa inicial = 4 (velocidade da Infantaria, não do Tanque!).
        let mv = s.armies[&army_id].movement.as_ref().unwrap();
        assert_eq!(mv.ticks_total, 4);
        assert_eq!(mv.ticks_left, 4);

        // Após 2 ticks (tempo que o Tanque sozinho levaria), o exército ainda não chegou em 2.
        run(&mut s, 2);
        assert_eq!(s.armies[&army_id].location, 1);
        assert_eq!(s.units[&2].location, 1);

        // Após mais 2 ticks (4 total), ambos chegam juntos na província 2.
        run(&mut s, 2);
        assert_eq!(s.armies[&army_id].location, 2);
        assert_eq!(s.units[&1].location, 2);
        assert_eq!(s.units[&2].location, 2);

        // Após mais 4 ticks (8 total), ambos chegam na província 3.
        run(&mut s, 4);
        assert_eq!(s.armies[&army_id].location, 3);
        assert!(s.armies[&army_id].movement.is_none());

        // Divide o exército no destino extraindo a unidade 2.
        apply(
            &mut s,
            1,
            Command::SplitArmy {
                army: army_id,
                units: vec![2],
            },
        )
        .unwrap();
        assert_eq!(s.armies.len(), 2);
        assert_eq!(s.armies[&army_id].units, vec![1]);
        let new_id = *s.armies.keys().find(|&&id| id != army_id).unwrap();
        assert_eq!(s.armies[&new_id].units, vec![2]);
        assert_eq!(s.armies[&new_id].location, 3);
        tick(&mut s);
        assert_eq!(
            s.armies.len(),
            2,
            "a divisão manual deve permanecer separada"
        );
    }

    #[test]
    fn exercitos_do_mesmo_dono_juntam_ao_chegar_na_mesma_provincia() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        let a1 = s.spawn_army_for_unit(Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        });
        let a2 = s.spawn_army_for_unit(Unit {
            id: 2,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.next_unit_id = 3;

        apply(&mut s, 1, Command::MoveArmy { army: a2, to: 2 }).unwrap();
        run(&mut s, 2);

        // Ao chegar na província 2, a2 se funde automaticamente com a1.
        assert_eq!(s.armies.len(), 1);
        assert!(s.armies.contains_key(&a1));
        assert_eq!(s.armies[&a1].units, vec![1, 2]);
    }

    #[test]
    fn j4_rota_multiplos_pontos_pausa_e_cancelamento_no_meio() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        let a1 = s.spawn_army_for_unit(Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.next_unit_id = 2;

        // Rota de múltiplos waypoints: 1 -> 3 -> 2 (passa por 2, 3, e volta a 2).
        apply(
            &mut s,
            1,
            Command::MoveArmyRoute {
                army: a1,
                waypoints: vec![3, 2],
            },
        )
        .unwrap();
        let path_vec: Vec<ProvinceId> = s.armies[&a1]
            .movement
            .as_ref()
            .unwrap()
            .path
            .iter()
            .copied()
            .collect();
        assert_eq!(path_vec, vec![2, 3, 2]);

        // Agenda uma emboscada na metade do primeiro trecho e para exatamente ali.
        apply(
            &mut s,
            1,
            Command::SetArmyRouteStop {
                army: a1,
                leg_index: 0,
                progress_per_mille: 500,
            },
        )
        .unwrap();
        run(&mut s, 1);
        assert!(s.armies[&a1].paused);
        assert_eq!(s.armies[&a1].location, 1);
        assert_eq!(s.armies[&a1].movement.as_ref().unwrap().ticks_left, 1);

        // Retoma e completa o restante do trecho até a província 2.
        apply(
            &mut s,
            1,
            Command::SetArmyPaused {
                army: a1,
                paused: false,
            },
        )
        .unwrap();
        run(&mut s, 1);
        assert_eq!(s.armies[&a1].location, 2);
        assert!(s.armies[&a1].movement.is_some());

        // Pausa a unidade no meio do caminho: não avança durante 5 ticks.
        apply(
            &mut s,
            1,
            Command::SetArmyPaused {
                army: a1,
                paused: true,
            },
        )
        .unwrap();
        let ticks_before_pause = s.armies[&a1].movement.as_ref().unwrap().ticks_left;
        run(&mut s, 5);
        assert_eq!(s.armies[&a1].location, 2);
        assert_eq!(
            s.armies[&a1].movement.as_ref().unwrap().ticks_left,
            ticks_before_pause
        );

        // Retoma e chega na província 3.
        apply(
            &mut s,
            1,
            Command::SetArmyPaused {
                army: a1,
                paused: false,
            },
        )
        .unwrap();
        run(&mut s, 2);
        assert_eq!(s.armies[&a1].location, 3);
        assert!(s.armies[&a1].movement.is_some()); // ainda voltaria para 2

        // Parar no meio do caminho preserva a rota e o progresso exato.
        let ticks_before_stop = s.armies[&a1].movement.as_ref().unwrap().ticks_left;
        apply(&mut s, 1, Command::CancelArmyMove { army: a1 }).unwrap();
        assert!(s.armies[&a1].paused);
        assert!(s.armies[&a1].movement.is_some());
        run(&mut s, 4);
        assert_eq!(s.armies[&a1].location, 3);
        assert_eq!(
            s.armies[&a1].movement.as_ref().unwrap().ticks_left,
            ticks_before_stop
        );
    }

    #[test]
    fn nova_rota_no_meio_do_trecho_preserva_posicao_e_progresso() {
        let mut s = GameState::demo();
        let army = s.spawn_army_for_unit(Unit {
            id: 9_010,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        apply(&mut s, 1, Command::MoveArmy { army, to: 4 }).unwrap();
        {
            let movement = s.armies.get_mut(&army).unwrap().movement.as_mut().unwrap();
            movement.ticks_total = 100;
            movement.ticks_left = 60;
        }
        {
            let movement = s.units.get_mut(&9_010).unwrap().movement.as_mut().unwrap();
            movement.ticks_total = 100;
            movement.ticks_left = 60;
        }

        apply(
            &mut s,
            1,
            Command::MoveArmyRoute {
                army,
                waypoints: vec![3, 4],
            },
        )
        .unwrap();

        let army = &s.armies[&army];
        let movement = army.movement.as_ref().unwrap();
        assert_eq!(army.location, 1);
        assert_eq!(movement.path.front(), Some(&2));
        assert_eq!(movement.ticks_total, 100);
        assert_eq!(movement.ticks_left, 60);
    }

    #[test]
    fn j4_fortificar_reduz_dano_e_assalto_aumenta_ataque() {
        let setup = |fortify_def: bool, use_assault: bool| -> (i32, i32) {
            let mut s = GameState::demo();
            s.config.victory_control_percent = 100;
            // Remove construções na província 2 (neutra) e coloca ambos em 2.
            let a_att = s.spawn_army_for_unit(Unit {
                id: 1,
                owner: 1,
                kind: UnitKind::Tank,
                hp: 200,
                location: 1,
                movement: None,
                supplied: true,
            });
            let a_def = s.spawn_army_for_unit(Unit {
                id: 2,
                owner: 2,
                kind: UnitKind::Tank,
                hp: 200,
                location: 2,
                movement: None,
                supplied: true,
            });
            s.next_unit_id = 3;
            if fortify_def {
                apply(&mut s, 2, Command::FortifyArmy { army: a_def }).unwrap();
            }
            if use_assault {
                apply(
                    &mut s,
                    1,
                    Command::AttackProvince {
                        army: a_att,
                        target: 2,
                    },
                )
                .unwrap();
            } else {
                apply(&mut s, 1, Command::MoveArmy { army: a_att, to: 2 }).unwrap();
            }
            // 2 ticks de viagem + 1 tick de combate na chegada.
            run(&mut s, 3);
            (s.units[&1].hp, s.units[&2].hp)
        };

        let (_att_norm, def_norm) = setup(false, false);
        let (_att_fort, def_fort) = setup(true, false);
        let (_att_assault, def_vs_assault) = setup(false, true);

        assert!(
            def_fort > def_norm,
            "exército fortificado ({def_fort}) deve perder menos HP que não fortificado ({def_norm})"
        );
        assert!(
            def_vs_assault < def_norm,
            "assalto explícito deve causar mais dano (def HP {def_vs_assault} < {def_norm})"
        );
    }

    #[test]
    fn j5_so_produz_aeronave_com_base_aerea_e_construcao_sofre_dano_em_combate() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        s.players.get_mut(&1).unwrap().resources = Resources {
            money: 3000,
            metal: 500,
            oil: 500,
        };

        // 1) Sem Base Aérea na província 1, produzir Aviação deve falhar com BuildingRequired.
        let err = apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Aircraft,
            },
        );
        assert_eq!(err, Err(CommandError::BuildingRequired));

        // 2) Constrói Base Aérea (cobra recurso e leva build_ticks).
        let airbase_cost = s.config.building(BuildingKind::Airbase).cost;
        let airbase_ticks = s.config.building(BuildingKind::Airbase).build_ticks;
        let money_before = s.players[&1].resources.money;
        apply(
            &mut s,
            1,
            Command::Construct {
                province: 1,
                kind: BuildingKind::Airbase,
            },
        )
        .unwrap();
        assert_eq!(
            s.players[&1].resources.money,
            money_before - airbase_cost.money
        );
        assert!(!s.provinces[&1].has_operational_building(BuildingKind::Airbase));

        run(&mut s, airbase_ticks);
        assert!(s.provinces[&1].has_operational_building(BuildingKind::Airbase));

        // 3) Agora produzir Aviação na província 1 funciona!
        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Aircraft,
            },
        )
        .unwrap();
        let air_build = s.config.unit(UnitKind::Aircraft).build_ticks;
        run(&mut s, air_build);
        assert!(s.units.values().any(|u| u.kind == UnitKind::Aircraft));

        // 4) Combate na província não danifica construções existentes.
        let airbase_hp_before = s.provinces[&1].buildings[&BuildingKind::Airbase].hp;
        s.spawn_army_for_unit(Unit {
            id: 99,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        tick(&mut s);
        let airbase_hp_after = s.provinces[&1].buildings[&BuildingKind::Airbase].hp;
        assert_eq!(airbase_hp_after, airbase_hp_before);
    }

    #[test]
    fn j6_pesquisa_desbloqueia_unidade_construcao_e_melhora_atributos() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        s.players.get_mut(&1).unwrap().resources = Resources {
            money: 5000,
            metal: 1000,
            oil: 1000,
        };

        // 1) Antes da pesquisa, Mechanized exige tecnologia e RadarStation exige tecnologia.
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::Produce {
                    province: 1,
                    kind: UnitKind::Mechanized,
                },
            ),
            Err(CommandError::TechRequired)
        );
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::Construct {
                    province: 1,
                    kind: BuildingKind::RadarStation,
                },
            ),
            Err(CommandError::TechRequired)
        );

        // 2) Não pode pesquisar Doutrina Mecanizada sem o pré-requisito Logística de Campanha.
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::StartResearch {
                    tech_id: "mechanized_doctrine".into(),
                },
            ),
            Err(CommandError::MissingPrerequisite)
        );

        // 3) Pesquisa Logística de Campanha (cobra custo, bloqueia pesquisa simultânea e melhora velocidade).
        let base_inf_ticks =
            army_edge_ticks_for_player(&s, 1, 1, 2, &[UnitKind::Infantry]).unwrap();
        let log_def = s.config.tech("field_logistics").unwrap().clone();
        let money_before = s.players[&1].resources.money;
        apply(
            &mut s,
            1,
            Command::StartResearch {
                tech_id: "field_logistics".into(),
            },
        )
        .unwrap();
        assert_eq!(
            s.players[&1].resources.money,
            money_before - log_def.cost.money
        );
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::StartResearch {
                    tech_id: "radar_network".into(),
                },
            ),
            Err(CommandError::ResearchBusy)
        );
        run(&mut s, log_def.research_ticks);
        assert!(s.players[&1].researched_techs.contains("field_logistics"));
        let fast_inf_ticks =
            army_edge_ticks_for_player(&s, 1, 1, 2, &[UnitKind::Infantry]).unwrap();
        assert!(
            fast_inf_ticks <= base_inf_ticks,
            "logística deve manter ou reduzir tempo de marcha ({fast_inf_ticks} <= {base_inf_ticks})"
        );

        // 4) Agora pesquisa Doutrina Mecanizada e produz a unidade Mechanized desbloqueada!
        let mech_def = s.config.tech("mechanized_doctrine").unwrap().clone();
        apply(
            &mut s,
            1,
            Command::StartResearch {
                tech_id: "mechanized_doctrine".into(),
            },
        )
        .unwrap();
        run(&mut s, mech_def.research_ticks);
        assert!(s.players[&1]
            .researched_techs
            .contains("mechanized_doctrine"));

        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Mechanized,
            },
        )
        .unwrap();
        let mech_build = s.config.unit(UnitKind::Mechanized).build_ticks;
        run(&mut s, mech_build);
        assert!(s.units.values().any(|u| u.kind == UnitKind::Mechanized));

        // 5) Pesquisa Rede de Radar desbloqueia construção RadarStation e amplia visão da província!
        let radar_def = s.config.tech("radar_network").unwrap().clone();
        apply(
            &mut s,
            1,
            Command::StartResearch {
                tech_id: "radar_network".into(),
            },
        )
        .unwrap();
        run(&mut s, radar_def.research_ticks);
        apply(
            &mut s,
            1,
            Command::Construct {
                province: 1,
                kind: BuildingKind::RadarStation,
            },
        )
        .unwrap();
        let radar_build = s.config.building(BuildingKind::RadarStation).build_ticks;
        run(&mut s, radar_build);
        assert!(s.provinces[&1].has_operational_building(BuildingKind::RadarStation));
        // Província 3 fica a 2 saltos da província 1: agora visível graças à Estação de Radar!
        let vis = s.visible_provinces_for(1);
        assert!(vis.contains(&3));
    }

    #[test]
    fn j7_navio_sai_do_porto_cruza_zonas_maritimas_e_bombardeia_costa() {
        let inc = Resources {
            money: 50,
            metal: 5,
            oil: 2,
        };
        let mut s = GameState {
            next_unit_id: 1,
            next_army_id: 1,
            next_missile_id: 1,
            ..GameState::default()
        };
        s.config.victory_control_percent = 100;

        // Grafo: Costa 1 (J1) <-> Mar 10 <-> Mar 11 <-> Costa 2 (J2) <-> Interior 3 (J2)
        let mut p1 = Province {
            id: 1,
            name: "Porto Sul".into(),
            owner: Some(1),
            terrain: Terrain::Plains,
            is_sea: false,
            neighbors: vec![Neighbor {
                id: 10,
                km: 200,
                sea: true,
            }],
            income: inc,
            buildings: BTreeMap::new(),
            morale: 100,
            occupation_ticks: 0,
            victory_points: 1,
            is_key_province: false,
        };
        p1.buildings.insert(
            BuildingKind::Barracks,
            BuildingInstance {
                kind: BuildingKind::Barracks,
                hp: 120,
                max_hp: 120,
            },
        );
        let mut p2 = Province {
            id: 2,
            name: "Costa Inimiga".into(),
            owner: Some(2),
            terrain: Terrain::Plains,
            is_sea: false,
            neighbors: vec![
                Neighbor {
                    id: 11,
                    km: 200,
                    sea: true,
                },
                Neighbor {
                    id: 3,
                    km: 200,
                    sea: false,
                },
            ],
            income: inc,
            buildings: BTreeMap::new(),
            morale: 100,
            occupation_ticks: 0,
            victory_points: 1,
            is_key_province: false,
        };
        p2.buildings.insert(
            BuildingKind::Barracks,
            BuildingInstance {
                kind: BuildingKind::Barracks,
                hp: 120,
                max_hp: 120,
            },
        );
        let p3 = Province {
            id: 3,
            name: "Interior".into(),
            owner: Some(2),
            terrain: Terrain::Plains,
            is_sea: false,
            neighbors: vec![Neighbor {
                id: 2,
                km: 200,
                sea: false,
            }],
            income: inc,
            buildings: BTreeMap::new(),
            morale: 100,
            occupation_ticks: 0,
            victory_points: 1,
            is_key_province: false,
        };
        let z10 = Province {
            id: 10,
            name: "Atlântico Z1".into(),
            owner: None,
            terrain: Terrain::Sea,
            is_sea: true,
            neighbors: vec![
                Neighbor {
                    id: 1,
                    km: 200,
                    sea: true,
                },
                Neighbor {
                    id: 11,
                    km: 200,
                    sea: true,
                },
            ],
            income: Resources::default(),
            buildings: BTreeMap::new(),
            morale: 100,
            occupation_ticks: 0,
            victory_points: 0,
            is_key_province: false,
        };
        let z11 = Province {
            id: 11,
            name: "Atlântico Z2".into(),
            owner: None,
            terrain: Terrain::Sea,
            is_sea: true,
            neighbors: vec![
                Neighbor {
                    id: 10,
                    km: 200,
                    sea: true,
                },
                Neighbor {
                    id: 2,
                    km: 200,
                    sea: true,
                },
            ],
            income: Resources::default(),
            buildings: BTreeMap::new(),
            morale: 100,
            occupation_ticks: 0,
            victory_points: 0,
            is_key_province: false,
        };
        for p in [p1, p2, p3, z10, z11] {
            s.provinces.insert(p.id, p);
        }
        for (pid, core) in [(1, 1), (2, 2)] {
            s.players.insert(
                pid,
                Player {
                    id: pid,
                    name: format!("J{pid}"),
                    resources: Resources {
                        money: 3000,
                        metal: 500,
                        oil: 500_000,
                    },
                    fuel_ground: 360_000,
                    fuel_aviation: 50_000,
                    refining: RefiningSettings::default(),
                    core_provinces: BTreeSet::from([core]),
                    researched_techs: BTreeSet::new(),
                    active_research: None,
                    research_speed_pct: 100,
                    recon_reveals: BTreeMap::new(),
                    intel_reports: Vec::new(),
                },
            );
        }

        // Província interior (3) não pode construir Porto.
        assert_eq!(
            apply(
                &mut s,
                2,
                Command::Construct {
                    province: 3,
                    kind: BuildingKind::Port
                }
            ),
            Err(CommandError::CoastalRequired)
        );

        // Sem Porto, não produz Marinha; após construir Porto em 1, produz Marinha.
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::Produce {
                    province: 1,
                    kind: UnitKind::Navy
                }
            ),
            Err(CommandError::BuildingRequired)
        );
        apply(
            &mut s,
            1,
            Command::Construct {
                province: 1,
                kind: BuildingKind::Port,
            },
        )
        .unwrap();
        let port_ticks = s.config.building(BuildingKind::Port).build_ticks;
        run(&mut s, port_ticks);
        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Navy,
            },
        )
        .unwrap();
        let navy_ticks = s.config.unit(UnitKind::Navy).build_ticks;
        run(&mut s, navy_ticks);
        let fleet = *s.armies.keys().next().unwrap();

        // Navio não pode navegar por terra (para província 2 sem porto aliado ou interior 3).
        assert_eq!(
            apply(&mut s, 1, Command::MoveArmy { army: fleet, to: 3 }),
            Err(CommandError::NoPath)
        );

        // Coloca guarnição inimiga em Costa 2.
        let enemy_u = Unit {
            id: 50,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 2_000,
            location: 2,
            movement: None,
            supplied: true,
        };
        s.spawn_army_for_unit(enemy_u);

        // Navio sai do Porto 1 e cruza as zonas marítimas 10 -> 11.
        apply(
            &mut s,
            1,
            Command::MoveArmy {
                army: fleet,
                to: 11,
            },
        )
        .unwrap();
        run(&mut s, 6);
        assert_eq!(s.armies[&fleet].location, 11);
        assert_eq!(
            s.provinces[&10].owner, None,
            "zona marítima nunca deve ser capturada"
        );
        assert_eq!(
            s.provinces[&11].owner, None,
            "zona marítima nunca deve ser capturada"
        );

        // Bombardeia a costa inimiga (província 2) a partir da zona marítima 11!
        let hp_before = s.units[&50].hp;
        let bldg_before = s.provinces[&2].buildings[&BuildingKind::Barracks].hp;
        apply(
            &mut s,
            1,
            Command::NavalBombard {
                army: fleet,
                target: 2,
            },
        )
        .unwrap();
        tick(&mut s);
        resolve_next_ranged_impact(&mut s);

        assert!(
            s.units[&50].hp < hp_before,
            "bombardeio naval deve danificar guarnição costeira"
        );
        assert_eq!(
            s.provinces[&2].buildings[&BuildingKind::Barracks].hp,
            bldg_before,
            "bombardeio naval não deve destruir construções costeiras"
        );
    }

    #[test]
    fn j7_missao_aerea_alcance_ataque_recon_e_retorno_obrigatorio() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        s.config.air_mission_max_km = 900; // 1->2 (400km) e 1->3 (800km) dentro; 1->4 (1200km) fora!
        s.config
            .units
            .get_mut(&UnitKind::Aircraft)
            .unwrap()
            .flight_range_km = 900;
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::Airbase,
            BuildingInstance {
                kind: BuildingKind::Airbase,
                hp: 140,
                max_hp: 140,
            },
        );
        let air_army = s.spawn_army_for_unit(Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 120,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.next_unit_id = 2;

        // Alvo 4 está a 1200km > 900km -> OutOfRange!
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::LaunchAirMission {
                    army: air_army,
                    target: 4,
                    mission: AirMissionKind::Recon,
                },
            ),
            Err(CommandError::OutOfRange)
        );

        // 1) Missão de Reconhecimento sobre província 3 (800km): revela 3 e 4 e retorna à base 1!
        assert!(!s.visible_provinces_for(1).contains(&4));
        apply(
            &mut s,
            1,
            Command::LaunchAirMission {
                army: air_army,
                target: 3,
                mission: AirMissionKind::Recon,
            },
        )
        .unwrap();
        assert_eq!(
            s.armies[&air_army]
                .movement
                .as_ref()
                .unwrap()
                .path
                .iter()
                .copied()
                .collect::<Vec<_>>(),
            vec![3],
            "a missão aérea deve voar diretamente ao alvo, sem nós terrestres intermediários"
        );
        // Voo direto de ida + retorno obrigatório também direto.
        run(&mut s, 5);
        assert_eq!(
            s.armies[&air_army].location, 1,
            "esquadrão aéreo deve retornar obrigatoriamente à base de origem"
        );
        assert!(s.armies[&air_army].air_mission.is_none());
        assert!(
            s.visible_provinces_for(1).contains(&4),
            "reconhecimento aéreo deve manter área alvo visível após retorno"
        );

        // 2) Missão de Ataque sobre inimigo em província 3: causa dano e retorna à base 1!
        s.spawn_army_for_unit(Unit {
            id: 2,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 3,
            movement: None,
            supplied: true,
        });
        apply(
            &mut s,
            1,
            Command::LaunchAirMission {
                army: air_army,
                target: 3,
                mission: AirMissionKind::Strike,
            },
        )
        .unwrap();
        run(&mut s, 5);
        assert!(
            s.units[&2].hp < 200,
            "ataque aéreo deve causar dano ao blindado inimigo"
        );
        assert_eq!(
            s.armies[&air_army].location, 1,
            "esquadrão deve retornar à base após ataque aéreo"
        );
    }

    #[test]
    fn ataque_aereo_usa_posicao_real_do_alvo_em_movimento() {
        let mut s = GameState::demo();
        let aircraft_stats = s.config.units.get_mut(&UnitKind::Aircraft).unwrap();
        aircraft_stats.attack_range_km = 150;
        aircraft_stats.radar_range_km = 150;
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::Airbase,
            BuildingInstance {
                kind: BuildingKind::Airbase,
                hp: 100,
                max_hp: 100,
            },
        );
        let aircraft = s.spawn_army_for_unit(Unit {
            id: 8_080,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let enemy = s.spawn_army_for_unit(Unit {
            id: 8_090,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });
        let enemy_move = Movement {
            path: VecDeque::from([1]),
            ticks_left: 100,
            ticks_total: 400,
            retreating: false,
            stop: None,
            direct_km: None,
        };
        s.armies.get_mut(&enemy).unwrap().movement = Some(enemy_move.clone());
        s.units.get_mut(&8_090).unwrap().movement = Some(enemy_move);

        assert_eq!(shortest_distance_km(&s.provinces, 1, 2), Some(400));
        apply(
            &mut s,
            1,
            Command::LaunchAirMission {
                army: aircraft,
                target: 2,
                mission: AirMissionKind::Strike,
            },
        )
        .expect("alvo a 100 km no trecho deve estar dentro do alcance de 150 km");
        assert!(s.armies[&aircraft].air_mission.is_some());
        assert!(s.armies[&aircraft].movement.is_some());
    }

    #[test]
    fn ataque_aereo_reabastece_repete_e_parar_ordena_retorno() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        s.config.air_mission_max_km = 2_000;
        s.config.air_refuel_ticks = 2;
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::Airbase,
            BuildingInstance {
                kind: BuildingKind::Airbase,
                hp: 140,
                max_hp: 140,
            },
        );
        let air = s.spawn_army_for_unit(Unit {
            id: 811,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 120,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.spawn_army_for_unit(Unit {
            id: 812,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 2_000,
            location: 2,
            movement: None,
            supplied: true,
        });
        s.players
            .get_mut(&1)
            .unwrap()
            .recon_reveals
            .insert(2, 10_000);

        apply(
            &mut s,
            1,
            Command::LaunchAirMission {
                army: air,
                target: 2,
                mission: AirMissionKind::Strike,
            },
        )
        .unwrap();
        assert_eq!(s.armies[&air].repeat_air_strike_target, Some(2));

        for _ in 0..30 {
            tick(&mut s);
            if s.armies[&air].air_mission.is_none() && s.armies[&air].refuel_ticks_left > 0 {
                break;
            }
        }
        assert!(s.armies[&air].refuel_ticks_left > 0);
        for _ in 0..4 {
            tick(&mut s);
            if s.armies[&air].air_mission.is_some() {
                break;
            }
        }
        assert!(
            s.armies[&air].air_mission.is_some(),
            "deve decolar novamente depois de reabastecer"
        );

        apply(&mut s, 1, Command::CancelArmyMove { army: air }).unwrap();
        assert_eq!(s.armies[&air].repeat_air_strike_target, None);
        assert!(s.armies[&air]
            .air_mission
            .as_ref()
            .is_some_and(|mission| mission.returning));
        for _ in 0..10 {
            tick(&mut s);
            if s.armies[&air].air_mission.is_none() {
                break;
            }
        }
        assert_eq!(s.armies[&air].location, 1);
        assert!(s.armies[&air].air_mission.is_none());
    }

    #[test]
    fn j8_ocupacao_moral_recuperacao_e_revolta() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        let a1 = s.spawn_army_for_unit(Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.next_unit_id = 2;

        // Conquista província neutra 2 -> entra em ocupação com moral reduzida.
        let travel_ticks = army_edge_ticks_for_player(&s, 1, 1, 2, &[UnitKind::Infantry]).unwrap();
        apply(&mut s, 1, Command::MoveArmy { army: a1, to: 2 }).unwrap();
        run(&mut s, travel_ticks);
        assert_eq!(s.provinces[&2].owner, Some(1));
        assert_eq!(s.provinces[&2].morale, s.config.conquest_initial_morale);
        assert_eq!(
            s.provinces[&2].occupation_ticks,
            s.config.occupation_duration_ticks
        );

        // Retira guarnição e derruba moral abaixo do limite -> revolta devolve a província a neutra!
        let return_ticks = army_edge_ticks_for_player(&s, 1, 2, 1, &[UnitKind::Infantry]).unwrap();
        apply(&mut s, 1, Command::MoveArmy { army: a1, to: 1 }).unwrap();
        run(&mut s, return_ticks);
        s.provinces.get_mut(&2).unwrap().morale = 10;
        tick(&mut s);
        assert_eq!(
            s.provinces[&2].owner, None,
            "província ocupada sem guarnição com moral crítica deve se revoltar"
        );
    }

    #[test]
    fn j8_espionagem_inteligencia_e_sabotagem_deterministicas() {
        let mut s = GameState::demo().with_seed(123);
        s.config.spy_success_percent = 100; // garante sucesso determinístico no teste
        s.players.get_mut(&1).unwrap().resources = Resources {
            money: 2000,
            metal: 100,
            oil: 100,
        };

        assert!(!s.visible_provinces_for(1).contains(&4));
        apply(
            &mut s,
            1,
            Command::DeploySpy {
                target_province: 4,
                mission: SpyMission::Intel,
            },
        )
        .unwrap();
        assert!(
            s.visible_provinces_for(1).contains(&4),
            "espionagem de inteligência deve revelar a província inimiga"
        );
        assert!(!s.players[&1].intel_reports.is_empty());

        let morale_before = s.provinces[&4].morale;
        let bldg_hp_before = s.provinces[&4].buildings[&BuildingKind::Barracks].hp;
        apply(
            &mut s,
            1,
            Command::DeploySpy {
                target_province: 4,
                mission: SpyMission::Sabotage,
            },
        )
        .unwrap();
        assert!(s.provinces[&4].morale < morale_before);
        assert!(s.provinces[&4].buildings[&BuildingKind::Barracks].hp < bldg_hp_before);
    }

    #[test]
    fn j8_missil_tatico_impacto_e_interceptacao_por_antiaerea() {
        let mut s = GameState::demo().with_seed(99);
        s.config.victory_control_percent = 100;
        s.players.get_mut(&1).unwrap().resources = Resources {
            money: 3000,
            metal: 500,
            oil: 500,
        };

        // Sem tecnologia tactical_missiles -> erro TechRequired.
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::LaunchTacticalMissile {
                    from_province: 1,
                    target_province: 4,
                },
            ),
            Err(CommandError::TechRequired)
        );

        // Desbloqueia tecnologia e lança míssil contra província 4 (sem Antiaérea).
        s.players
            .get_mut(&1)
            .unwrap()
            .researched_techs
            .insert("tactical_missiles".into());
        s.spawn_army_for_unit(Unit {
            id: 10,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 4,
            movement: None,
            supplied: true,
        });
        apply(
            &mut s,
            1,
            Command::LaunchTacticalMissile {
                from_province: 1,
                target_province: 4,
            },
        )
        .unwrap();
        assert_eq!(s.missiles.len(), 1);
        let flight_ticks = s.missiles[0].ticks_left;
        let bldg_before = s.provinces[&4].buildings[&BuildingKind::Barracks].hp;
        run(&mut s, flight_ticks);

        assert!(s.missiles.is_empty());
        assert_eq!(s.units[&10].hp, 200 - s.config.missile_unit_damage);
        assert_eq!(
            s.provinces[&4].buildings[&BuildingKind::Barracks].hp,
            bldg_before
        );

        // Agora coloca 2 baterias Antiaéreas em 4 (interceptação alta) e dispara vários mísseis:
        // ao menos um deve ser interceptado deterministicamente!
        s.spawn_army_for_unit(Unit {
            id: 11,
            owner: 2,
            kind: UnitKind::AntiAir,
            hp: 110,
            location: 4,
            movement: None,
            supplied: true,
        });
        s.spawn_army_for_unit(Unit {
            id: 12,
            owner: 2,
            kind: UnitKind::AntiAir,
            hp: 110,
            location: 4,
            movement: None,
            supplied: true,
        });
        s.players.get_mut(&1).unwrap().intel_reports.clear();
        for _ in 0..3 {
            apply(
                &mut s,
                1,
                Command::LaunchTacticalMissile {
                    from_province: 1,
                    target_province: 4,
                },
            )
            .unwrap();
        }
        run(&mut s, flight_ticks);
        assert!(
            s.players[&1]
                .intel_reports
                .iter()
                .any(|r| r.category == "Míssil Interceptado"),
            "baterias Antiaéreas devem interceptar mísseis táticos inimigos"
        );
    }

    #[test]
    fn e2_partida_so_de_bots_termina_por_condicao_de_vitoria() {
        // Cenário 3 nações em linha + 2 províncias neutras: todos controlados pelo bot determinístico.
        let inc = Resources {
            money: 120,
            metal: 35,
            oil: 20,
        };
        let nb = |id| Neighbor {
            id,
            km: 120,
            sea: false,
        };
        let world = World {
            provinces: vec![
                WorldProvince {
                    id: 1,
                    name: "Capital Norte".into(),
                    iso: "N1".into(),
                    country: "NOR".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![nb(2)],
                    income: inc,
                },
                WorldProvince {
                    id: 2,
                    name: "Vale Central".into(),
                    iso: "N2".into(),
                    country: "NEU".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![nb(1), nb(3), nb(4)],
                    income: inc,
                },
                WorldProvince {
                    id: 3,
                    name: "Capital Leste".into(),
                    iso: "L1".into(),
                    country: "LES".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![nb(2), nb(5)],
                    income: inc,
                },
                WorldProvince {
                    id: 4,
                    name: "Capital Sul".into(),
                    iso: "S1".into(),
                    country: "SUL".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![nb(2), nb(5)],
                    income: inc,
                },
                WorldProvince {
                    id: 5,
                    name: "Passagem Sul".into(),
                    iso: "S2".into(),
                    country: "NEU".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![nb(3), nb(4)],
                    income: inc,
                },
            ],
        };
        let scenario = Scenario {
            victory_points_target: Some(12),
            key_provinces: vec!["N1".into(), "L1".into(), "S1".into()],
            players: vec![
                ScenarioPlayer {
                    id: 1,
                    name: "Norte".into(),
                    provinces: vec!["NOR".into()],
                    capital: None,
                    starting_units: vec![UnitKind::Infantry, UnitKind::Infantry, UnitKind::Tank],
                    research_speed_pct: 100,
                    starting_techs: vec![],
                    resource_multipliers: None,
                },
                ScenarioPlayer {
                    id: 2,
                    name: "Leste".into(),
                    provinces: vec!["LES".into()],
                    capital: None,
                    starting_units: vec![UnitKind::Infantry, UnitKind::Tank],
                    research_speed_pct: 100,
                    starting_techs: vec![],
                    resource_multipliers: None,
                },
                ScenarioPlayer {
                    id: 3,
                    name: "Sul".into(),
                    provinces: vec!["SUL".into()],
                    capital: None,
                    starting_units: vec![UnitKind::Infantry],
                    research_speed_pct: 100,
                    starting_techs: vec![],
                    resource_multipliers: None,
                },
            ],
        };

        let mut s =
            GameState::from_data_with_config(&world, &scenario, crate::GameConfig::default())
                .unwrap();
        let mut applied_cmds = 0usize;
        let mut research_started = false;

        for _ in 0..1200 {
            if s.finished {
                break;
            }
            let pids: Vec<PlayerId> = s.players.keys().copied().collect();
            for pid in pids {
                if (s.tick + pid as u64).is_multiple_of(3) {
                    let cmds = crate::bot::decide_bot_commands(&s, pid);
                    for cmd in cmds {
                        if matches!(cmd, Command::StartResearch { .. }) {
                            research_started = true;
                        }
                        if apply(&mut s, pid, cmd).is_ok() {
                            applied_cmds += 1;
                        }
                    }
                }
            }
            tick(&mut s);
        }

        assert!(
            s.finished && s.winner.is_some(),
            "partida só de bots deve terminar por condição de vitória (tick={}, vps={:?})",
            s.tick,
            s.players
                .keys()
                .map(|&p| (p, s.player_victory_points(p)))
                .collect::<Vec<_>>()
        );
        assert!(applied_cmds >= 10, "bots devem emitir ordens via apply()");
        assert!(research_started, "bots devem iniciar pesquisa tecnológica");
    }

    #[test]
    fn e3_vitoria_por_pontos_de_vitoria_e_alerta_de_ataque() {
        let mut s = GameState::demo();
        // J1 começa com P1 (3 VP), J2 começa com P2 chave (5 VP) + P4 (1 VP) = 6 VP (< meta 8).
        s.provinces.get_mut(&1).unwrap().victory_points = 3;
        s.provinces.get_mut(&2).unwrap().victory_points = 5;
        s.provinces.get_mut(&2).unwrap().is_key_province = true;
        s.provinces.get_mut(&3).unwrap().victory_points = 1;
        s.provinces.get_mut(&4).unwrap().victory_points = 1;
        s.victory_points_target = Some(8);

        // Coloca unidade de J1 e J2 na província 2 (de J2) -> combate gera Alerta de Ataque!
        s.provinces.get_mut(&2).unwrap().owner = Some(2);
        s.spawn_army_for_unit(Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 250,
            location: 2,
            movement: None,
            supplied: true,
        });
        s.spawn_army_for_unit(Unit {
            id: 2,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 40,
            location: 2,
            movement: None,
            supplied: true,
        });

        tick(&mut s);
        assert!(
            s.players[&2]
                .intel_reports
                .iter()
                .any(|r| r.category == "Alerta de Ataque"),
            "dono da província sob ataque deve receber Alerta de Ataque"
        );

        run(&mut s, 6);
        assert_eq!(s.provinces[&2].owner, Some(1));
        assert_eq!(s.player_victory_points(1), 8); // P1 (3 VP) + P2 chave (5 VP)
        assert!(s.finished);
        assert_eq!(s.winner, Some(1));
    }

    #[test]
    fn audit_combate_exercito_grande_vence_pequeno_sem_truncar() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        // 100 Infantarias de J1 contra 11 Infantarias de J2 na província 2.
        for i in 1..=100u64 {
            s.units.insert(
                i,
                Unit {
                    id: i,
                    owner: 1,
                    kind: UnitKind::Infantry,
                    hp: 100,
                    location: 2,
                    movement: None,
                    supplied: true,
                },
            );
        }
        for i in 101..=111u64 {
            s.units.insert(
                i,
                Unit {
                    id: i,
                    owner: 2,
                    kind: UnitKind::Infantry,
                    hp: 100,
                    location: 2,
                    movement: None,
                    supplied: true,
                },
            );
        }
        tick(&mut s);
        // Mesmo com penalidade de empilhamento (20% acima de 10 unidades), 100 Infantarias não truncam dano a 1 HP/tick.
        let p2_hp_after = s.units[&101].hp;
        assert!(
            p2_hp_after <= 90,
            "100 Infantarias não devem truncar dano contra 11 defensores (hp restante={p2_hp_after})"
        );
        run(&mut s, 12);
        let p2_alive = s.units.values().filter(|u| u.owner == 2).count();
        let p1_alive = s.units.values().filter(|u| u.owner == 1).count();
        assert_eq!(p2_alive, 0, "exército menor deve ser destruído");
        assert!(p1_alive >= 90, "exército 9x maior deve vencer com folga");
    }

    #[test]
    fn audit_retreat_exige_combate_e_destino_aliado() {
        let mut s = GameState::demo();
        let aid = s.spawn_army_for_unit(Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        // Fora de combate, RetreatArmy é recusado (impede exploit de 2x velocidade).
        assert_eq!(
            apply(&mut s, 1, Command::RetreatArmy { army: aid, to: 2 }),
            Err(CommandError::InvalidTarget)
        );
        // Mesmo em combate, recuar para província neutra/inimiga (2) é recusado.
        s.spawn_army_for_unit(Unit {
            id: 2,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.armies.get_mut(&aid).unwrap().previous_location = Some(2);
        assert_eq!(
            apply(&mut s, 1, Command::RetreatArmy { army: aid, to: 2 }),
            Err(CommandError::DestinationHostile)
        );
    }

    #[test]
    fn inimigos_em_sentidos_opostos_nao_se_atravessam() {
        let mut s = GameState::demo();
        let a1 = s.spawn_army_for_unit(Unit {
            id: 901,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let a2 = s.spawn_army_for_unit(Unit {
            id: 902,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        });
        let mut to_two = VecDeque::new();
        to_two.push_back(2);
        let mut to_one = VecDeque::new();
        to_one.push_back(1);
        s.armies.get_mut(&a1).unwrap().movement = Some(Movement::new(to_two, 1, false));
        s.armies.get_mut(&a2).unwrap().movement = Some(Movement::new(to_one, 1, false));

        tick(&mut s);

        assert_eq!(s.armies[&a1].location, s.armies[&a2].location);
        assert!(s.armies[&a1].movement.is_none());
        assert!(s.armies[&a2].movement.is_some());
        assert!(s.units[&901].hp < 100 || s.units[&902].hp < 100);
    }

    #[test]
    fn terrestres_com_progressos_diferentes_se_encontram_na_estrada() {
        let mut s = GameState::demo();
        let a1 = s.spawn_army_for_unit(Unit {
            id: 903,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        let a2 = s.spawn_army_for_unit(Unit {
            id: 904,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        });
        let mut to_two = VecDeque::from([2]);
        let mut to_one = VecDeque::from([1]);
        let mut m1 = Movement::new(std::mem::take(&mut to_two), 4, false);
        let mut m2 = Movement::new(std::mem::take(&mut to_one), 4, false);
        m1.ticks_left = 2;
        m2.ticks_left = 3;
        s.armies.get_mut(&a1).unwrap().movement = Some(m1);
        s.armies.get_mut(&a1).unwrap().paused = true;
        s.armies.get_mut(&a2).unwrap().movement = Some(m2);

        tick(&mut s);

        assert_eq!(s.armies[&a1].location, s.armies[&a2].location);
        assert!(s.armies[&a1].movement.is_none());
        assert!(s.armies[&a2].movement.is_some());
    }

    #[test]
    fn terrestre_mais_rapido_nao_ultrapassa_inimigo_na_mesma_estrada() {
        let mut s = GameState::demo();
        let rear = s.spawn_army_for_unit(Unit {
            id: 907,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        let front = s.spawn_army_for_unit(Unit {
            id: 908,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let mut rear_move = Movement::new(VecDeque::from([2]), 4, false);
        let mut front_move = Movement::new(VecDeque::from([2]), 8, false);
        rear_move.ticks_left = 3; // 25%, avança para 50% neste tick.
        front_move.ticks_left = 5; // 37,5%, fica pausado aguardando emboscada.
        s.armies.get_mut(&rear).unwrap().movement = Some(rear_move);
        s.armies.get_mut(&front).unwrap().movement = Some(front_move);
        s.armies.get_mut(&front).unwrap().paused = true;

        tick(&mut s);

        assert_eq!(s.armies[&rear].location, s.armies[&front].location);
        assert!(s.armies[&rear].movement.is_none());
        assert!(s.armies[&front].movement.is_none());
    }

    #[test]
    fn redirecionar_preserva_progresso_do_trecho_atual() {
        let mut s = GameState::demo();
        let army = s.spawn_army_for_unit(Unit {
            id: 905,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        apply(&mut s, 1, Command::MoveArmy { army, to: 4 }).unwrap();
        tick(&mut s);
        let before = s.armies[&army].movement.as_ref().unwrap().clone();

        apply(&mut s, 1, Command::MoveArmy { army, to: 3 }).unwrap();
        let after = s.armies[&army].movement.as_ref().unwrap();

        assert_eq!(after.ticks_left, before.ticks_left);
        assert_eq!(after.ticks_total, before.ticks_total);
        assert_eq!(after.path.iter().copied().collect::<Vec<_>>(), vec![2, 3]);
    }

    #[test]
    fn atacar_no_meio_da_estrada_preserva_posicao_e_progresso() {
        let mut s = GameState::demo();
        let army = s.spawn_army_for_unit(Unit {
            id: 906,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        apply(&mut s, 1, Command::MoveArmy { army, to: 2 }).unwrap();
        tick(&mut s);
        apply(&mut s, 1, Command::CancelArmyMove { army }).unwrap();
        let before = s.armies[&army].movement.as_ref().unwrap().clone();

        apply(&mut s, 1, Command::AttackProvince { army, target: 2 }).unwrap();
        let after = s.armies[&army].movement.as_ref().unwrap();

        assert_eq!(s.armies[&army].location, 1);
        assert_eq!(after.ticks_left, before.ticks_left);
        assert_eq!(after.ticks_total, before.ticks_total);
        assert_eq!(after.path.iter().copied().collect::<Vec<_>>(), vec![2]);
        assert!(after.stop.is_none());
        assert!(!s.armies[&army].paused);
        assert_eq!(s.armies[&army].attack_target, Some(2));
    }

    #[test]
    fn redirecionar_para_origem_inverte_no_ponto_atual() {
        let mut s = GameState::demo();
        let army = s.spawn_army_for_unit(Unit {
            id: 907,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        apply(&mut s, 1, Command::MoveArmy { army, to: 2 }).unwrap();
        tick(&mut s);
        let outbound = s.armies[&army].movement.as_ref().unwrap().clone();
        let elapsed = outbound.ticks_total - outbound.ticks_left;

        apply(&mut s, 1, Command::MoveArmy { army, to: 1 }).unwrap();
        let reversed = s.armies[&army].movement.as_ref().unwrap();
        assert_eq!(s.armies[&army].location, 2);
        assert_eq!(reversed.path.iter().copied().collect::<Vec<_>>(), vec![1]);
        assert_eq!(reversed.ticks_left, elapsed.max(1));
        assert_eq!(reversed.ticks_total, outbound.ticks_total);
    }

    #[test]
    fn recuar_para_ponto_ja_percorrido_inverte_e_agenda_parada() {
        let mut s = GameState::demo();
        let army = s.spawn_army_for_unit(Unit {
            id: 908,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        apply(&mut s, 1, Command::MoveArmy { army, to: 2 }).unwrap();
        tick(&mut s);
        let outbound = s.armies[&army].movement.as_ref().unwrap().clone();
        let current = ((u64::from(outbound.ticks_total - outbound.ticks_left) * 1000)
            / u64::from(outbound.ticks_total)) as u16;
        let behind = current / 2;

        apply(
            &mut s,
            1,
            Command::ReverseArmyToPoint {
                army,
                progress_per_mille: behind,
            },
        )
        .unwrap();
        let reversed = s.armies[&army].movement.as_ref().unwrap();
        assert_eq!(s.armies[&army].location, 2);
        assert_eq!(reversed.path.iter().copied().collect::<Vec<_>>(), vec![1]);
        assert_eq!(
            reversed.stop.as_ref().unwrap().progress_per_mille,
            1000 - behind
        );
    }

    #[test]
    fn infantaria_conquista_cada_provincia_atravessada_e_remove_construcoes() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        s.provinces.get_mut(&2).unwrap().buildings.insert(
            BuildingKind::Barracks,
            BuildingInstance {
                kind: BuildingKind::Barracks,
                hp: 100,
                max_hp: 100,
            },
        );
        let army = s.spawn_army_for_unit(Unit {
            id: 906,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        apply(&mut s, 1, Command::MoveArmy { army, to: 3 }).unwrap();
        let first_leg = s.armies[&army].movement.as_ref().unwrap().ticks_left;

        run(&mut s, first_leg);
        assert_eq!(s.provinces[&2].owner, Some(1));
        assert!(s.provinces[&2].buildings.is_empty());
        assert!(s.armies[&army].movement.is_some());

        let second_leg = s.armies[&army].movement.as_ref().unwrap().ticks_left;
        run(&mut s, second_leg);
        assert_eq!(s.provinces[&3].owner, Some(1));
    }

    #[test]
    fn combate_bloqueia_marcha_e_retirada_so_volta_a_origem() {
        let mut s = GameState::demo();
        let attacker = s.spawn_army_for_unit(Unit {
            id: 911,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });
        s.armies.get_mut(&attacker).unwrap().previous_location = Some(1);
        s.spawn_army_for_unit(Unit {
            id: 912,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        });

        assert_eq!(
            apply(
                &mut s,
                1,
                Command::MoveArmy {
                    army: attacker,
                    to: 1
                }
            ),
            Err(CommandError::InvalidTarget)
        );
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::RetreatArmy {
                    army: attacker,
                    to: 1
                }
            ),
            Ok(())
        );
        assert!(s.armies[&attacker]
            .movement
            .as_ref()
            .is_some_and(|movement| movement.retreating));
    }

    #[test]
    fn audit_producao_cancelada_ao_perder_provincia() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        )
        .unwrap();
        assert_eq!(s.production.len(), 1);
        // J2 conquista província 1 antes da produção terminar.
        s.spawn_army_for_unit(Unit {
            id: 99,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let build = s.config.unit(UnitKind::Infantry).build_ticks;
        run(&mut s, build + 1);
        assert_eq!(s.provinces[&1].owner, Some(2));
        assert!(
            !s.units.values().any(|u| u.owner == 1),
            "unidade de J1 não pode nascer em província conquistada por J2"
        );
    }

    #[test]
    fn audit_aviacao_nao_conquista_e_respeita_missao() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::Airbase,
            BuildingInstance {
                kind: BuildingKind::Airbase,
                hp: 140,
                max_hp: 140,
            },
        );
        let air_army = s.spawn_army_for_unit(Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 120,
            location: 1,
            movement: None,
            supplied: true,
        });
        // MoveArmy para província sem Base Aérea aliada deve ser recusado.
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::MoveArmy {
                    army: air_army,
                    to: 2
                }
            ),
            Err(CommandError::BuildingRequired)
        );
        // Mesmo parada em província neutra (2), aeronave nunca conquista território.
        s.units.get_mut(&1).unwrap().location = 2;
        s.armies.get_mut(&air_army).unwrap().location = 2;
        tick(&mut s);
        assert_eq!(
            s.provinces[&2].owner, None,
            "aeronave nunca deve capturar província"
        );
        // Durante missão aérea ativa, parar cancela a ação e agenda retorno; fortificar continua bloqueado.
        s.units.get_mut(&1).unwrap().location = 1;
        s.armies.get_mut(&air_army).unwrap().location = 1;
        apply(
            &mut s,
            1,
            Command::LaunchAirMission {
                army: air_army,
                target: 2,
                mission: AirMissionKind::Recon,
            },
        )
        .unwrap();
        apply(&mut s, 1, Command::CancelArmyMove { army: air_army }).unwrap();
        let canceled = s.armies[&air_army].air_mission.as_ref().unwrap();
        assert_eq!(canceled.kind, AirMissionKind::Recon);
        assert!(canceled.returning);
        assert_eq!(canceled.patrol_fuel_ticks, 0);
        assert_eq!(
            apply(&mut s, 1, Command::FortifyArmy { army: air_army }),
            Err(CommandError::InvalidTarget)
        );
    }

    #[test]
    fn somente_infantaria_conquista_territorio() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        let tank = s.spawn_army_for_unit(Unit {
            id: 801,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });

        tick(&mut s);
        assert_eq!(s.provinces[&2].owner, None);

        s.spawn_army_for_unit(Unit {
            id: 802,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        });
        tick(&mut s);
        assert_eq!(s.provinces[&2].owner, Some(1));
        assert_eq!(s.armies[&tank].location, 2);
    }

    #[test]
    fn audit_fow_oculta_origem_missil_e_bombard_target() {
        let mut s = GameState::demo();
        // Míssil de J2 lançado da província 4 (fora da visão de J1) rumo à província 2 (visível a J1).
        s.missiles.push(MissileFlight {
            id: 1,
            owner: 2,
            from: 4,
            target: 2,
            ticks_left: 3,
            ticks_total: 3,
            hp: 50,
        });
        let view = s.visible_for(1);
        assert_eq!(view.missiles.len(), 1);
        assert_eq!(
            view.missiles[0].from, 2,
            "origem do míssil inimigo na névoa não deve vazar"
        );
    }

    #[test]
    fn navio_nao_cruza_terra_entre_portos_vizinhos() {
        let mut s = GameState::default();
        let nb = |id, km, sea| Neighbor { id, km, sea };
        let port = || {
            BTreeMap::from([(
                BuildingKind::Port,
                BuildingInstance {
                    kind: BuildingKind::Port,
                    hp: 200,
                    max_hp: 200,
                },
            )])
        };
        let mk = |id, is_sea, neighbors, buildings| Province {
            id,
            name: format!("P{id}"),
            owner: if is_sea { None } else { Some(1) },
            terrain: if is_sea {
                Terrain::Sea
            } else {
                Terrain::Plains
            },
            is_sea,
            neighbors,
            income: Resources::default(),
            buildings,
            morale: 100,
            occupation_ticks: 0,
            victory_points: if is_sea { 0 } else { 1 },
            is_key_province: false,
        };
        // Portos 1 e 2 vizinhos por terra (50 km) e ligados pelo mar 10 (2 x 400 km):
        // pela terra seria bem mais curto, mas navio só navega em ligações com mar.
        s.provinces.insert(
            1,
            mk(1, false, vec![nb(2, 50, false), nb(10, 400, true)], port()),
        );
        s.provinces.insert(
            2,
            mk(2, false, vec![nb(1, 50, false), nb(10, 400, true)], port()),
        );
        s.provinces.insert(
            10,
            mk(
                10,
                true,
                vec![nb(1, 400, true), nb(2, 400, true)],
                BTreeMap::new(),
            ),
        );
        let kinds = [UnitKind::Navy];
        assert_eq!(
            crate::commands::army_edge_ticks_for_player(&s, 1, 1, 2, &kinds),
            None,
            "ligação terra-terra não pode ser navegável"
        );
        let path = crate::commands::find_army_path_for_player(&s, 1, 1, 2, &kinds)
            .expect("há rota pelo mar");
        assert_eq!(Vec::from(path), vec![10, 2]);
        let path = crate::commands::find_army_path(&s.provinces, 1, 2, &kinds, &s.config)
            .expect("há rota pelo mar");
        assert_eq!(Vec::from(path), vec![10, 2]);
    }

    #[test]
    fn con_navegacao_embarque_anfibio_e_preferencia_terrestre() {
        let mut s = GameState::default();
        s.config.victory_control_percent = 100;
        s.victory_points_target = Some(999);
        s.config.embark_ticks = 4;
        let nb = |id, km, sea| Neighbor { id, km, sea };
        let mk = |id, is_sea, owner, neighbors| Province {
            id,
            name: format!("P{id}"),
            owner,
            terrain: if is_sea {
                Terrain::Sea
            } else {
                Terrain::Plains
            },
            is_sea,
            neighbors,
            income: Resources::default(),
            buildings: BTreeMap::new(),
            morale: 100,
            occupation_ticks: 0,
            victory_points: if is_sea { 0 } else { 1 },
            is_key_province: false,
        };
        // Rota 1 -> 2 (terra, 300km) -> 3 (terra, 300km) vs. 1 -> 10 (mar, 100km) -> 3 (mar, 100km).
        // Pela distância pura o mar parece menor, mas com embark_ticks=4 em 1->10 e 10->3,
        // o Dijkstra deve preferir a rota terrestre 1 -> 2 -> 3!
        s.provinces.insert(
            1,
            mk(
                1,
                false,
                Some(1),
                vec![nb(2, 300, false), nb(10, 100, true)],
            ),
        );
        s.provinces.insert(
            2,
            mk(
                2,
                false,
                Some(1),
                vec![nb(1, 300, false), nb(3, 300, false)],
            ),
        );
        s.provinces.insert(
            3,
            mk(3, false, None, vec![nb(2, 300, false), nb(10, 100, true)]),
        );
        s.provinces.insert(
            10,
            mk(10, true, None, vec![nb(1, 100, true), nb(3, 100, true)]),
        );
        s.players.insert(
            1,
            Player {
                id: 1,
                name: "J1".into(),
                resources: Resources {
                    money: 1000,
                    metal: 200,
                    oil: 200_000,
                },
                fuel_ground: 144_000,
                fuel_aviation: 20_000,
                refining: RefiningSettings::default(),
                core_provinces: BTreeSet::from([1]),
                researched_techs: BTreeSet::new(),
                active_research: None,
                research_speed_pct: 100,
                recon_reveals: BTreeMap::new(),
                intel_reports: Vec::new(),
            },
        );
        s.next_unit_id = 1;
        s.next_army_id = 1;

        let land_army = s.spawn_army_for_unit(Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let navy_army = s.spawn_army_for_unit(Unit {
            id: 2,
            owner: 1,
            kind: UnitKind::Navy,
            hp: 180,
            location: 10,
            movement: None,
            supplied: true,
        });

        // 1) Bloqueio naval em terra sem Porto.
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::MoveArmy {
                    army: navy_army,
                    to: 2
                }
            ),
            Err(CommandError::NoPath)
        );

        // 2) Dijkstra prefere rota terrestre (1 -> 2 -> 3) em vez de embarque caro (1 -> 10 -> 3).
        let path =
            crate::commands::find_army_path_for_player(&s, 1, 1, 3, &[UnitKind::Infantry]).unwrap();
        assert_eq!(path.into_iter().collect::<Vec<_>>(), vec![2, 3]);

        // 3) Ciclo completo da FSM anfíbia: OnLand -> Embarking -> TransportShip -> Disembarking -> OnLand.
        apply(
            &mut s,
            1,
            Command::MoveArmyRoute {
                army: land_army,
                waypoints: vec![10, 3],
            },
        )
        .unwrap();
        assert_eq!(s.armies[&land_army].amphibious, AmphibiousState::OnLand);
        tick(&mut s);
        assert!(
            matches!(
                s.armies[&land_army].amphibious,
                AmphibiousState::Embarking {
                    progress_ticks: 1,
                    total_ticks: 4
                }
            ),
            "deve entrar em Embarking ao cruzar AmphibiousLink"
        );
        assert_eq!(s.armies[&land_army].location, 1, "imóvel durante Embarking");

        run(&mut s, 3);
        assert_eq!(
            s.armies[&land_army].amphibious,
            AmphibiousState::TransportShip,
            "após total_ticks de embarque deve virar TransportShip"
        );

        // Avança pelo mar até chegar à costa 3 e concluir Disembarking -> OnLand.
        let mut saw_disembark = false;
        for _ in 0..80 {
            tick(&mut s);
            if matches!(
                s.armies[&land_army].amphibious,
                AmphibiousState::Disembarking { .. }
            ) {
                saw_disembark = true;
            }
            if s.armies[&land_army].location == 3
                && s.armies[&land_army].amphibious == AmphibiousState::OnLand
            {
                break;
            }
        }
        assert!(saw_disembark, "deve passar por Disembarking ao tocar terra");
        assert_eq!(s.armies[&land_army].location, 3);
        assert_eq!(s.armies[&land_army].amphibious, AmphibiousState::OnLand);
    }

    #[test]
    fn con_aviacao_raio_fallback_base_destruida_e_aa_passivo() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        s.config.air_mission_max_km = 900; // 1->2 (400km) OK, 1->4 (1200km) > combat_radius
        s.config
            .units
            .get_mut(&UnitKind::Aircraft)
            .unwrap()
            .flight_range_km = 900;
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::Airbase,
            BuildingInstance {
                kind: BuildingKind::Airbase,
                hp: 140,
                max_hp: 140,
            },
        );
        let air_army = s.spawn_army_for_unit(Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 120,
            location: 1,
            movement: None,
            supplied: true,
        });
        // Bateria Antiaérea inimiga em província 3 (adjacente à província 2 -> dentro do aa_radius!).
        let aa_army = s.spawn_army_for_unit(Unit {
            id: 2,
            owner: 2,
            kind: UnitKind::AntiAir,
            hp: 100,
            location: 3,
            movement: None,
            supplied: true,
        });

        // 1) Valida combat_radius: alvo 4 (1200km > 900km) -> OutOfRange.
        assert_eq!(
            apply(
                &mut s,
                1,
                Command::LaunchAirMission {
                    army: air_army,
                    target: 4,
                    mission: AirMissionKind::Strike,
                }
            ),
            Err(CommandError::OutOfRange)
        );

        // 2) Lança missão sobre 2 (400km). Enquanto no ar em 2, a AA em 3 (aa_radius=1) dispara automaticamente!
        apply(
            &mut s,
            1,
            Command::LaunchAirMission {
                army: air_army,
                target: 2,
                mission: AirMissionKind::Recon,
            },
        )
        .unwrap();
        // Destrói a Base Aérea em 1 (HP cai abaixo de 40% -> inoperante) enquanto o avião está no ar!
        s.provinces
            .get_mut(&1)
            .unwrap()
            .buildings
            .get_mut(&BuildingKind::Airbase)
            .unwrap()
            .hp = 40; // 40/140 = 28% < 40% => inoperante!
        assert!(!s.provinces[&1].has_operational_building(BuildingKind::Airbase));

        tick(&mut s);
        // AA em 3 deve ter disparado (entrou em cooldown) e danificado o avião em 2!
        assert!(
            s.armies[&aa_army].aa_cooldown > 0,
            "bateria AA adjacente deve disparar automaticamente e entrar em cooldown"
        );
        // E como não existe outra Base Aérea operacional no ferry_radius, ao tentar retornar o esquadrão é destruído!
        assert!(
            !s.armies.contains_key(&air_army),
            "sem base alternativa operacional no ferry_radius, esquadrão deve cair/ser destruído"
        );
    }

    #[test]
    fn con_combate_armor_class_stacking_radar_e_cura_em_base() {
        // 1) Penalidade de empilhamento acima de MAX_LAND_STACK (10):
        let cfg = crate::GameConfig::default();
        assert_eq!(cfg.stacking_efficiency_percent(10, false), 100);
        assert_eq!(cfg.stacking_efficiency_percent(12, false), 80);
        assert_eq!(cfg.stacking_efficiency_percent(30, false), 20);
        assert_eq!(cfg.stacking_efficiency_percent(6, true), 90);

        // 2) Matriz ArmorClass: Antiaérea tem bônus massivo contra Air/Missile, baixo contra Hard.
        let aa_st = cfg.unit(UnitKind::AntiAir);
        assert!(
            aa_st.bonus_against_armor(UnitKind::AntiAir, ArmorClass::Air)
                > aa_st.bonus_against_armor(UnitKind::AntiAir, ArmorClass::Hard) * 3
        );

        // 3) RadarContact: RadarStation detecta inimigo além do alcance visual como contato não identificado!
        let mut s = GameState::demo();
        // Quatro trechos de 100 km permanecem fora da visão direta, mas dentro
        // dos 450 km da estação de radar.
        for province in s.provinces.values_mut() {
            for neighbor in &mut province.neighbors {
                neighbor.km = 100;
            }
        }
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::RadarStation,
            BuildingInstance {
                kind: BuildingKind::RadarStation,
                hp: 100,
                max_hp: 100,
            },
        );
        // Adiciona província 5 ligada à 4 (distância 4 saltos de 1: fora da visão direta de profundidade 3, mas dentro do radar 4!).
        s.provinces.get_mut(&4).unwrap().neighbors.push(Neighbor {
            id: 5,
            km: 100,
            sea: false,
        });
        s.provinces.insert(
            5,
            Province {
                id: 5,
                name: "Extremo".into(),
                owner: Some(2),
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors: vec![Neighbor {
                    id: 4,
                    km: 100,
                    sea: false,
                }],
                income: Resources::default(),
                buildings: BTreeMap::new(),
                morale: 100,
                occupation_ticks: 0,
                victory_points: 1,
                is_key_province: false,
            },
        );
        s.spawn_army_for_unit(Unit {
            id: 9,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 5,
            movement: None,
            supplied: true,
        });
        let view = s.visible_for(1);
        assert!(
            !view.units.contains_key(&9),
            "estilo Conflict of Nations: RadarStation não revela composição exata fora da visão visual"
        );
        assert!(
            view.radar_contacts
                .iter()
                .any(|c| c.province == 5 && c.signature == DetectionSignature::GroundRadar),
            "RadarStation deve detectar unidade em P5 como contato não identificado GroundRadar"
        );

        // 4) Recuperação de HP em base operacional (núcleo suprido) no intervalo de economia.
        s.spawn_army_for_unit(Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 60,
            location: 1,
            movement: None,
            supplied: true,
        });
        run(&mut s, INCOME_INTERVAL as u32);
        assert!(
            s.units[&1].hp > 60,
            "unidade estacionada em base aliada suprida deve recuperar HP (hp={})",
            s.units[&1].hp
        );
    }

    #[test]
    fn refino_proporcao_real_bloqueio_qav_sem_aviacao_e_otimizacao_pesquisa() {
        let mut s = GameState::demo();
        s.config.income_interval = 10;
        // Sem extração nas províncias: todo o refino vem exclusivamente do estoque de petróleo bruto.
        for p in s.provinces.values_mut() {
            p.income = Resources::default();
        }
        let lpb = i64::from(s.config.refining.liters_per_barrel);
        let batch_liters = lpb * i64::from(s.config.refining.barrels_per_cycle); // 50 bbl = 7_950 L
        {
            let pl = s.players.get_mut(&1).unwrap();
            pl.resources = Resources {
                money: 0,
                metal: 0,
                oil: lpb * 10 + batch_liters * 2, // 10 bbl reserva + 100 bbl no estoque
            };
            pl.fuel_ground = 0;
            pl.fuel_aviation = 0;
        }

        // 1) Sem aviação/Base Aérea, tentar habilitar QAV é ignorado (fica desabilitado).
        apply(
            &mut s,
            1,
            Command::SetRefining {
                auto_ground: true,
                auto_aviation: true,
                auto_byproducts: false,
                ground_rate_pct: Some(100),
                aviation_rate_pct: Some(100),
                byproducts_rate_pct: Some(0),
            },
        )
        .unwrap();
        assert!(!s.players[&1].refining.auto_aviation);

        // Roda 1 ciclo: consome 50 bbl (7_950 L) do estoque -> 72% Gasolina/Diesel, 0 QAV.
        let oil_before = s.players[&1].resources.oil;
        run(&mut s, 10);
        assert_eq!(oil_before - s.players[&1].resources.oil, batch_liters);
        assert_eq!(s.players[&1].fuel_ground, (batch_liters * 72) / 100);
        assert_eq!(s.players[&1].fuel_aviation, 0);

        // 2) Com Base Aérea + Factory + pesquisa de Destilação Aprimorada (+8% ground, +3% QAV),
        // o jogador habilita QAV e Outros derivados.
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::Airbase,
            BuildingInstance {
                kind: BuildingKind::Airbase,
                hp: 100,
                max_hp: 100,
            },
        );
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::Factory,
            BuildingInstance {
                kind: BuildingKind::Factory,
                hp: 100,
                max_hp: 100,
            },
        );
        s.config.techs.insert(
            "refining_distillation".into(),
            crate::config::TechDef {
                id: "refining_distillation".into(),
                name: "Destilação Aprimorada".into(),
                description: String::new(),
                cost: Resources::default(),
                research_ticks: 1,
                prerequisites: vec![],
                effects: vec![crate::config::TechEffect::RefiningEfficiency {
                    ground_bonus_pct: 8,
                    aviation_bonus_pct: 3,
                    byproduct_bonus_pct: 0,
                }],
            },
        );
        s.players
            .get_mut(&1)
            .unwrap()
            .researched_techs
            .insert("refining_distillation".into());

        apply(
            &mut s,
            1,
            Command::SetRefining {
                auto_ground: true,
                auto_aviation: true,
                auto_byproducts: true,
                ground_rate_pct: Some(100),
                aviation_rate_pct: Some(100),
                byproducts_rate_pct: Some(100),
            },
        )
        .unwrap();
        assert!(s.players[&1].refining.auto_aviation);
        assert!(s.players[&1].refining.auto_byproducts);

        let fg_before = s.players[&1].fuel_ground;
        let money_before = s.players[&1].resources.money;
        let oil_mid = s.players[&1].resources.oil;
        run(&mut s, 10);
        // 50 bbl (7_950 L) do estoque -> 80% Gasolina/Diesel, 13% QAV, 18% Outros -> +$
        assert_eq!(oil_mid - s.players[&1].resources.oil, batch_liters);
        assert_eq!(
            s.players[&1].fuel_ground - fg_before,
            (batch_liters * 80) / 100
        );
        assert_eq!(s.players[&1].fuel_aviation, (batch_liters * 13) / 100);
        assert!(s.players[&1].resources.money > money_before);
    }
}
