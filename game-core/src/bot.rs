//! Inteligência Artificial completa para nações controladas por bot (E2).
//! Pura e determinística: lê `&GameState` e devolve `Vec<Command>` usando exatamente
//! a mesma interface de comandos de jogadores humanos (`apply`).

use crate::commands::Command;
use crate::model::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod aviation;
mod policy;
mod recruitment;
mod refining;
mod supply;
pub use policy::{active_bot, BotPolicy};

const TECH_PRIORITY: &[&str] = &[
    "field_logistics",
    "refining_distillation",
    "composite_armor",
    "mechanized_doctrine",
    "refining_cracking",
    "radar_network",
    "precision_ballistics",
    "air_defense_grid",
    "refining_hydrocracking",
    "tactical_missiles",
];

/// Decide as próximas ordens táticas, econômicas, tecnológicas e diplomáticas para um bot.
pub fn decide_bot_commands(state: &GameState, player: PlayerId) -> Vec<Command> {
    if state.finished {
        return Vec::new();
    }
    let Some(me) = state.players.get(&player) else {
        return Vec::new();
    };

    let boss_policy = state.config.boss_policies.get(&player).copied();
    let policy = boss_policy.unwrap_or_default();
    let view = boss_policy.map(|_| state.visible_for(player));
    let visible_units = view.as_ref().map(|view| &view.units);
    let mut cmds = Vec::new();
    let mut res = me.resources;

    // 0) Habilita automaticamente QAV e derivados quando a nação bot passa a ter uso real.
    let want_air = state.player_has_aviation_use(player);
    let want_by = state.player_has_byproduct_use(player);
    if let Some(policy) = boss_policy {
        if let Some(command) = refining::adjust(state, me, policy) {
            cmds.push(command);
        }
    } else if !me.refining.auto_ground
        || me.refining.auto_aviation != want_air
        || me.refining.auto_byproducts != want_by
    {
        cmds.push(Command::SetRefining {
            auto_ground: true,
            auto_aviation: want_air,
            auto_byproducts: want_by,
            ground_rate_pct: Some(100),
            aviation_rate_pct: Some(if want_air { 100 } else { 0 }),
            byproducts_rate_pct: Some(if want_by { 100 } else { 0 }),
        });
    }

    // 1) Coleta províncias terrestres próprias e forças por província (uma única passada).
    let mut my_provs: Vec<ProvinceId> = Vec::new();
    let mut hostile_hp_by_prov: BTreeMap<ProvinceId, i32> = BTreeMap::new();
    let mut friendly_hp_by_prov: BTreeMap<ProvinceId, i32> = BTreeMap::new();
    let mut contested_provs: BTreeSet<ProvinceId> = BTreeSet::new();

    for p in state.provinces.values() {
        if !p.is_sea && p.owner == Some(player) {
            my_provs.push(p.id);
        }
    }
    for u in state.units.values() {
        if state.are_allied(u.owner, player) {
            *friendly_hp_by_prov.entry(u.location).or_default() += u.hp;
        } else if visible_units
            .as_ref()
            .is_none_or(|units| units.contains_key(&u.id))
        {
            *hostile_hp_by_prov.entry(u.location).or_default() += u.hp;
        }
    }
    for (&pid, &h_hp) in &hostile_hp_by_prov {
        if h_hp > 0 && friendly_hp_by_prov.get(&pid).copied().unwrap_or(0) > 0 {
            contested_provs.insert(pid);
        }
    }

    let mut supply_targets = supply::Targets::new(state, player, view.as_ref(), &contested_provs);

    // 2) Diplomacia: aceitar/propor/romper alianças (sem nunca travar vitória final).
    decide_diplomacy(state, player, &my_provs, &mut cmds);

    // 3) Pesquisa tecnológica (J6).
    if me.active_research.is_none() {
        for &tid in TECH_PRIORITY {
            if me.researched_techs.contains(tid) {
                continue;
            }
            if let Some(td) = state.config.tech(tid) {
                let prereqs_ok = td
                    .prerequisites
                    .iter()
                    .all(|p| me.researched_techs.contains(p));
                if prereqs_ok && res.can_afford(&td.cost) {
                    res.sub(&td.cost);
                    cmds.push(Command::StartResearch {
                        tech_id: tid.to_string(),
                    });
                    break;
                }
            }
        }
    }

    // Identifica fronteira (províncias próprias vizinhas a províncias terrestres não-aliadas).
    let mut frontier: BTreeSet<ProvinceId> = BTreeSet::new();
    for &pid in &my_provs {
        if let Some(p) = state.provinces.get(&pid) {
            for nb in &p.neighbors {
                if state.edge_type(pid, nb.id) != Some(EdgeType::Road) {
                    continue;
                }
                if let Some(np) = state.provinces.get(&nb.id) {
                    if !np.is_sea
                        && !state.road_junctions.contains(&np.id)
                        && !np.owner.is_some_and(|o| state.are_allied(player, o))
                    {
                        frontier.insert(pid);
                        break;
                    }
                }
            }
        }
    }

    // 4) Construções estratégicas (J5): garante Quartel/Fábrica ou fortifica fronteira se sobrar recurso.
    let active_constructions = state
        .constructions
        .iter()
        .filter(|c| c.owner == player)
        .count();
    if active_constructions < 2 && !my_provs.is_empty() {
        let mut built = false;
        for &pid in &my_provs {
            let Some(p) = state.provinces.get(&pid) else {
                continue;
            };
            if !p.has_operational_building(BuildingKind::Barracks)
                && !state
                    .constructions
                    .iter()
                    .any(|c| c.province == pid && c.kind == BuildingKind::Barracks)
            {
                let cost = state.config.building(BuildingKind::Barracks).cost;
                if res.can_afford(&cost) {
                    res.sub(&cost);
                    cmds.push(Command::Construct {
                        province: pid,
                        kind: BuildingKind::Barracks,
                    });
                    built = true;
                    break;
                }
            }
        }
        if !built && res.money >= 900 {
            if let Some(&fpid) = frontier.iter().next() {
                if let Some(p) = state.provinces.get(&fpid) {
                    let kind = if !p.has_operational_building(BuildingKind::Fortification) {
                        Some(BuildingKind::Fortification)
                    } else if !p.has_operational_building(BuildingKind::SupplyDepot) {
                        Some(BuildingKind::SupplyDepot)
                    } else {
                        None
                    };
                    if let Some(bk) = kind {
                        if !state
                            .constructions
                            .iter()
                            .any(|c| c.province == fpid && c.kind == bk)
                        {
                            let cost = state.config.building(bk).cost;
                            if res.can_afford(&cost) {
                                res.sub(&cost);
                                cmds.push(Command::Construct {
                                    province: fpid,
                                    kind: bk,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    // 5) Produção militar: prioriza fronteiras/capitais e unidades fortes disponíveis.
    let my_prod_count = state
        .production
        .iter()
        .filter(|o| o.owner == player)
        .count();
    let max_queue = (my_provs.len() / 4).clamp(1, 3);
    if let Some(visible) = visible_units {
        recruitment::recruit(
            state,
            me,
            visible,
            &frontier,
            &mut res,
            max_queue.saturating_sub(my_prod_count),
            &mut cmds,
        );
    } else if my_prod_count < max_queue && !my_provs.is_empty() {
        let prod_candidates = [
            UnitKind::Tank,
            UnitKind::Mechanized,
            UnitKind::Artillery,
            UnitKind::Infantry,
        ];
        let definitions: Vec<_> = prod_candidates
            .iter()
            .flat_map(|&kind| {
                state
                    .config
                    .unit_definitions
                    .values()
                    .filter(move |unit| unit.kind == kind)
            })
            .collect();
        // Prefere província na fronteira (ou capital) que já tenha Fábrica ou Quartel operacional.
        let ordered_provs: Vec<ProvinceId> = frontier
            .iter()
            .copied()
            .chain(my_provs.iter().copied().filter(|id| !frontier.contains(id)))
            .filter(|pid| {
                state.provinces.get(pid).is_some_and(|p| {
                    p.has_operational_building(BuildingKind::Factory)
                        || p.has_operational_building(BuildingKind::Barracks)
                })
            })
            .take(8)
            .collect();
        for pid in ordered_provs {
            let Some(p) = state.provinces.get(&pid) else {
                continue;
            };
            for definition in &definitions {
                let st = &definition.stats;
                if let Some(ref tid) = st.required_tech {
                    if !me.researched_techs.contains(tid) {
                        continue;
                    }
                }
                if let Some(req_b) = st.required_building {
                    if !p.has_operational_building(req_b) {
                        continue;
                    }
                }
                if res.can_afford(&st.cost) {
                    res.sub(&st.cost);
                    cmds.push(Command::ProduceUnit {
                        province: pid,
                        definition_id: definition.id.clone(),
                    });
                    break;
                }
            }
            if cmds
                .iter()
                .filter(|c| matches!(c, Command::ProduceUnit { .. }))
                .count()
                >= max_queue.saturating_sub(my_prod_count)
            {
                break;
            }
        }
    }

    // 6) Exércitos: junta grupos parados na mesma província, defende, expande e ataca em vantagem.
    let mut stationary_by_prov: BTreeMap<(ProvinceId, UnitDomain), Vec<ArmyId>> = BTreeMap::new();
    let mut my_stationary_armies: Vec<ArmyId> = Vec::new();
    for a in state.armies.values() {
        if a.owner == player
            && a.movement.is_none()
            && a.air_mission.is_none()
            && matches!(
                a.amphibious,
                AmphibiousState::OnLand | AmphibiousState::TransportShip
            )
        {
            if let Some(domain) = a
                .units
                .iter()
                .find_map(|uid| state.units.get(uid).map(|u| u.kind.domain()))
                .filter(|_| a.amphibious == AmphibiousState::OnLand)
            {
                stationary_by_prov
                    .entry((a.location, domain))
                    .or_default()
                    .push(a.id);
            }
            my_stationary_armies.push(a.id);
        }
    }

    // Agrupa exércitos soltos na mesma província antes de marchar.
    let mut merged_armies: BTreeSet<ArmyId> = BTreeSet::new();
    for ((_pid, _domain), aids) in &stationary_by_prov {
        if aids.len() >= 2 {
            let mut all_units = Vec::new();
            for aid in aids {
                if let Some(a) = state.armies.get(aid) {
                    for &uid in &a.units {
                        if state.units.contains_key(&uid) {
                            all_units.push(uid);
                        }
                    }
                }
            }
            if all_units.len() >= 2 {
                cmds.push(Command::FormArmy { units: all_units });
                merged_armies.extend(aids.iter().copied());
            }
        }
    }

    // Pré-computa próximo passo rumo ao alvo não-aliado mais próximo (1 BFS leve por bot!).
    let step_toward_front = if my_stationary_armies.is_empty() {
        BTreeMap::new()
    } else {
        next_step_to_frontline(state, player, &frontier)
    };

    let mut orders_issued = 0usize;
    let mut aviation_fuel = me.fuel_aviation;
    let mut bombs = me.ordnance.bombs;
    for aid in my_stationary_armies {
        if orders_issued >= 6 {
            break;
        }
        let Some(army) = state.armies.get(&aid) else {
            continue;
        };
        if merged_armies.contains(&aid) {
            continue;
        }
        if army.units.iter().any(|id| {
            state
                .units
                .get(id)
                .is_some_and(|unit| unit.kind == UnitKind::Aircraft)
        }) {
            let combat_order = visible_units.and_then(|visible| {
                aviation::combat_order(state, army, visible, aviation_fuel, bombs)
            });
            let is_recon_helicopter = view.is_some()
                && army.units.iter().all(|id| {
                    state
                        .units
                        .get(id)
                        .is_some_and(|u| state.stats_for_unit(u).low_flight)
                });
            let flight = combat_order.or_else(|| {
                if is_recon_helicopter {
                    let provinces = &view.as_ref()?.provinces;
                    aviation::reconnaissance_order(state, army, &frontier, provinces, aviation_fuel)
                } else {
                    aviation::order(state, army, &frontier, aviation_fuel)
                }
            });
            if let Some((order, fuel)) = flight {
                if matches!(order, Command::BombardPoint { .. }) {
                    bombs -= army.units.len() as u32;
                }
                aviation_fuel -= fuel;
                cmds.push(order);
                orders_issued += 1;
            }
            continue;
        }
        let army_hp: i32 = army
            .units
            .iter()
            .filter_map(|uid| state.units.get(uid).map(|u| u.hp))
            .sum();
        let is_navy = army.units.iter().any(|uid| {
            state
                .units
                .get(uid)
                .is_some_and(|u| u.kind == UnitKind::Navy)
        });
        if is_navy {
            continue;
        }

        let Some(cur_prov) = state.provinces.get(&army.location) else {
            continue;
        };

        // 6a) Se em combate em grande desvantagem, recua para vizinho amigo seguro.
        if contested_provs.contains(&army.location) {
            let foe_hp = hostile_hp_by_prov.get(&army.location).copied().unwrap_or(0);
            if foe_hp > army_hp * 2 {
                if let Some(safe) = cur_prov.neighbors.iter().find(|nb| {
                    state.edge_type(army.location, nb.id) == Some(EdgeType::Road)
                        && state.provinces.get(&nb.id).is_some_and(|np| {
                            !np.is_sea
                                && np.owner == Some(player)
                                && hostile_hp_by_prov.get(&nb.id).copied().unwrap_or(0) == 0
                        })
                }) {
                    cmds.push(Command::RetreatArmy {
                        army: aid,
                        to: safe.id,
                    });
                    orders_issued += 1;
                }
            }
            continue;
        }

        // 6b) Reforça província aliada vizinha que esteja sob ataque.
        if let Some(help) = cur_prov.neighbors.iter().find(|nb| {
            state.edge_type(army.location, nb.id) == Some(EdgeType::Road)
                && contested_provs.contains(&nb.id)
                && state.provinces.get(&nb.id).is_some_and(|np| {
                    !np.is_sea && np.owner.is_some_and(|o| state.are_allied(player, o))
                })
        }) {
            cmds.push(Command::MoveArmy {
                army: aid,
                to: help.id,
            });
            orders_issued += 1;
            continue;
        }

        // 6c) Avalia vizinhos terrestres não-aliados (expansão neutra ou ataque em vantagem).
        let mut best_target: Option<(i64, ProvinceId, bool)> = None; // (score, id, is_enemy)
        let mut threatened_by_stronger = false;

        let can_capture = army.units.iter().any(|id| {
            state
                .units
                .get(id)
                .is_some_and(|unit| unit.kind == UnitKind::Infantry)
        });
        for nb in &cur_prov.neighbors {
            if state.edge_type(army.location, nb.id).is_none() {
                continue;
            }
            let Some(np) = state.provinces.get(&nb.id) else {
                continue;
            };
            if np.is_sea || state.road_junctions.contains(&np.id) {
                continue;
            }
            if np.owner.is_some_and(|o| state.are_allied(player, o)) {
                continue;
            }
            let foe_hp = hostile_hp_by_prov.get(&nb.id).copied().unwrap_or(0);
            let is_enemy = np.owner.is_some();
            let distance = i64::from(nb.km) * i64::from(policy.distance_penalty) / 100;
            let vp = i64::from(np.victory_points);
            let supply_bonus = if can_capture && policy.supply_cut_weight > 0 {
                supply_targets.score(nb.id) * i64::from(policy.supply_cut_weight)
            } else {
                0
            };
            if foe_hp == 0 {
                // Província indefesa: prioriza províncias-chave (alto VP) e inimigas!
                let score = vp * i64::from(policy.open_vp)
                    + i64::from(if is_enemy {
                        policy.enemy_bonus
                    } else {
                        policy.neutral_bonus
                    })
                    - distance
                    + supply_bonus;
                if best_target.is_none_or(|(bs, _, _)| score > bs) {
                    best_target = Some((score, nb.id, is_enemy));
                }
            } else if i64::from(army_hp) * 100
                >= i64::from(foe_hp) * i64::from(policy.min_attack_ratio_pct)
            {
                // Ataque em vantagem (>= 1.1x HP do defensor).
                let score = vp * i64::from(policy.defended_vp)
                    + (i64::from(army_hp) - i64::from(foe_hp)) / 10
                    - distance
                    + supply_bonus;
                if best_target.is_none_or(|(bs, _, _)| score > bs) {
                    best_target = Some((score, nb.id, true));
                }
            } else {
                threatened_by_stronger = true;
            }
        }

        if let Some((_, target_id, is_enemy)) = best_target {
            if is_enemy && army.amphibious == AmphibiousState::OnLand {
                cmds.push(Command::AttackProvince {
                    army: aid,
                    target: target_id,
                });
            } else {
                cmds.push(Command::MoveArmy {
                    army: aid,
                    to: target_id,
                });
            }
            orders_issued += 1;
        } else if threatened_by_stronger && !cur_prov.is_sea {
            if army.stance != ArmyStance::Fortified {
                cmds.push(Command::FortifyArmy { army: aid });
                orders_issued += 1;
            }
        } else if let Some(&next_hop) = step_toward_front.get(&army.location) {
            // Exército no interior avança em direção à frente de batalha.
            cmds.push(Command::MoveArmy {
                army: aid,
                to: next_hop,
            });
            orders_issued += 1;
        }
    }

    cmds
}

fn decide_diplomacy(
    state: &GameState,
    player: PlayerId,
    my_provs: &[ProvinceId],
    cmds: &mut Vec<Command>,
) {
    if state.players.len() < 3 {
        return; // em duelos 1v1 não faz aliança para não travar a partida
    }
    let allies = state.allies_of(player);
    let total_vp = state.total_victory_points().max(1);
    let vp_goal = state.victory_points_target.unwrap_or_else(|| {
        ((total_vp as u64 * state.config.victory_control_percent as u64).div_ceil(100)) as u32
    });

    // Verifica se ainda existe algum adversário ativo não-aliado.
    let active_non_allies = state
        .players
        .keys()
        .copied()
        .filter(|&pid| {
            !state.are_allied(player, pid)
                && (state
                    .provinces
                    .values()
                    .any(|p| !p.is_sea && p.owner == Some(pid))
                    || state.units.values().any(|u| u.owner == pid))
        })
        .count();

    // Rompe aliança se o aliado está perto de vencer ou se não restam inimigos comuns!
    for &ally in &allies {
        let ally_vp = state.player_victory_points(ally);
        if active_non_allies == 0 || ally_vp * 100 >= vp_goal.max(1) * 75 {
            cmds.push(Command::BreakAlliance { target: ally });
            return;
        }
    }

    // Aceita proposta pendente se tiver menos de 2 aliados e ainda houver inimigos.
    if allies.len() < 2 && active_non_allies >= 2 {
        if let Some(&(from, _)) = state
            .alliance_proposals
            .iter()
            .find(|&&(from, to)| to == player && !state.are_allied(player, from))
        {
            cmds.push(Command::AcceptAlliance { from });
            return;
        }
    }

    // Ocasionalmente propõe aliança para uma nação não-vizinha se estiver sem aliados.
    if allies.is_empty() && active_non_allies >= 3 && state.tick.is_multiple_of(50) {
        let mut border_owners = BTreeSet::new();
        for &pid in my_provs {
            if let Some(p) = state.provinces.get(&pid) {
                for nb in &p.neighbors {
                    if let Some(o) = state.provinces.get(&nb.id).and_then(|np| np.owner) {
                        border_owners.insert(o);
                    }
                }
            }
        }
        if let Some(&cand) = state.players.keys().find(|&&other| {
            other != player
                && !border_owners.contains(&other)
                && !state.alliance_proposals.contains(&(player, other))
                && state
                    .provinces
                    .values()
                    .any(|p| !p.is_sea && p.owner == Some(other))
        }) {
            cmds.push(Command::ProposeAlliance { target: cand });
        }
    }
}

/// BFS multi-fonte a partir das províncias de fronteira (ou de alvos não-aliados se sem fronteira)
/// devolvendo o próximo salto para exércitos estacionados no interior chegarem à frente.
fn next_step_to_frontline(
    state: &GameState,
    player: PlayerId,
    frontier: &BTreeSet<ProvinceId>,
) -> BTreeMap<ProvinceId, ProvinceId> {
    let mut next_hop: BTreeMap<ProvinceId, ProvinceId> = BTreeMap::new();
    let mut visited: BTreeSet<ProvinceId> = BTreeSet::new();
    let mut queue: VecDeque<ProvinceId> = VecDeque::new();

    for &f in frontier {
        visited.insert(f);
        queue.push_back(f);
    }
    for p in state.provinces.values() {
        if !p.is_sea
            && !p.owner.is_some_and(|o| state.are_allied(player, o))
            && !state.road_junctions.contains(&p.id)
            && (frontier.is_empty()
                || state.is_coastal(p.id)
                || p.neighbors
                    .iter()
                    .any(|n| state.road_junctions.contains(&n.id)))
            && visited.insert(p.id)
        {
            queue.push_back(p.id);
        }
    }

    while let Some(cur) = queue.pop_front() {
        let Some(p) = state.provinces.get(&cur) else {
            continue;
        };
        for nb in &p.neighbors {
            if visited.contains(&nb.id) {
                continue;
            }
            if state.edge_type(nb.id, cur).is_none() {
                continue;
            }
            if let Some(np) = state.provinces.get(&nb.id) {
                // Só propaga por províncias próprias/aliadas ou mar (para atravessar até o alvo).
                if np.is_sea
                    || state.road_junctions.contains(&np.id)
                    || np.owner.is_some_and(|o| state.are_allied(player, o))
                {
                    visited.insert(nb.id);
                    next_hop.insert(nb.id, cur);
                    queue.push_back(nb.id);
                }
            }
        }
    }
    next_hop
}
