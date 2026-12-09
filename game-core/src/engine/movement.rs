//! Movimento de exércitos (terra, mar e ar) e chegadas.

use super::*;

pub(super) fn movement(state: &mut GameState) {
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

    let repeat_patrols: Vec<_> = state
        .armies
        .values()
        .filter_map(|army| {
            (army.refuel_ticks_left == 0 && army.air_mission.is_none() && army.movement.is_none())
                .then_some((army.id, army.owner, army.repeat_air_patrol_point?))
        })
        .collect();
    for (army, owner, point) in repeat_patrols {
        match apply(
            state,
            owner,
            Command::FlyToPoint {
                army,
                point,
                patrol: true,
            },
        ) {
            Ok(()) | Err(CommandError::NotEnoughAviationFuel) => {}
            Err(_) => {
                if let Some(army) = state.armies.get_mut(&army) {
                    army.repeat_air_patrol_point = None;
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
            if let Some(player) = state
                .players
                .get_mut(&owner)
                .filter(|_| state.config.air_centers.is_empty())
            {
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
        if result.is_err()
            && !matches!(
                result,
                Err(CommandError::NotEnoughResources | CommandError::NotEnoughAviationFuel)
            )
        {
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
            let next = *movement.path.front()?;
            if movement.retreating
                || army.air_mission.is_some()
                || state.edge_type(army.location, next) != Some(EdgeType::Road)
            {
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
                next,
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
        let invalid_leg = !on_air_mission
            && state
                .armies
                .get(&aid)
                .and_then(|army| army.movement.as_ref()?.path.front().copied())
                .is_some_and(|next| state.edge_type(loc, next).is_none());
        if invalid_leg {
            crate::commands::set_army_movement(state, aid, None);
            continue;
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
                            let total = embark_ticks_for(state);
                            if let Some(a) = state.armies.get_mut(&aid) {
                                a.amphibious = AmphibiousState::Embarking {
                                    progress_ticks: 1,
                                    total_ticks: total,
                                };
                                if total <= 1 {
                                    a.amphibious = AmphibiousState::TransportShip;
                                }
                            }
                            state.push_intel_report(owner, loc, "Embarque", true,
                                format!("Exército #{aid} iniciou embarque no RFA Lyme Bay ({total} ticks)."));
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
                crate::commands::army_march_edge_ticks_for_player(
                    state, owner, mv.path[0], mv.path[1], &kinds,
                )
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
                && mv.ticks_left >= mv.ticks_total
                && !mv.retreating
                && !on_air_mission
                && !crossing_intercepts.contains_key(&aid)
            {
                continue;
            }
            let intercept_at_current_location = crossing_intercepts
                .get(&aid)
                .is_some_and(|battle_province| *battle_province == loc);
            if intercept_at_current_location {
                mv.stop = None;
            }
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
            let total = embark_ticks_for(state);
            if let Some(a) = state.armies.get_mut(&aid) {
                a.amphibious = AmphibiousState::Disembarking {
                    progress_ticks: 0,
                    total_ticks: total,
                };
            }
            state.push_intel_report(
                owner,
                new_loc,
                "Desembarque",
                true,
                format!("Exército #{aid} iniciou desembarque do RFA Lyme Bay ({total} ticks)."),
            );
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
        let next = state.armies.get_mut(&aid).and_then(|army| {
            let next = army.patrol_waypoints.pop_front()?;
            if let Some(point) = army.repeat_air_patrol_point.replace(next) {
                army.patrol_waypoints.push_back(point);
            }
            Some((army.owner, next))
        });
        if let Some((owner, point)) = next {
            if apply(
                state,
                owner,
                Command::FlyToPoint {
                    army: aid,
                    point,
                    patrol: true,
                },
            )
            .is_ok()
            {
                continue;
            }
        }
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
            .filter(|a| a.amphibious == AmphibiousState::OnLand)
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
                    && a.amphibious == AmphibiousState::OnLand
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
