use crate::config::GameConfig;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

/// Ordens que um jogador pode dar. Chegam pelo WebSocket em JSON.
/// O `player` NÃO faz parte do comando: é derivado da sessão autenticada no servidor.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Command {
    Produce {
        province: ProvinceId,
        kind: UnitKind,
    },
    ProduceUnit {
        province: ProvinceId,
        definition_id: String,
    },
    Move {
        unit: UnitId,
        to: ProvinceId,
    },
    /// Retirada tática para uma província adjacente sem forças hostis.
    Retreat {
        unit: UnitId,
        to: ProvinceId,
    },
    /// Forma um exército unificado com unidades do jogador na mesma província.
    FormArmy {
        units: Vec<UnitId>,
    },
    /// Divide um exército extraindo um subconjunto de unidades para um novo exército.
    SplitArmy {
        army: ArmyId,
        units: Vec<UnitId>,
    },
    /// Move um exército inteiro junto (na velocidade da unidade mais lenta).
    MoveArmy {
        army: ArmyId,
        to: ProvinceId,
    },
    /// Retirada tática de um exército inteiro para um vizinho seguro.
    RetreatArmy {
        army: ArmyId,
        to: ProvinceId,
    },
    /// J4: Move um exército por uma rota de múltiplos pontos de passagem (waypoints).
    MoveArmyRoute {
        army: ArmyId,
        waypoints: Vec<ProvinceId>,
    },
    /// Move e para em um ponto intermediário de um trecho da rota calculada.
    MoveArmyToRoutePoint {
        army: ArmyId,
        to: ProvinceId,
        leg_index: usize,
        progress_per_mille: u16,
    },
    MoveArmyToRoadPoint {
        army: ArmyId,
        from: ProvinceId,
        to: ProvinceId,
        progress_per_mille: u16,
    },
    /// Inverte o trecho atual e para em um ponto já percorrido da mesma estrada.
    ReverseArmyToPoint {
        army: ArmyId,
        progress_per_mille: u16,
    },
    /// J4: Cancela a marcha em andamento de um exército.
    CancelArmyMove {
        army: ArmyId,
    },
    /// J4: Ordena assalto explícito a uma província alvo específica.
    AttackProvince {
        army: ArmyId,
        target: ProvinceId,
    },
    /// J4: Entrincheira/fortifica um exército parado (ganha bônus defensivo).
    FortifyArmy {
        army: ArmyId,
    },
    /// J4: Pausa ou retoma o deslocamento de um exército sem cancelar sua rota.
    SetArmyPaused {
        army: ArmyId,
        paused: bool,
    },
    /// Agenda uma parada em um ponto exato de um dos trechos da rota atual.
    SetArmyRouteStop {
        army: ArmyId,
        leg_index: usize,
        progress_per_mille: u16,
    },
    /// J5: Constrói ou repara uma estrutura em uma província controlada.
    Construct {
        province: ProvinceId,
        kind: BuildingKind,
    },
    /// J6: Inicia a pesquisa de uma tecnologia da árvore (`data/techs.json`).
    StartResearch {
        tech_id: String,
    },
    /// J7: Lança missão aérea (ataque ou reconhecimento) a partir da base com retorno obrigatório.
    SetAirPatrolRoute {
        army: ArmyId,
        points: Vec<[i32; 2]>,
    },
    FlyToPoint {
        army: ArmyId,
        point: [i32; 2],
        patrol: bool,
    },
    LaunchAirMission {
        army: ArmyId,
        target: ProvinceId,
        mission: AirMissionKind,
    },
    /// J7: Ordena bombardeio naval de uma frota em zona marítima contra província costeira adjacente.
    NavalBombard {
        army: ArmyId,
        target: ProvinceId,
    },
    /// J8: Envia agente de espionagem (inteligência ou sabotagem) contra província alvo.
    DeploySpy {
        target_province: ProvinceId,
        mission: SpyMission,
    },
    /// J8: Lança míssil tático convencional (interceptável por Antiaérea no alvo).
    LaunchTacticalMissile {
        from_province: ProvinceId,
        target_province: ProvinceId,
    },
    ProposeAlliance {
        target: PlayerId,
    },
    AcceptAlliance {
        from: PlayerId,
    },
    BreakAlliance {
        target: PlayerId,
    },
    /// Configura o refino automático e percentuais por derivado da nação.
    SetRefining {
        auto_ground: bool,
        auto_aviation: bool,
        auto_byproducts: bool,
        #[serde(default)]
        ground_rate_pct: Option<u8>,
        #[serde(default)]
        aviation_rate_pct: Option<u8>,
        #[serde(default)]
        byproducts_rate_pct: Option<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum CommandError {
    GameFinished,
    UnknownPlayer,
    UnknownProvince,
    UnknownUnit,
    UnknownArmy,
    NotYourProvince,
    NotYourUnit,
    NotYourArmy,
    NotEnoughResources,
    NotEnoughAviationFuel,
    AircraftRefueling,
    AircraftOnMission,
    NoPath,
    NotAdjacent,
    DestinationHostile,
    InvalidTarget,
    AlreadyAllied,
    NoPendingProposal,
    NotAllied,
    EmptySelection,
    UnitsNotInSameProvince,
    InvalidSplit,
    BuildingRequired,
    BuildingAlreadyExists,
    UnknownTech,
    TechRequired,
    TechAlreadyResearched,
    ResearchBusy,
    MissingPrerequisite,
    CoastalRequired,
    AirUnitRequired,
    NavalUnitRequired,
    OutOfRange,
    NotInSeaZone,
    InvalidSeaTarget,
}

fn army_is_in_combat(state: &GameState, army: &Army) -> bool {
    if army.movement.as_ref().is_some_and(|movement| {
        movement.stop.is_some() && movement.ticks_left < movement.ticks_total
    }) {
        return false;
    }
    state.units.values().any(|unit| {
        unit.hp > 0
            && unit.location == army.location
            && !unit.movement.as_ref().is_some_and(|movement| {
                movement.stop.is_some() && movement.ticks_left < movement.ticks_total
            })
            && !state.are_allied(unit.owner, army.owner)
    })
}

fn army_unit_kinds(state: &GameState, unit_ids: &[UnitId]) -> Vec<UnitKind> {
    unit_ids
        .iter()
        .filter_map(|uid| state.units.get(uid).map(|u| u.kind))
        .collect()
}

fn army_max_attack_range_km(state: &GameState, unit_ids: &[UnitId]) -> u32 {
    unit_ids
        .iter()
        .filter_map(|uid| state.units.get(uid))
        .map(|unit| state.stats_for_unit(unit).attack_range_km)
        .max()
        .unwrap_or(0)
}

fn army_max_flight_range_km(state: &GameState, unit_ids: &[UnitId]) -> u32 {
    let configured = unit_ids
        .iter()
        .filter_map(|uid| state.units.get(uid))
        .map(|unit| state.stats_for_unit(unit).flight_range_km)
        .max()
        .unwrap_or(0);
    if configured > 0 {
        configured
    } else {
        // Compatibilidade com tropas salvas antes de existir a autonomia de voo.
        army_max_attack_range_km(state, unit_ids).max(state.config.air_mission_max_km)
    }
}

fn has_visible_hostile_at(state: &GameState, player: PlayerId, target: ProvinceId) -> bool {
    if !state.visible_hostile_units_at(player, target).is_empty() {
        return true;
    }
    let recon_active = state
        .players
        .get(&player)
        .and_then(|p| p.recon_reveals.get(&target))
        .is_some_and(|until| *until > state.tick);
    recon_active
        && state.units.values().any(|unit| {
            unit.location == target && unit.hp > 0 && !state.are_allied(unit.owner, player)
        })
}

/// Há aeronave hostil não furtiva em missão em `target` (ou chegando nela)
/// dentro da cobertura de radar aéreo de `player`: alvo válido para interceptação.
pub(crate) fn has_detected_hostile_air_at(
    state: &GameState,
    player: PlayerId,
    target: ProvinceId,
) -> bool {
    let air_radar = state.radar_coverage_for(player).air;
    state.armies.values().any(|army| {
        army.air_mission.is_some()
            && !state.are_allied(army.owner, player)
            && !state.army_is_stealth(army)
            && (army.location == target
                || army.movement.as_ref().and_then(|m| m.path.front()) == Some(&target))
            && (air_radar.contains(&army.location)
                || army
                    .movement
                    .as_ref()
                    .and_then(|m| m.path.front())
                    .is_some_and(|next| air_radar.contains(next)))
    })
}

/// Distância da província de origem até o marcador atual de uma força. Uma
/// unidade em marcha continua tendo `location` na origem do trecho; por isso o
/// centro dessa província não representa sua posição real no mapa.
fn distance_from_province_to_army_km(
    state: &GameState,
    from: ProvinceId,
    army: &Army,
) -> Option<u32> {
    let Some(movement) = army.movement.as_ref() else {
        return shortest_distance_km(&state.provinces, from, army.location);
    };
    let Some(&next) = movement.path.front() else {
        return shortest_distance_km(&state.provinces, from, army.location);
    };
    let edge_km = movement.leg_km(&state.provinces, army.location)?;
    let total = movement.ticks_total.max(1);
    let elapsed = total.saturating_sub(movement.ticks_left.min(total));
    let traveled = ((u64::from(edge_km) * u64::from(elapsed)) / u64::from(total)) as u32;
    [
        (army.location, traveled),
        (next, edge_km.saturating_sub(traveled)),
    ]
    .into_iter()
    .filter_map(|(anchor, offset)| {
        shortest_distance_km(&state.provinces, from, anchor)
            .map(|distance| distance.saturating_add(offset))
    })
    .min()
}

fn visible_hostile_distance_km(
    state: &GameState,
    player: PlayerId,
    from: ProvinceId,
    target: ProvinceId,
) -> Option<u32> {
    let visible_units = state.visible_hostile_units_at(player, target);
    if visible_units.is_empty() {
        return None;
    }
    state
        .armies
        .values()
        .filter(|army| !state.are_allied(army.owner, player))
        .filter(|army| army.location == target)
        .filter(|army| army.units.iter().any(|uid| visible_units.contains(uid)))
        .filter_map(|army| distance_from_province_to_army_km(state, from, army))
        .min()
}

pub(crate) fn air_direct_ticks_for_km(
    state: &GameState,
    player: PlayerId,
    distance_km: u32,
    unit_ids: &[UnitId],
) -> Option<u32> {
    unit_ids
        .iter()
        .filter_map(|id| state.units.get(id))
        .filter(|unit| unit.kind == UnitKind::Aircraft)
        .map(|unit| {
            state.stats_for_unit(unit).travel_ticks_scaled(
                distance_km,
                false,
                state.tech_speed_bonus_percent(player, UnitKind::Aircraft),
                state.config.travel_time_scale,
            )
        })
        .max()
}

fn player_resource_is_empty(state: &GameState, player: PlayerId, resource: &str) -> bool {
    state.players.get(&player).is_none_or(|pl| match resource {
        "oil" => pl.resources.oil <= 0,
        "metal" => pl.resources.metal <= 0,
        _ => true,
    })
}

fn air_mission_fuel_cost(
    state: &GameState,
    members: &[UnitId],
    outbound_km: u32,
    mission: AirMissionKind,
    timed_ticks: u32,
) -> i64 {
    members
        .iter()
        .filter_map(|uid| state.units.get(uid))
        .map(|unit| {
            let stats = state.stats_for_unit(unit);
            let flight_km = if mission == AirMissionKind::Ferry {
                u64::from(outbound_km)
            } else {
                u64::from(outbound_km).saturating_mul(2)
            };
            let liters_per_km = u64::from(stats.movement_fuel_liters_per_km());
            let patrol_liters = if mission.loiters() || timed_ticks > 0 {
                let bonus =
                    u64::from(state.tech_speed_bonus_percent(unit.owner, UnitKind::Aircraft));
                let speed = u64::from(stats.speed_km_per_hour.max(1)) * (100 + bonus) / 100;
                speed
                    .saturating_mul(u64::from(if timed_ticks > 0 {
                        timed_ticks
                    } else {
                        state.config.air_patrol_fuel_ticks.max(1)
                    }))
                    .saturating_mul(liters_per_km)
                    .div_ceil(u64::from(state.config.travel_time_scale.max(1)))
            } else {
                0
            };
            (if timed_ticks > 0 { 0 } else { flight_km })
                .saturating_mul(liters_per_km)
                .saturating_add(patrol_liters)
                .min(i64::MAX as u64) as i64
        })
        .sum()
}

pub(crate) fn set_army_movement(state: &mut GameState, army_id: ArmyId, mv: Option<Movement>) {
    let members = match state.armies.get_mut(&army_id) {
        Some(a) => {
            a.movement = mv.clone();
            a.units.clone()
        }
        None => return,
    };
    for uid in members {
        if let Some(u) = state.units.get_mut(&uid) {
            u.movement = mv.clone();
        }
    }
}

fn start_production(
    state: &mut GameState,
    player: PlayerId,
    province: ProvinceId,
    kind: UnitKind,
    definition_id: Option<String>,
) -> Result<(), CommandError> {
    let stats = state
        .config
        .definition_stats(definition_id.as_deref(), kind)
        .clone();
    if let Some(ref tech_id) = stats.required_tech {
        if !state
            .players
            .get(&player)
            .is_some_and(|pl| pl.researched_techs.contains(tech_id))
        {
            return Err(CommandError::TechRequired);
        }
    }
    let prov = state
        .provinces
        .get(&province)
        .ok_or(CommandError::UnknownProvince)?;
    if prov.is_sea {
        return Err(CommandError::InvalidTarget);
    }
    if prov.owner != Some(player) {
        return Err(CommandError::NotYourProvince);
    }
    if let Some(required) = stats.required_building {
        if !prov.has_operational_building(required) {
            return Err(CommandError::BuildingRequired);
        }
    }
    let resources = &mut state
        .players
        .get_mut(&player)
        .ok_or(CommandError::UnknownPlayer)?
        .resources;
    if !resources.can_afford(&stats.cost) {
        return Err(CommandError::NotEnoughResources);
    }
    resources.sub(&stats.cost);
    state.production.push(ProductionOrder {
        owner: player,
        province,
        kind,
        definition_id,
        ticks_left: stats.build_ticks,
    });
    Ok(())
}

const PROVINCE_SNAP_PER_MILLE: u16 = 50;

fn move_army_to_road_point(
    state: &mut GameState,
    player: PlayerId,
    army: ArmyId,
    from: ProvinceId,
    to: ProvinceId,
    progress: u16,
) -> Result<(), CommandError> {
    let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
    if a.owner != player {
        return Err(CommandError::NotYourArmy);
    }
    let kinds = army_unit_kinds(state, &a.units);
    if kinds.is_empty()
        || kinds.iter().any(|kind| kind.domain() != UnitDomain::Land)
        || a.air_mission.is_some()
        || a.amphibious != AmphibiousState::OnLand
        || state.edge_type(from, to) != Some(EdgeType::Road)
    {
        return Err(CommandError::InvalidTarget);
    }
    let destination = if progress <= PROVINCE_SNAP_PER_MILLE {
        Some(from)
    } else if progress >= 1000 - PROVINCE_SNAP_PER_MILLE {
        Some(to)
    } else {
        None
    };
    if let Some(to) = destination {
        return apply(state, player, Command::MoveArmy { army, to });
    }
    let origin = a.location;
    let current = a.movement.as_ref().and_then(|mv| {
        mv.path
            .front()
            .map(|&next| (next, mv.ticks_left, mv.ticks_total))
    });
    let progress = progress.clamp(1, 999);
    if let Some((next, left, total)) = current {
        let clicked = if (origin, next) == (from, to) {
            Some(progress)
        } else if (origin, next) == (to, from) {
            Some(1000 - progress)
        } else {
            None
        };
        if let Some(clicked) = clicked {
            let elapsed = total.saturating_sub(left);
            let current_progress = u64::from(elapsed) * 1000 / u64::from(total.max(1));
            return if u64::from(clicked) < current_progress {
                apply(
                    state,
                    player,
                    Command::ReverseArmyToPoint {
                        army,
                        progress_per_mille: clicked,
                    },
                )
            } else {
                apply(
                    state,
                    player,
                    Command::SetArmyRouteStop {
                        army,
                        leg_index: 0,
                        progress_per_mille: clicked,
                    },
                )
            };
        }
        if state.edge_type(origin, next) != Some(EdgeType::Road) {
            return Err(CommandError::InvalidTarget);
        }
    }
    if army_is_in_combat(state, a) {
        return Err(CommandError::InvalidTarget);
    }

    let mut starts = vec![(origin, origin, None)];
    if let Some((next, left, total)) = current {
        starts = vec![(next, origin, Some((next, left, total)))];
        if left < total {
            starts.push((origin, next, Some((origin, total - left, total))));
        } else {
            starts.push((origin, origin, None));
        }
    }
    let mut best = None;
    for (start, location, first_leg) in starts {
        for (entry, exit, stop_progress) in [(from, to, progress), (to, from, 1000 - progress)] {
            let Some(mut path) = (if start == entry {
                Some(VecDeque::new())
            } else {
                find_army_path_for_player(state, player, start, entry, &kinds)
            }) else {
                continue;
            };
            let mut cursor = start;
            let mut cost = u64::from(first_leg.map_or(0, |(_, left, _)| left));
            for &next in &path {
                let ticks = army_edge_ticks_for_player(state, player, cursor, next, &kinds)
                    .ok_or(CommandError::NoPath)?;
                cost += u64::from(route_step_cost(
                    &state.provinces,
                    cursor,
                    next,
                    ticks,
                    state.config.land_route_water_cost_pct,
                ));
                cursor = next;
            }
            let ticks = army_edge_ticks_for_player(state, player, entry, exit, &kinds)
                .ok_or(CommandError::NoPath)?;
            cost += (u64::from(ticks) * u64::from(stop_progress)).div_ceil(1000);
            if best
                .as_ref()
                .is_some_and(|(best_cost, _, _)| cost >= *best_cost)
            {
                continue;
            }
            path.push_back(exit);
            let mut movement = if let Some((first, left, total)) = first_leg {
                path.push_front(first);
                Movement {
                    path,
                    ticks_left: left,
                    ticks_total: total,
                    retreating: false,
                    stop: None,
                    direct_km: None,
                }
            } else {
                let first = path[0];
                let ticks = army_edge_ticks_for_player(state, player, location, first, &kinds)
                    .ok_or(CommandError::NoPath)?;
                Movement::new(path, ticks, false)
            };
            movement.stop = Some(MovementStop {
                from: entry,
                to: exit,
                progress_per_mille: stop_progress,
            });
            best = Some((cost, location, movement));
        }
    }
    let (_, location, movement) = best.ok_or(CommandError::NoPath)?;
    if let Some(a) = state.armies.get_mut(&army) {
        a.location = location;
        a.paused = false;
        a.stance = ArmyStance::Normal;
        a.attack_target = None;
        a.bombard_target = None;
        for id in &a.units {
            if let Some(unit) = state.units.get_mut(id) {
                unit.location = location;
            }
        }
    }
    set_army_movement(state, army, Some(movement));
    Ok(())
}

pub fn apply(state: &mut GameState, player: PlayerId, cmd: Command) -> Result<(), CommandError> {
    if state.finished {
        return Err(CommandError::GameFinished);
    }
    if !state.players.contains_key(&player) {
        return Err(CommandError::UnknownPlayer);
    }
    match cmd {
        Command::Produce { province, kind } => {
            start_production(state, player, province, kind, None)
        }
        Command::ProduceUnit {
            province,
            definition_id,
        } => {
            if definition_id == GameConfig::TRANSPORT_SHIP_ID {
                return Err(CommandError::InvalidTarget);
            }
            let definition = state
                .config
                .unit_definition(&definition_id)
                .ok_or(CommandError::InvalidTarget)?;
            start_production(
                state,
                player,
                province,
                definition.kind,
                Some(definition_id),
            )
        }
        Command::Move { unit, to } => {
            if let Some(aid) = state.army_of_unit(unit) {
                return apply(state, player, Command::MoveArmy { army: aid, to });
            }
            if !state.provinces.contains_key(&to) {
                return Err(CommandError::UnknownProvince);
            }
            let (from, kind) = {
                let u = state.units.get(&unit).ok_or(CommandError::UnknownUnit)?;
                if u.owner != player {
                    return Err(CommandError::NotYourUnit);
                }
                (u.location, u.kind)
            };
            let unit_stats = state.stats_for_unit(&state.units[&unit]).clone();
            let path = find_path(&state.provinces, from, to, kind, &state.config)
                .ok_or(CommandError::NoPath)?;
            let first = *path.front().ok_or(CommandError::NoPath)?;
            let ticks = edge_ticks_for_stats(
                &state.provinces,
                from,
                first,
                kind,
                &unit_stats,
                &state.config,
                0,
            )
            .ok_or(CommandError::NoPath)?;
            if let Some(u) = state.units.get_mut(&unit) {
                u.movement = Some(Movement::new(path, ticks, false));
            }
            Ok(())
        }
        Command::Retreat { unit, to } => {
            if let Some(aid) = state.army_of_unit(unit) {
                return apply(state, player, Command::RetreatArmy { army: aid, to });
            }
            if !state.provinces.contains_key(&to) {
                return Err(CommandError::UnknownProvince);
            }
            let (from, kind) = {
                let u = state.units.get(&unit).ok_or(CommandError::UnknownUnit)?;
                if u.owner != player {
                    return Err(CommandError::NotYourUnit);
                }
                (u.location, u.kind)
            };
            let unit_stats = state.stats_for_unit(&state.units[&unit]).clone();
            let in_combat = state
                .units
                .values()
                .any(|u| u.location == from && !state.are_allied(u.owner, player));
            if !in_combat {
                return Err(CommandError::InvalidTarget);
            }
            let base_ticks = edge_ticks_for_stats(
                &state.provinces,
                from,
                to,
                kind,
                &unit_stats,
                &state.config,
                0,
            )
            .ok_or(CommandError::NotAdjacent)?;
            let dest_ok = state.provinces.get(&to).is_some_and(|p| {
                if p.is_sea {
                    kind == UnitKind::Navy
                } else {
                    p.owner.is_some_and(|o| state.are_allied(o, player))
                }
            });
            if !dest_ok {
                return Err(CommandError::DestinationHostile);
            }
            let dest_hostile = state
                .units
                .values()
                .any(|u| u.location == to && !state.are_allied(u.owner, player));
            if dest_hostile {
                return Err(CommandError::DestinationHostile);
            }
            let mut path = VecDeque::new();
            path.push_back(to);
            if let Some(u) = state.units.get_mut(&unit) {
                u.movement = Some(Movement::new(path, (base_ticks / 2).max(1), true));
            }
            Ok(())
        }
        Command::FormArmy { units } => {
            let unique: BTreeSet<UnitId> = units.into_iter().collect();
            if unique.is_empty() {
                return Err(CommandError::EmptySelection);
            }
            let mut common_loc: Option<ProvinceId> = None;
            let mut common_domain: Option<UnitDomain> = None;
            let mut all_supplied = true;
            for &uid in &unique {
                let u = state.units.get(&uid).ok_or(CommandError::UnknownUnit)?;
                if u.owner != player {
                    return Err(CommandError::NotYourUnit);
                }
                match common_loc {
                    None => common_loc = Some(u.location),
                    Some(loc) if loc != u.location => {
                        return Err(CommandError::UnitsNotInSameProvince);
                    }
                    _ => {}
                }
                match common_domain {
                    None => common_domain = Some(u.kind.domain()),
                    Some(domain) if domain != u.kind.domain() => {
                        return Err(CommandError::InvalidTarget);
                    }
                    _ => {}
                }
                if !u.supplied {
                    all_supplied = false;
                }
                if let Some(aid) = state.army_of_unit(uid) {
                    if state.armies.get(&aid).is_some_and(|a| {
                        a.air_mission.is_some() || a.amphibious != AmphibiousState::OnLand
                    }) {
                        return Err(CommandError::InvalidTarget);
                    }
                }
            }
            let location = common_loc.ok_or(CommandError::EmptySelection)?;

            // Remove as unidades selecionadas de quaisquer exércitos anteriores.
            for army in state.armies.values_mut() {
                army.units.retain(|uid| !unique.contains(uid));
            }
            state.armies.retain(|_, a| !a.units.is_empty());

            let member_vec: Vec<UnitId> = unique.into_iter().collect();
            for &uid in &member_vec {
                if let Some(u) = state.units.get_mut(&uid) {
                    u.movement = None;
                }
            }
            let all_air = member_vec.iter().all(|uid| {
                state
                    .units
                    .get(uid)
                    .is_some_and(|u| u.kind == UnitKind::Aircraft)
            });
            let aid = state.next_army_id.max(1);
            state.next_army_id = aid + 1;
            state.armies.insert(
                aid,
                Army {
                    id: aid,
                    owner: player,
                    location,
                    units: member_vec,
                    movement: None,
                    previous_location: None,
                    supplied: all_supplied,
                    stance: ArmyStance::Normal,
                    paused: false,
                    attack_target: None,
                    home_base: all_air.then_some(location),
                    air_mission: None,
                    repeat_air_strike_target: None,
                    repeat_air_patrol_point: None,
                    patrol_waypoints: Default::default(),
                    bombard_target: None,
                    amphibious: AmphibiousState::OnLand,
                    embark_canceling: false,
                    refuel_ticks_left: 0,
                    aa_cooldown: 0,
                    ranged_cooldown_ticks: 0,
                    keep_separate: false,
                },
            );
            Ok(())
        }
        Command::SplitArmy { army, units } => {
            let split_set: BTreeSet<UnitId> = units.into_iter().collect();
            if split_set.is_empty() {
                return Err(CommandError::EmptySelection);
            }
            let (mut detached, remaining) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                if a.air_mission.is_some() || a.amphibious != AmphibiousState::OnLand {
                    return Err(CommandError::InvalidTarget);
                }
                let member_set: BTreeSet<UnitId> = a.units.iter().copied().collect();
                if !split_set.is_subset(&member_set) || split_set.len() >= member_set.len() {
                    return Err(CommandError::InvalidSplit);
                }
                let rem: Vec<UnitId> = a
                    .units
                    .iter()
                    .copied()
                    .filter(|uid| !split_set.contains(uid))
                    .collect();
                (a.clone(), rem)
            };

            if let Some(a) = state.armies.get_mut(&army) {
                a.units = remaining;
                a.keep_separate = true;
            }
            detached.units = split_set.into_iter().collect();
            let new_all_air = detached.units.iter().all(|uid| {
                state
                    .units
                    .get(uid)
                    .is_some_and(|u| u.kind == UnitKind::Aircraft)
            });
            let new_id = state.next_army_id.max(1);
            state.next_army_id = new_id + 1;
            detached.id = new_id;
            detached.keep_separate = true;
            detached.repeat_air_patrol_point = None;
            detached.patrol_waypoints.clear();
            detached.home_base =
                new_all_air.then(|| detached.home_base.unwrap_or(detached.location));
            let movement = detached.movement.take();
            state.armies.insert(new_id, detached);
            set_army_movement(state, new_id, movement);
            Ok(())
        }
        Command::MoveArmy { army, to } => {
            if !state.provinces.contains_key(&to) {
                return Err(CommandError::UnknownProvince);
            }
            let (from, kinds, current_movement) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                if a.air_mission.is_some() || a.refuel_ticks_left > 0 {
                    return Err(CommandError::InvalidTarget);
                }
                if army_is_in_combat(state, a) {
                    return Err(CommandError::InvalidTarget);
                }
                let ks = army_unit_kinds(state, &a.units);
                if ks.is_empty() {
                    return Err(CommandError::UnknownArmy);
                }
                (a.location, ks, a.movement.clone())
            };
            let current_next = current_movement
                .as_ref()
                .filter(|movement| !movement.retreating)
                .and_then(|movement| movement.path.front().copied());
            // Ao mandar voltar para a origem do trecho atual, inverte a marcha no
            // ponto exato em vez de obrigar a tropa a chegar ao destino antigo.
            if current_next.is_some() && to == from {
                let current = current_movement.ok_or(CommandError::NoPath)?;
                let next = current_next.ok_or(CommandError::NoPath)?;
                let elapsed = current.ticks_total.saturating_sub(current.ticks_left);
                if elapsed == 0 {
                    return Err(CommandError::InvalidTarget);
                }
                let reversed = Movement {
                    path: VecDeque::from([from]),
                    ticks_left: elapsed.max(1),
                    ticks_total: current.ticks_total.max(1),
                    retreating: false,
                    stop: None,
                    direct_km: None,
                };
                if let Some(a) = state.armies.get_mut(&army) {
                    a.location = next;
                    a.paused = false;
                    a.stance = ArmyStance::Normal;
                    a.attack_target = None;
                    a.bombard_target = None;
                }
                if let Some(a) = state.armies.get(&army) {
                    for uid in &a.units {
                        if let Some(unit) = state.units.get_mut(uid) {
                            unit.location = next;
                        }
                    }
                }
                set_army_movement(state, army, Some(reversed));
                return Ok(());
            }
            let routing_from = current_next.unwrap_or(from);
            if kinds.contains(&UnitKind::Aircraft) {
                return apply(
                    state,
                    player,
                    Command::LaunchAirMission {
                        army,
                        target: to,
                        mission: AirMissionKind::Ferry,
                    },
                );
            }
            let forward = if routing_from == to {
                Some(VecDeque::new())
            } else {
                find_army_path_for_player(state, player, routing_from, to, &kinds)
            };
            let reverse = if state.provinces.get(&to).is_some_and(|p| p.is_sea)
                && kinds.iter().all(|kind| kind.domain() == UnitDomain::Land)
            {
                current_next
                    .zip(current_movement.as_ref())
                    .and_then(|(next, movement)| {
                        if state.edge_type(from, next) != Some(EdgeType::Road) {
                            return None;
                        }
                        let back = find_army_path_for_player(state, player, from, to, &kinds)?;
                        let elapsed = movement.ticks_total.saturating_sub(movement.ticks_left);
                        let back_score = route_path_score(state, player, from, &back, &kinds)?
                            + u64::from(elapsed);
                        let forward_score = forward
                            .as_ref()
                            .and_then(|path| route_path_score(state, player, next, path, &kinds))
                            .map_or(u64::MAX, |score| score + u64::from(movement.ticks_left));
                        (back_score < forward_score).then_some((
                            next,
                            elapsed,
                            movement.ticks_total,
                            back,
                        ))
                    })
            } else {
                None
            };
            if let Some((next, elapsed, total, mut path)) = reverse {
                let (location, movement) = if elapsed == 0 {
                    let first = *path.front().ok_or(CommandError::NoPath)?;
                    let ticks =
                        army_march_edge_ticks_for_player(state, player, from, first, &kinds)
                            .ok_or(CommandError::NoPath)?;
                    (from, Movement::new(path, ticks, false))
                } else {
                    path.push_front(from);
                    (
                        next,
                        Movement {
                            path,
                            ticks_left: elapsed,
                            ticks_total: total,
                            retreating: false,
                            stop: None,
                            direct_km: None,
                        },
                    )
                };
                if let Some(a) = state.armies.get_mut(&army) {
                    a.location = location;
                    a.stance = ArmyStance::Normal;
                    a.paused = false;
                    a.attack_target = None;
                    a.bombard_target = None;
                    for unit in &a.units {
                        if let Some(unit) = state.units.get_mut(unit) {
                            unit.location = location;
                        }
                    }
                }
                set_army_movement(state, army, Some(movement));
                return Ok(());
            }
            let mut path = forward.ok_or(CommandError::NoPath)?;
            if let Some(next) = current_next {
                path.push_front(next);
            }
            let first = *path.front().ok_or(CommandError::NoPath)?;
            let ticks = army_march_edge_ticks_for_player(state, player, from, first, &kinds)
                .ok_or(CommandError::NoPath)?;
            if let Some(a) = state.armies.get_mut(&army) {
                a.stance = ArmyStance::Normal;
                a.paused = false;
                a.attack_target = None;
                a.bombard_target = None;
            }
            let movement =
                if let Some(current) = current_movement.filter(|_| current_next.is_some()) {
                    Movement {
                        path,
                        ticks_left: current.ticks_left,
                        ticks_total: current.ticks_total,
                        retreating: false,
                        stop: None,
                        direct_km: None,
                    }
                } else {
                    Movement::new(path, ticks, false)
                };
            set_army_movement(state, army, Some(movement));
            Ok(())
        }
        Command::RetreatArmy { army, to } => {
            if !state.provinces.contains_key(&to) {
                return Err(CommandError::UnknownProvince);
            }
            let (from, previous_location, kinds) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                if a.air_mission.is_some() {
                    return Err(CommandError::InvalidTarget);
                }
                let ks = army_unit_kinds(state, &a.units);
                if ks.is_empty() {
                    return Err(CommandError::UnknownArmy);
                }
                (a.location, a.previous_location, ks)
            };
            let in_combat = state
                .units
                .values()
                .any(|u| u.location == from && !state.are_allied(u.owner, player));
            if !in_combat {
                return Err(CommandError::InvalidTarget);
            }
            if previous_location != Some(to) {
                return Err(CommandError::InvalidTarget);
            }
            let base_ticks = army_march_edge_ticks_for_player(state, player, from, to, &kinds)
                .ok_or(CommandError::NotAdjacent)?;
            let dest_ok = state.provinces.get(&to).is_some_and(|p| {
                if p.is_sea {
                    kinds.iter().all(|&k| k == UnitKind::Navy)
                } else {
                    p.owner.is_some_and(|o| state.are_allied(o, player))
                }
            });
            if !dest_ok {
                return Err(CommandError::DestinationHostile);
            }
            let dest_hostile = state
                .units
                .values()
                .any(|u| u.location == to && !state.are_allied(u.owner, player));
            if dest_hostile {
                return Err(CommandError::DestinationHostile);
            }
            let mut path = VecDeque::new();
            path.push_back(to);
            if let Some(a) = state.armies.get_mut(&army) {
                a.stance = ArmyStance::Normal;
                a.paused = false;
                a.attack_target = None;
                a.air_mission = None;
                a.bombard_target = None;
            }
            set_army_movement(
                state,
                army,
                Some(Movement::new(path, (base_ticks / 2).max(1), true)),
            );
            Ok(())
        }
        Command::MoveArmyRoute { army, waypoints } => {
            if waypoints.is_empty() {
                return Err(CommandError::EmptySelection);
            }
            if waypoints.len() > 32 {
                return Err(CommandError::NoPath);
            }
            for &wp in &waypoints {
                if !state.provinces.contains_key(&wp) {
                    return Err(CommandError::UnknownProvince);
                }
            }
            let (from, kinds, current_movement) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                if a.air_mission.is_some() {
                    return Err(CommandError::InvalidTarget);
                }
                if army_is_in_combat(state, a) {
                    return Err(CommandError::InvalidTarget);
                }
                let ks = army_unit_kinds(state, &a.units);
                if ks.is_empty() {
                    return Err(CommandError::UnknownArmy);
                }
                (a.location, ks, a.movement.clone())
            };
            let current_next = current_movement
                .as_ref()
                .filter(|movement| !movement.retreating)
                .and_then(|movement| movement.path.front().copied());
            if kinds.contains(&UnitKind::Aircraft) {
                let target = *waypoints.last().ok_or(CommandError::EmptySelection)?;
                return apply(
                    state,
                    player,
                    Command::LaunchAirMission {
                        army,
                        target: target,
                        mission: AirMissionKind::Ferry,
                    },
                );
            }
            let mut full_path = VecDeque::new();
            let mut cursor = current_next.unwrap_or(from);
            if let Some(next) = current_next {
                // A primeira perna já está parcialmente percorrida. Mantê-la
                // na nova rota preserva a posição interpolada do marcador.
                full_path.push_back(next);
            }
            for wp in waypoints {
                if wp == cursor {
                    continue;
                }
                let seg = find_army_path_for_player(state, player, cursor, wp, &kinds)
                    .ok_or(CommandError::NoPath)?;
                for step in seg {
                    if full_path.len() >= 128 {
                        return Err(CommandError::NoPath);
                    }
                    full_path.push_back(step);
                }
                cursor = wp;
            }
            let first = *full_path.front().ok_or(CommandError::NoPath)?;
            let ticks = army_march_edge_ticks_for_player(state, player, from, first, &kinds)
                .ok_or(CommandError::NoPath)?;
            if let Some(a) = state.armies.get_mut(&army) {
                a.stance = ArmyStance::Normal;
                a.paused = false;
                a.attack_target = None;
                a.bombard_target = None;
            }
            let movement =
                if let Some(current) = current_movement.filter(|_| current_next.is_some()) {
                    Movement {
                        path: full_path,
                        ticks_left: current.ticks_left,
                        ticks_total: current.ticks_total,
                        retreating: false,
                        stop: None,
                        direct_km: None,
                    }
                } else {
                    Movement::new(full_path, ticks, false)
                };
            set_army_movement(state, army, Some(movement));
            Ok(())
        }
        Command::MoveArmyToRoadPoint {
            army,
            from,
            to,
            progress_per_mille,
        } => move_army_to_road_point(state, player, army, from, to, progress_per_mille),
        Command::MoveArmyToRoutePoint {
            army,
            to,
            leg_index,
            progress_per_mille,
        } => {
            apply(state, player, Command::MoveArmy { army, to })?;
            apply(
                state,
                player,
                Command::SetArmyRouteStop {
                    army,
                    leg_index,
                    progress_per_mille,
                },
            )
        }
        Command::ReverseArmyToPoint {
            army,
            progress_per_mille,
        } => {
            let (origin, current_progress) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                let movement = a.movement.as_ref().ok_or(CommandError::InvalidTarget)?;
                let elapsed = movement.ticks_total.saturating_sub(movement.ticks_left);
                let current =
                    ((u64::from(elapsed) * 1000) / u64::from(movement.ticks_total.max(1))) as u16;
                (a.location, current)
            };
            if progress_per_mille >= 1000 - PROVINCE_SNAP_PER_MILLE {
                return apply(
                    state,
                    player,
                    Command::SetArmyRouteStop {
                        army,
                        leg_index: 0,
                        progress_per_mille: 1000,
                    },
                );
            }
            let clicked = if progress_per_mille <= PROVINCE_SNAP_PER_MILLE {
                0
            } else {
                progress_per_mille
            };
            if clicked >= current_progress {
                return Err(CommandError::InvalidTarget);
            }
            apply(state, player, Command::MoveArmy { army, to: origin })?;
            apply(
                state,
                player,
                Command::SetArmyRouteStop {
                    army,
                    leg_index: 0,
                    progress_per_mille: 1000u16.saturating_sub(clicked),
                },
            )
        }
        Command::CancelArmyMove { army } => {
            let (is_embarking, is_air_mission) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                (
                    matches!(a.amphibious, AmphibiousState::Embarking { .. }),
                    a.air_mission.is_some(),
                )
            };
            if is_air_mission {
                // Aeronaves não podem parar no ar. Parar/Recuar inverte o voo
                // imediatamente, sem obrigar o esquadrão a alcançar o alvo antigo.
                let (mut mission, return_movement) = {
                    let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                    let mut mission = a.air_mission.clone().ok_or(CommandError::InvalidTarget)?;
                    let movement = if mission.returning {
                        a.movement.clone()
                    } else if let Some(outbound) = a.movement.as_ref() {
                        if mission.point.is_some() || mission.sortie.is_some() {
                            mission.point = air_current_point(state, a, &mission);
                            mission.leg_origin = None;
                        }
                        let elapsed = outbound
                            .ticks_total
                            .saturating_sub(outbound.ticks_left)
                            .max(1);
                        if let Some((point, base)) = mission
                            .point
                            .zip(state.config.air_centers.get(&mission.home_base))
                        {
                            let km = air_point_distance_km(point, *base);
                            let ticks = air_direct_ticks_for_km(state, player, km, &a.units)
                                .unwrap_or(elapsed);
                            Some(Movement::direct(mission.home_base, ticks, km))
                        } else {
                            Some(Movement::new(
                                VecDeque::from([mission.home_base]),
                                elapsed,
                                false,
                            ))
                        }
                    } else {
                        let ticks = air_direct_ticks(
                            state,
                            player,
                            a.location,
                            mission.home_base,
                            &a.units,
                        )
                        .unwrap_or(1);
                        Some(Movement::new(
                            VecDeque::from([mission.home_base]),
                            ticks.max(1),
                            false,
                        ))
                    };
                    (mission, movement)
                };
                mission.returning = true;
                mission.patrol_fuel_ticks = 0;
                if let Some(a) = state.armies.get_mut(&army) {
                    a.paused = false;
                    a.repeat_air_strike_target = None;
                    a.repeat_air_patrol_point = None;
                    a.patrol_waypoints.clear();
                    a.air_mission = Some(mission);
                }
                set_army_movement(state, army, return_movement);
                return Ok(());
            }
            if let Some(a) = state.armies.get_mut(&army) {
                // Em terra, parar preserva a marcha e o progresso interpolado.
                // Apagar `movement` faria o cliente reposicionar a tropa na origem.
                a.paused = !is_embarking && a.movement.is_some();
                a.attack_target = None;
                a.air_mission = None;
                a.repeat_air_strike_target = None;
                a.repeat_air_patrol_point = None;
                a.patrol_waypoints.clear();
                a.bombard_target = None;
                if !is_embarking {
                    if let Some(movement) = a.movement.as_mut() {
                        if let Some(&to) = movement.path.front() {
                            let progress =
                                (((movement.ticks_total.saturating_sub(movement.ticks_left))
                                    as u64
                                    * 1000)
                                    / u64::from(movement.ticks_total.max(1)))
                                    as u16;
                            movement.stop = Some(MovementStop {
                                from: a.location,
                                to,
                                progress_per_mille: progress,
                            });
                        }
                    }
                }
                if is_embarking {
                    // Reverte o progresso de embarque até 0 antes de voltar a OnLand.
                    a.embark_canceling = true;
                }
            }
            if is_embarking {
                set_army_movement(state, army, None);
            }
            Ok(())
        }
        Command::AttackProvince { army, target } => {
            if !state.provinces.contains_key(&target) {
                return Err(CommandError::UnknownProvince);
            }
            let (from, kinds, members, current_movement) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                if a.air_mission.is_some() || a.amphibious != AmphibiousState::OnLand {
                    return Err(CommandError::InvalidTarget);
                }
                if army_is_in_combat(state, a) {
                    return Err(CommandError::InvalidTarget);
                }
                if a.location == target {
                    return Err(CommandError::InvalidTarget);
                }
                let ks = army_unit_kinds(state, &a.units);
                if ks.is_empty() {
                    return Err(CommandError::UnknownArmy);
                }
                if ks.contains(&UnitKind::Aircraft) {
                    return Err(CommandError::InvalidTarget);
                }
                (a.location, ks, a.units.clone(), a.movement.clone())
            };
            if player_resource_is_empty(state, player, "metal") {
                return Err(CommandError::NotEnoughResources);
            }
            let ranged_km = army_max_attack_range_km(state, &members);
            if ranged_km > 0 {
                let distance = shortest_distance_km(&state.provinces, from, target)
                    .ok_or(CommandError::NoPath)?;
                if distance <= ranged_km && has_visible_hostile_at(state, player, target) {
                    if let Some(a) = state.armies.get_mut(&army) {
                        a.stance = ArmyStance::Normal;
                        a.paused = false;
                        a.attack_target = None;
                        a.air_mission = None;
                        a.bombard_target = Some(target);
                    }
                    set_army_movement(state, army, None);
                    return Ok(());
                }
                // Fora do alcance (ou ainda sem contato visual), uma força de
                // artilharia recebe a rota de ataque normalmente. O motor a
                // interrompe no ponto atual assim que radar e alcance tocarem
                // uma força hostil na província alvo.
            }
            let current_next = current_movement
                .as_ref()
                .filter(|movement| !movement.retreating)
                .and_then(|movement| movement.path.front().copied());
            let routing_from = current_next.unwrap_or(from);
            let mut path = if routing_from == target {
                VecDeque::new()
            } else {
                find_army_path_for_player(state, player, routing_from, target, &kinds)
                    .ok_or(CommandError::NoPath)?
            };
            if let Some(next) = current_next {
                path.push_front(next);
            }
            let first = *path.front().ok_or(CommandError::NoPath)?;
            let ticks = army_march_edge_ticks_for_player(state, player, from, first, &kinds)
                .ok_or(CommandError::NoPath)?;
            if let Some(a) = state.armies.get_mut(&army) {
                a.stance = ArmyStance::Normal;
                a.paused = false;
                a.attack_target = Some(target);
                a.air_mission = None;
                a.bombard_target = None;
            }
            let movement =
                if let Some(current) = current_movement.filter(|_| current_next.is_some()) {
                    Movement {
                        path,
                        ticks_left: current.ticks_left,
                        ticks_total: current.ticks_total,
                        retreating: false,
                        stop: None,
                        direct_km: None,
                    }
                } else {
                    Movement::new(path, ticks, false)
                };
            set_army_movement(state, army, Some(movement));
            Ok(())
        }
        Command::FortifyArmy { army } => {
            {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                if a.air_mission.is_some() {
                    return Err(CommandError::InvalidTarget);
                }
                if state.provinces.get(&a.location).is_some_and(|p| p.is_sea) {
                    return Err(CommandError::InvalidTarget);
                }
            }
            if let Some(a) = state.armies.get_mut(&army) {
                a.stance = ArmyStance::Fortified;
                a.paused = false;
                a.attack_target = None;
                a.air_mission = None;
                a.bombard_target = None;
            }
            set_army_movement(state, army, None);
            Ok(())
        }
        Command::SetArmyPaused { army, paused } => {
            let patrol_ticks = state.config.air_patrol_fuel_ticks.max(1);
            let a = state
                .armies
                .get_mut(&army)
                .ok_or(CommandError::UnknownArmy)?;
            if a.owner != player {
                return Err(CommandError::NotYourArmy);
            }
            if let Some(mission) = a.air_mission.as_mut() {
                // No ar, "pausar" significa manter uma órbita temporária sobre o
                // alvo; retomar encerra a órbita e inicia o retorno obrigatório.
                mission.kind = AirMissionKind::Patrol;
                mission.patrol_fuel_ticks = if paused { patrol_ticks } else { 0 };
                a.paused = false;
                return Ok(());
            }
            a.paused = paused;
            if paused {
                a.attack_target = None;
            }
            if !paused {
                if let Some(movement) = a.movement.as_mut() {
                    movement.stop = None;
                }
            }
            Ok(())
        }
        Command::SetArmyRouteStop {
            army,
            leg_index,
            progress_per_mille,
        } => {
            let a = state
                .armies
                .get_mut(&army)
                .ok_or(CommandError::UnknownArmy)?;
            if a.owner != player {
                return Err(CommandError::NotYourArmy);
            }
            if a.air_mission.is_some() {
                return Err(CommandError::InvalidTarget);
            }
            let movement = a.movement.as_mut().ok_or(CommandError::InvalidTarget)?;
            if leg_index >= movement.path.len() {
                return Err(CommandError::InvalidTarget);
            }
            let from = if leg_index == 0 {
                a.location
            } else {
                movement.path[leg_index - 1]
            };
            let to = movement.path[leg_index];
            let mut progress = progress_per_mille.min(1000);
            if leg_index == 0 {
                let current = (((movement.ticks_total.saturating_sub(movement.ticks_left)) as u64
                    * 1000)
                    / u64::from(movement.ticks_total.max(1))) as u16;
                progress = progress.max(current);
            }
            if progress >= 1000 - PROVINCE_SNAP_PER_MILLE {
                movement.path.truncate(leg_index + 1);
                movement.stop = None;
            } else {
                movement.stop = Some(MovementStop {
                    from,
                    to,
                    progress_per_mille: progress,
                });
            }
            a.paused = false;
            let movement = a.movement.clone();
            set_army_movement(state, army, movement);
            Ok(())
        }
        Command::Construct { province, kind } => {
            let stats = state.config.building(kind).clone();
            if let Some(ref tech_id) = stats.required_tech {
                let has_tech = state
                    .players
                    .get(&player)
                    .is_some_and(|pl| pl.researched_techs.contains(tech_id));
                if !has_tech {
                    return Err(CommandError::TechRequired);
                }
            }
            let prov = state
                .provinces
                .get(&province)
                .ok_or(CommandError::UnknownProvince)?;
            if prov.is_sea {
                return Err(CommandError::InvalidTarget);
            }
            if prov.owner != Some(player) {
                return Err(CommandError::NotYourProvince);
            }
            if kind == BuildingKind::Port && !state.is_coastal(province) {
                return Err(CommandError::CoastalRequired);
            }
            // Recusa se já existir com HP cheio ou já estiver em construção nessa província.
            if prov.buildings.get(&kind).is_some_and(|b| b.hp >= b.max_hp) {
                return Err(CommandError::BuildingAlreadyExists);
            }
            if state
                .constructions
                .iter()
                .any(|c| c.owner == player && c.province == province && c.kind == kind)
            {
                return Err(CommandError::BuildingAlreadyExists);
            }
            let pl = state
                .players
                .get_mut(&player)
                .ok_or(CommandError::UnknownPlayer)?;
            if !pl.resources.can_afford(&stats.cost) {
                return Err(CommandError::NotEnoughResources);
            }
            pl.resources.sub(&stats.cost);
            state.constructions.push(ConstructionOrder {
                owner: player,
                province,
                kind,
                ticks_left: stats.build_ticks.max(1),
            });
            Ok(())
        }
        Command::StartResearch { tech_id } => {
            let tech = state
                .config
                .tech(&tech_id)
                .cloned()
                .ok_or(CommandError::UnknownTech)?;
            let pl = state
                .players
                .get_mut(&player)
                .ok_or(CommandError::UnknownPlayer)?;
            if pl.researched_techs.contains(&tech_id) {
                return Err(CommandError::TechAlreadyResearched);
            }
            if pl.active_research.is_some() {
                return Err(CommandError::ResearchBusy);
            }
            for prereq in &tech.prerequisites {
                if !pl.researched_techs.contains(prereq) {
                    return Err(CommandError::MissingPrerequisite);
                }
            }
            if !pl.resources.can_afford(&tech.cost) {
                return Err(CommandError::NotEnoughResources);
            }
            pl.resources.sub(&tech.cost);
            let speed_pct = u64::from(if pl.research_speed_pct == 0 {
                100
            } else {
                pl.research_speed_pct.clamp(50, 250)
            });
            let ticks =
                ((u64::from(tech.research_ticks) * 100 + speed_pct / 2) / speed_pct).max(1) as u32;
            pl.active_research = Some(ResearchOrder {
                tech_id,
                ticks_left: ticks,
                ticks_total: ticks,
            });
            Ok(())
        }
        Command::SetAirPatrolRoute { army, points } => {
            let Some((&first, rest)) = points.split_first() else {
                return Err(CommandError::EmptySelection);
            };
            if points.len() > 17
                || points.iter().any(|point| {
                    !(-180_000_000..=180_000_000).contains(&point[0])
                        || !(-85_000_000..=85_000_000).contains(&point[1])
                })
            {
                return Err(CommandError::InvalidTarget);
            }
            apply(
                state,
                player,
                Command::FlyToPoint {
                    army,
                    point: first,
                    patrol: true,
                },
            )?;
            state.armies.get_mut(&army).unwrap().patrol_waypoints = rest.iter().copied().collect();
            Ok(())
        }
        order @ (Command::LaunchAirMission { .. } | Command::FlyToPoint { .. }) => {
            let (army, target, mission, point) = match order {
                Command::LaunchAirMission {
                    army,
                    target,
                    mission,
                } => (army, target, mission, None),
                Command::FlyToPoint {
                    army,
                    point,
                    patrol,
                } => {
                    if !(-180_000_000..=180_000_000).contains(&point[0])
                        || !(-85_000_000..=85_000_000).contains(&point[1])
                    {
                        return Err(CommandError::InvalidTarget);
                    }
                    let target = state
                        .config
                        .air_centers
                        .iter()
                        .filter(|(id, _)| state.provinces.contains_key(id) && !state.road_junctions.contains(id))
                        .min_by_key(|(_, center)| air_point_distance_km(**center, point))
                        .map(|(&id, _)| id)
                        .ok_or(CommandError::InvalidTarget)?;
                    (
                        army,
                        target,
                        if patrol {
                            AirMissionKind::Patrol
                        } else {
                            AirMissionKind::Recon
                        },
                        Some(point),
                    )
                }
                _ => unreachable!(),
            };
            if !state.provinces.contains_key(&target) {
                return Err(CommandError::UnknownProvince);
            }
            if mission == AirMissionKind::Strike && player_resource_is_empty(state, player, "metal")
            {
                return Err(CommandError::NotEnoughResources);
            }
            let (from, members, airborne) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                if a.refuel_ticks_left > 0 {
                    return Err(CommandError::AircraftRefueling);
                }
                let airborne = match &a.air_mission {
                    Some(active)
                        if active.sortie.is_some()
                            && matches!(
                                mission,
                                AirMissionKind::Recon
                                    | AirMissionKind::Patrol
                                    | AirMissionKind::Strike
                            ) =>
                    {
                        Some((
                            active.clone(),
                            air_current_point(state, a, active)
                                .ok_or(CommandError::InvalidTarget)?,
                        ))
                    }
                    Some(_) => return Err(CommandError::AircraftOnMission),
                    None => None,
                };
                let ks = army_unit_kinds(state, &a.units);
                if ks.is_empty() || !ks.iter().all(|&k| k == UnitKind::Aircraft) {
                    return Err(CommandError::AirUnitRequired);
                }
                (
                    airborne
                        .as_ref()
                        .map_or(a.location, |(active, _)| active.home_base),
                    a.units.clone(),
                    airborne,
                )
            };
            if from == target && point.is_none() && airborne.is_none() {
                return Err(CommandError::InvalidTarget);
            }
            let has_airbase = state
                .provinces
                .get(&from)
                .is_some_and(|p| p.has_operational_building(BuildingKind::Airbase));
            if !has_airbase && airborne.is_none() {
                return Err(CommandError::BuildingRequired);
            }
            if mission == AirMissionKind::Ferry {
                let dest_airbase = state.provinces.get(&target).is_some_and(|p| {
                    !p.is_sea
                        && p.owner.is_some_and(|o| state.are_allied(o, player))
                        && p.has_operational_building(BuildingKind::Airbase)
                });
                if !dest_airbase {
                    return Err(CommandError::BuildingRequired);
                }
            }
            let point = point.or_else(|| {
                (state.config.air_sortie_ticks > 0 && mission == AirMissionKind::Strike)
                    .then(|| state.config.air_centers.get(&target).copied())
                    .flatten()
            });
            let province_dist_km = if let Some(point) = point {
                let from_center = state
                    .config
                    .air_centers
                    .get(&from)
                    .ok_or(CommandError::InvalidTarget)?;
                air_point_distance_km(*from_center, point).max(1)
            } else {
                shortest_distance_km(&state.provinces, from, target).ok_or(CommandError::NoPath)?
            };
            let destination = point.or_else(|| state.config.air_centers.get(&target).copied());
            let dist_km = if let Some((_, current)) = airborne.as_ref() {
                air_point_distance_km(*current, destination.ok_or(CommandError::InvalidTarget)?)
                    .max(1)
            } else if mission == AirMissionKind::Strike && point.is_none() {
                visible_hostile_distance_km(state, player, from, target).unwrap_or(province_dist_km)
            } else {
                province_dist_km
            };
            let unit_attack_range = army_max_attack_range_km(state, &members);
            let range_distance = if airborne.is_some() {
                province_dist_km
            } else {
                dist_km
            };
            if mission != AirMissionKind::Ferry
                && range_distance > army_max_flight_range_km(state, &members)
            {
                return Err(CommandError::OutOfRange);
            }
            if mission == AirMissionKind::Strike && unit_attack_range == 0 {
                return Err(CommandError::OutOfRange);
            }
            if mission == AirMissionKind::Intercept
                && !has_detected_hostile_air_at(state, player, target)
            {
                return Err(CommandError::InvalidTarget);
            }
            // O voo é direto: a aeronave não percorre os nós da malha terrestre.
            let ticks = air_direct_ticks_for_km(state, player, dist_km, &members)
                .ok_or(CommandError::NoPath)?;
            let sortie_ticks = if matches!(
                mission,
                AirMissionKind::Recon | AirMissionKind::Patrol | AirMissionKind::Strike
            ) {
                state.config.air_sortie_ticks
            } else {
                0
            };
            let return_ticks = air_direct_ticks_for_km(state, player, province_dist_km, &members)
                .ok_or(CommandError::NoPath)?;
            let transit = ticks.saturating_add(return_ticks);
            let remaining = airborne
                .as_ref()
                .and_then(|(active, _)| active.sortie.as_ref())
                .map_or(sortie_ticks, |sortie| {
                    sortie.ticks.saturating_sub(
                        state
                            .tick
                            .saturating_sub(sortie.launched_at)
                            .min(u64::from(u32::MAX)) as u32,
                    )
                });
            if sortie_ticks > 0
                && (transit > remaining || (mission.loiters() && transit == remaining))
            {
                return Err(if airborne.is_some() {
                    CommandError::NotEnoughAviationFuel
                } else {
                    CommandError::OutOfRange
                });
            }
            let fuel_cost = air_mission_fuel_cost(state, &members, dist_km, mission, sortie_ticks);
            let sortie = airborne
                .as_ref()
                .and_then(|(active, _)| active.sortie.clone())
                .or_else(|| {
                    (sortie_ticks > 0).then_some(AirSortie {
                        launched_at: state.tick,
                        ticks: sortie_ticks,
                        reserved_liters: fuel_cost,
                    })
                });
            let pl = state
                .players
                .get_mut(&player)
                .ok_or(CommandError::NotEnoughResources)?;
            if airborne.is_none() {
                if pl.fuel_aviation < fuel_cost {
                    return Err(CommandError::NotEnoughAviationFuel);
                }
                pl.fuel_aviation -= fuel_cost;
            }
            if let Some(a) = state.armies.get_mut(&army) {
                a.stance = ArmyStance::Normal;
                a.paused = false;
                a.attack_target = None;
                a.bombard_target = None;
                a.home_base = Some(from);
                a.air_mission = Some(AirMission {
                    kind: mission,
                    home_base: from,
                    target,
                    returning: false,
                    point: if airborne.is_some() {
                        destination
                    } else {
                        point
                    },
                    sortie,
                    leg_origin: airborne.as_ref().map(|(_, current)| *current),
                    patrol_fuel_ticks: if mission.loiters() {
                        if sortie_ticks > 0 {
                            remaining - transit
                        } else {
                            state.config.air_patrol_fuel_ticks.max(1)
                        }
                    } else {
                        0
                    },
                    intercept_cooldown_ticks: 0,
                });
                a.repeat_air_strike_target = (mission == AirMissionKind::Strike).then_some(target);
                a.repeat_air_patrol_point = point.filter(|_| mission == AirMissionKind::Patrol);
                if mission != AirMissionKind::Patrol {
                    a.patrol_waypoints.clear();
                }
            }
            set_army_movement(
                state,
                army,
                Some(Movement::direct(
                    target,
                    ticks,
                    if airborne.is_some() {
                        dist_km
                    } else {
                        province_dist_km
                    },
                )),
            );
            Ok(())
        }
        Command::NavalBombard { army, target } => {
            if player_resource_is_empty(state, player, "metal") {
                return Err(CommandError::NotEnoughResources);
            }
            let (from, members) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                let ks = army_unit_kinds(state, &a.units);
                if !ks.contains(&UnitKind::Navy) {
                    return Err(CommandError::NavalUnitRequired);
                }
                (a.location, a.units.clone())
            };
            let sea_prov = state
                .provinces
                .get(&from)
                .ok_or(CommandError::UnknownProvince)?;
            if !sea_prov.is_sea {
                return Err(CommandError::NotInSeaZone);
            }
            let range = army_max_attack_range_km(state, &members);
            let distance =
                shortest_distance_km(&state.provinces, from, target).ok_or(CommandError::NoPath)?;
            if range == 0 || distance > range {
                return Err(CommandError::OutOfRange);
            }
            if !has_visible_hostile_at(state, player, target) {
                return Err(CommandError::InvalidTarget);
            }
            if let Some(a) = state.armies.get_mut(&army) {
                a.stance = ArmyStance::Normal;
                a.paused = false;
                a.attack_target = None;
                a.air_mission = None;
                a.bombard_target = Some(target);
            }
            set_army_movement(state, army, None);
            Ok(())
        }
        Command::DeploySpy {
            target_province,
            mission,
        } => {
            let (prov_name, prov_owner, has_radar) = {
                let p = state
                    .provinces
                    .get(&target_province)
                    .ok_or(CommandError::UnknownProvince)?;
                if p.is_sea || p.owner.is_some_and(|o| state.are_allied(o, player)) {
                    return Err(CommandError::InvalidTarget);
                }
                (
                    p.name.clone(),
                    p.owner,
                    p.has_operational_building(BuildingKind::RadarStation),
                )
            };
            let cost = state.config.spy_cost;
            {
                let pl = state
                    .players
                    .get_mut(&player)
                    .ok_or(CommandError::UnknownPlayer)?;
                if !pl.resources.can_afford(&cost) {
                    return Err(CommandError::NotEnoughResources);
                }
                pl.resources.sub(&cost);
            }
            let has_garrison = state
                .units
                .values()
                .any(|u| u.location == target_province && !state.are_allied(u.owner, player));
            let mut chance = state.config.spy_success_percent;
            if has_radar {
                chance = chance.saturating_sub(20);
            }
            if has_garrison {
                chance = chance.saturating_sub(15);
            }
            chance = chance.clamp(15, 95);
            let roll = (state.next_rand_u64() % 100) as u32;
            let succeeded = roll < chance;

            if succeeded {
                match mission {
                    SpyMission::Intel => {
                        let until = state.tick + state.config.spy_intel_duration_ticks as u64;
                        if let Some(pl) = state.players.get_mut(&player) {
                            pl.recon_reveals
                                .entry(target_province)
                                .and_modify(|t| *t = (*t).max(until))
                                .or_insert(until);
                        }
                        state.push_intel_report(
                            player,
                            target_province,
                            "Espionagem",
                            true,
                            format!("Inteligência obtida em {prov_name} (visível até T:{until})."),
                        );
                    }
                    SpyMission::Sabotage => {
                        let dmg = state.config.spy_sabotage_damage;
                        let m_drop = state.config.spy_morale_drop;
                        let mut damaged_name: Option<String> = None;
                        if let Some(p) = state.provinces.get_mut(&target_province) {
                            p.morale = p.morale.saturating_sub(m_drop);
                            if let Some((&bkind, binst)) = p.buildings.iter_mut().next() {
                                binst.hp -= dmg;
                                damaged_name = Some(format!("{bkind:?}"));
                            }
                            p.buildings.retain(|_, b| b.hp > 0);
                        }
                        let detail = match damaged_name {
                            Some(b) => format!(
                                "Sabotagem em {prov_name}: {b} danificada (-{dmg} HP) e moral -{m_drop}."
                            ),
                            None => format!("Sabotagem em {prov_name}: moral local -{m_drop}."),
                        };
                        state.push_intel_report(player, target_province, "Sabotagem", true, detail);
                        if let Some(owner) = prov_owner {
                            state.push_intel_report(
                                owner,
                                target_province,
                                "Alerta",
                                false,
                                format!("Sabotagem detectada em {prov_name}!"),
                            );
                        }
                    }
                }
            } else {
                state.push_intel_report(
                    player,
                    target_province,
                    "Espionagem",
                    false,
                    format!("Agente interceptado em {prov_name}."),
                );
                if let Some(owner) = prov_owner {
                    state.push_intel_report(
                        owner,
                        target_province,
                        "Contra-Inteligência",
                        true,
                        format!("Espião estrangeiro capturado em {prov_name}."),
                    );
                }
            }
            Ok(())
        }
        Command::LaunchTacticalMissile {
            from_province,
            target_province,
        } => {
            let has_tech = state
                .players
                .get(&player)
                .is_some_and(|pl| pl.researched_techs.contains("tactical_missiles"));
            if !has_tech {
                return Err(CommandError::TechRequired);
            }
            if from_province == target_province {
                return Err(CommandError::InvalidTarget);
            }
            let from_p = state
                .provinces
                .get(&from_province)
                .ok_or(CommandError::UnknownProvince)?;
            if from_p.owner != Some(player) {
                return Err(CommandError::NotYourProvince);
            }
            let can_launch = from_p.has_operational_building(BuildingKind::Factory)
                || from_p.has_operational_building(BuildingKind::Airbase);
            if !can_launch {
                return Err(CommandError::BuildingRequired);
            }
            let target_p = state
                .provinces
                .get(&target_province)
                .ok_or(CommandError::UnknownProvince)?;
            if target_p.is_sea || target_p.owner.is_some_and(|o| state.are_allied(o, player)) {
                return Err(CommandError::InvalidTarget);
            }
            let dist_km = shortest_distance_km(&state.provinces, from_province, target_province)
                .ok_or(CommandError::NoPath)?;
            if dist_km > state.config.missile_max_km {
                return Err(CommandError::OutOfRange);
            }
            let cost = state.config.missile_cost;
            {
                let pl = state
                    .players
                    .get_mut(&player)
                    .ok_or(CommandError::UnknownPlayer)?;
                if !pl.resources.can_afford(&cost) {
                    return Err(CommandError::NotEnoughResources);
                }
                pl.resources.sub(&cost);
            }
            let speed = state.config.missile_speed_km_per_hour.max(100) as u64;
            let scaled_km =
                (dist_km as u64).saturating_mul(state.config.travel_time_scale.max(1) as u64);
            let ticks = scaled_km.div_ceil(speed).clamp(1, u32::MAX as u64) as u32;
            let mid = state.next_missile_id.max(1);
            state.next_missile_id = mid + 1;
            state.missiles.push(MissileFlight {
                id: mid,
                owner: player,
                from: from_province,
                target: target_province,
                ticks_left: ticks,
                ticks_total: ticks,
                hp: state.config.missile_hp.max(1),
            });
            Ok(())
        }
        Command::ProposeAlliance { target } => {
            if target == player || !state.players.contains_key(&target) {
                return Err(CommandError::InvalidTarget);
            }
            if state.are_allied(player, target) {
                return Err(CommandError::AlreadyAllied);
            }
            if state.alliance_proposals.remove(&(target, player)) {
                state
                    .alliances
                    .insert(GameState::canonical_pair(player, target));
            } else {
                state.alliance_proposals.insert((player, target));
            }
            Ok(())
        }
        Command::AcceptAlliance { from } => {
            if from == player || !state.players.contains_key(&from) {
                return Err(CommandError::InvalidTarget);
            }
            if !state.alliance_proposals.remove(&(from, player)) {
                return Err(CommandError::NoPendingProposal);
            }
            state.alliance_proposals.remove(&(player, from));
            state
                .alliances
                .insert(GameState::canonical_pair(player, from));
            Ok(())
        }
        Command::BreakAlliance { target } => {
            if target == player || !state.players.contains_key(&target) {
                return Err(CommandError::InvalidTarget);
            }
            let pair = GameState::canonical_pair(player, target);
            let removed_ally = state.alliances.remove(&pair);
            let removed_prop = state.alliance_proposals.remove(&(player, target))
                || state.alliance_proposals.remove(&(target, player));
            if !removed_ally && !removed_prop {
                return Err(CommandError::NotAllied);
            }
            Ok(())
        }
        Command::SetRefining {
            auto_ground,
            auto_aviation,
            auto_byproducts,
            ground_rate_pct,
            aviation_rate_pct,
            byproducts_rate_pct,
        } => {
            let can_aviation = state.player_has_aviation_use(player);
            let can_byproducts = state.player_has_byproduct_use(player);
            let pl = state
                .players
                .get_mut(&player)
                .ok_or(CommandError::UnknownPlayer)?;
            let g_rate = ground_rate_pct
                .map(|v| v.min(100))
                .unwrap_or(if auto_ground { 100 } else { 0 });
            let a_rate = if can_aviation {
                aviation_rate_pct
                    .map(|v| v.min(100))
                    .unwrap_or(if auto_aviation { 100 } else { 0 })
            } else {
                0
            };
            let b_rate = if can_byproducts {
                byproducts_rate_pct
                    .map(|v| v.min(100))
                    .unwrap_or(if auto_byproducts { 100 } else { 0 })
            } else {
                0
            };
            pl.refining.auto_ground = auto_ground && g_rate > 0;
            pl.refining.auto_aviation = auto_aviation && can_aviation && a_rate > 0;
            pl.refining.auto_byproducts = auto_byproducts && can_byproducts && b_rate > 0;
            pl.refining.ground_rate_pct = if pl.refining.auto_ground { g_rate } else { 0 };
            pl.refining.aviation_rate_pct = if pl.refining.auto_aviation { a_rate } else { 0 };
            pl.refining.byproducts_rate_pct = if pl.refining.auto_byproducts {
                b_rate
            } else {
                0
            };
            Ok(())
        }
    }
}

/// Ticks necessários para uma unidade atravessar `from -> to` com bônus percentual de velocidade.
pub fn edge_ticks_with_bonus(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    kind: UnitKind,
    config: &GameConfig,
    speed_bonus_pct: u32,
) -> Option<u32> {
    edge_ticks_for_stats(
        provinces,
        from,
        to,
        kind,
        config.unit(kind),
        config,
        speed_bonus_pct,
    )
}

fn edge_ticks_for_stats(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    kind: UnitKind,
    stats: &crate::config::UnitStats,
    config: &GameConfig,
    speed_bonus_pct: u32,
) -> Option<u32> {
    let p = provinces.get(&from)?;
    let nb = p.neighbor(to)?;
    let dest_terrain = provinces
        .get(&to)
        .map(|dp| dp.terrain)
        .unwrap_or(Terrain::Plains);
    let eff_km = if kind == UnitKind::Aircraft || nb.sea {
        nb.km
    } else {
        let pct = config.terrain(dest_terrain).move_cost_percent.max(50);
        nb.km.saturating_mul(pct).div_ceil(100)
    };
    Some(stats.travel_ticks_scaled(eff_km, nb.sea, speed_bonus_pct, config.travel_time_scale))
}

/// Ticks necessários para uma unidade atravessar a aresta direta `from -> to`,
/// considerando distância, travessia marítima e terreno do destino (Aviação ignora terreno).
pub fn edge_ticks(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    kind: UnitKind,
    config: &GameConfig,
) -> Option<u32> {
    edge_ticks_with_bonus(provinces, from, to, kind, config, 0)
}

/// Ticks para um exército atravessar `from -> to`: sempre limitado pela unidade mais lenta.
pub fn army_edge_ticks(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    kinds: &[UnitKind],
    config: &GameConfig,
) -> Option<u32> {
    if kinds.contains(&UnitKind::Navy) && is_land_edge(provinces, from, to) {
        return None;
    }
    let mut slowest = 0u32;
    for &k in kinds {
        let t = edge_ticks(provinces, from, to, k, config)?;
        if t > slowest {
            slowest = t;
        }
    }
    (slowest > 0).then_some(slowest)
}

/// `true` quando `from -> to` liga duas províncias terrestres (estrada): navios não navegam por ela.
fn is_land_edge(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
) -> bool {
    let is_land = |pid| provinces.get(&pid).is_some_and(|p| !p.is_sea);
    is_land(from) && is_land(to)
}

/// Verifica se uma unidade naval pode entrar em `to` (zona marítima ou porto aliado/próprio).
fn naval_can_enter(state: &GameState, player: PlayerId, to: ProvinceId) -> bool {
    let Some(p) = state.provinces.get(&to) else {
        return false;
    };
    if p.is_sea {
        return true;
    }
    // Navios só podem atracar em províncias costeiras próprias/aliadas com Porto operacional.
    p.owner.is_some_and(|o| state.are_allied(player, o))
        && p.has_operational_building(BuildingKind::Port)
}

/// Menor distância geodésica em km no grafo entre `from` e `to` (usada para alcance aéreo e de mísseis).
pub fn shortest_distance_km(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
) -> Option<u32> {
    if from == to {
        return Some(0);
    }
    let max_id = provinces.keys().next_back().copied().unwrap_or(0) as usize;
    let from_idx = from as usize;
    let to_idx = to as usize;
    if from_idx > max_id || to_idx > max_id {
        return None;
    }
    let mut dist = vec![u32::MAX; max_id + 1];
    let mut heap: BinaryHeap<Reverse<(u32, ProvinceId)>> = BinaryHeap::new();
    dist[from_idx] = 0;
    heap.push(Reverse((0, from)));
    while let Some(Reverse((cost, cur))) = heap.pop() {
        if cur == to {
            return Some(cost);
        }
        if cost > dist[cur as usize] {
            continue;
        }
        let Some(p) = provinces.get(&cur) else {
            continue;
        };
        for nb in &p.neighbors {
            let nb_idx = nb.id as usize;
            if nb_idx > max_id {
                continue;
            }
            let next = cost.saturating_add(nb.km);
            if next < dist[nb_idx] {
                dist[nb_idx] = next;
                heap.push(Reverse((next, nb.id)));
            }
        }
    }
    None
}

/// Tempo do voo direto de um esquadrão, limitado pela aeronave mais lenta.
pub fn air_direct_ticks(
    state: &GameState,
    player: PlayerId,
    from: ProvinceId,
    to: ProvinceId,
    unit_ids: &[UnitId],
) -> Option<u32> {
    let km = shortest_distance_km(&state.provinces, from, to)?;
    unit_ids
        .iter()
        .filter_map(|id| state.units.get(id))
        .filter(|unit| unit.kind == UnitKind::Aircraft)
        .map(|unit| {
            state.stats_for_unit(unit).travel_ticks_scaled(
                km,
                false,
                state.tech_speed_bonus_percent(player, UnitKind::Aircraft),
                state.config.travel_time_scale,
            )
        })
        .max()
}

/// Duração de cada operação de embarque ou desembarque em ticks.
pub(crate) fn embark_ticks_for(state: &GameState) -> u32 {
    state.config.embark_ticks.max(1)
}

/// Ticks para um exército de `player` atravessar `from -> to`, aplicando bônus de velocidade pesquisados,
/// restrições de navegação naval e custo de embarque/desembarque anfíbio (`AmphibiousLink`).
pub fn army_edge_ticks_for_player(
    state: &GameState,
    player: PlayerId,
    from: ProvinceId,
    to: ProvinceId,
    kinds: &[UnitKind],
) -> Option<u32> {
    let ticks = army_march_edge_ticks_for_player(state, player, from, to, kinds)?;
    let has_land = kinds.iter().any(|k| k.domain() == UnitDomain::Land);
    if has_land && state.edge_type(from, to) == Some(EdgeType::AmphibiousLink) {
        Some(ticks.saturating_add(embark_ticks_for(state)))
    } else {
        Some(ticks)
    }
}

pub(crate) fn army_march_edge_ticks_for_player(
    state: &GameState,
    player: PlayerId,
    from: ProvinceId,
    to: ProvinceId,
    kinds: &[UnitKind],
) -> Option<u32> {
    let edge_type = state.edge_type(from, to)?;
    if kinds.contains(&UnitKind::Navy)
        && (edge_type == EdgeType::Road || !naval_can_enter(state, player, to))
    {
        return None;
    }
    let mut slowest = 0u32;
    for &k in kinds {
        let bonus = state.tech_speed_bonus_percent(player, k);
        let t = state
            .units
            .values()
            .filter(|unit| unit.owner == player && unit.location == from && unit.kind == k)
            .filter_map(|unit| {
                edge_ticks_for_stats(
                    &state.provinces,
                    from,
                    to,
                    k,
                    state.stats_for_unit(unit),
                    &state.config,
                    bonus,
                )
            })
            .max()
            .or_else(|| {
                edge_ticks_with_bonus(&state.provinces, from, to, k, &state.config, bonus)
            })?;
        if t > slowest {
            slowest = t;
        }
    }
    if slowest == 0 {
        return None;
    }
    Some(slowest)
}

/// Caminho mais rápido em ticks (Dijkstra determinístico) para uma unidade.
pub fn find_path(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    kind: UnitKind,
    config: &GameConfig,
) -> Option<VecDeque<ProvinceId>> {
    find_army_path(provinces, from, to, &[kind], config)
}

/// Caminho mais rápido em ticks (Dijkstra determinístico) para um exército de `player`.
pub fn find_army_path_for_player(
    state: &GameState,
    player: PlayerId,
    from: ProvinceId,
    to: ProvinceId,
    kinds: &[UnitKind],
) -> Option<VecDeque<ProvinceId>> {
    let water_cost_pct = land_water_cost_pct(kinds, &state.config);
    if from == to || kinds.is_empty() {
        return None;
    }
    let max_id = state.provinces.keys().next_back().copied().unwrap_or(0) as usize;
    let from_idx = from as usize;
    let to_idx = to as usize;
    if from_idx > max_id || to_idx > max_id {
        return None;
    }
    let mut dist = vec![u32::MAX; max_id + 1];
    let mut prev = vec![0 as ProvinceId; max_id + 1];
    let mut heap: BinaryHeap<Reverse<(u32, ProvinceId)>> = BinaryHeap::new();
    dist[from_idx] = 0;
    heap.push(Reverse((0, from)));

    while let Some(Reverse((cost, cur))) = heap.pop() {
        if cur == to {
            let mut path = VecDeque::new();
            let mut c = to;
            while c != from {
                path.push_front(c);
                c = prev[c as usize];
            }
            return Some(path);
        }
        if cost > dist[cur as usize] {
            continue;
        }
        let Some(p) = state.provinces.get(&cur) else {
            continue;
        };
        for nb in &p.neighbors {
            let nb_idx = nb.id as usize;
            if nb_idx > max_id {
                continue;
            }
            let Some(step) = army_edge_ticks_for_player(state, player, cur, nb.id, kinds) else {
                continue;
            };
            let step = route_step_cost(&state.provinces, cur, nb.id, step, water_cost_pct);
            let next_cost = cost.saturating_add(step);
            if next_cost < dist[nb_idx] {
                dist[nb_idx] = next_cost;
                prev[nb_idx] = cur;
                heap.push(Reverse((next_cost, nb.id)));
            }
        }
    }
    None
}

/// Caminho mais rápido em ticks (Dijkstra determinístico) para um exército.
pub fn find_army_path(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    kinds: &[UnitKind],
    config: &GameConfig,
) -> Option<VecDeque<ProvinceId>> {
    let water_cost_pct = land_water_cost_pct(kinds, config);
    if from == to || kinds.is_empty() {
        return None;
    }
    let max_id = provinces.keys().next_back().copied().unwrap_or(0) as usize;
    let from_idx = from as usize;
    let to_idx = to as usize;
    if from_idx > max_id || to_idx > max_id {
        return None;
    }
    let mut dist = vec![u32::MAX; max_id + 1];
    let mut prev = vec![0 as ProvinceId; max_id + 1];
    let mut heap: BinaryHeap<Reverse<(u32, ProvinceId)>> = BinaryHeap::new();
    dist[from_idx] = 0;
    heap.push(Reverse((0, from)));

    while let Some(Reverse((cost, cur))) = heap.pop() {
        if cur == to {
            let mut path = VecDeque::new();
            let mut c = to;
            while c != from {
                path.push_front(c);
                c = prev[c as usize];
            }
            return Some(path);
        }
        if cost > dist[cur as usize] {
            continue;
        }
        let Some(p) = provinces.get(&cur) else {
            continue;
        };
        for nb in &p.neighbors {
            let nb_idx = nb.id as usize;
            if nb_idx > max_id {
                continue;
            }
            let Some(step) = army_edge_ticks(provinces, cur, nb.id, kinds, config) else {
                continue;
            };
            if provinces
                .get(&nb.id)
                .is_some_and(|to| nb.uses_sea_without_zone(p.is_sea, to.is_sea))
            {
                continue;
            }
            let step = route_step_cost(provinces, cur, nb.id, step, water_cost_pct);
            let next_cost = cost.saturating_add(step);
            if next_cost < dist[nb_idx] {
                dist[nb_idx] = next_cost;
                prev[nb_idx] = cur;
                heap.push(Reverse((next_cost, nb.id)));
            }
        }
    }
    None
}

fn route_path_score(
    state: &GameState,
    player: PlayerId,
    mut from: ProvinceId,
    path: &VecDeque<ProvinceId>,
    kinds: &[UnitKind],
) -> Option<u64> {
    let water_cost = land_water_cost_pct(kinds, &state.config);
    path.iter().try_fold(0u64, |total, &to| {
        let ticks = army_edge_ticks_for_player(state, player, from, to, kinds)?;
        let cost = route_step_cost(&state.provinces, from, to, ticks, water_cost);
        from = to;
        Some(total + u64::from(cost))
    })
}

fn land_water_cost_pct(kinds: &[UnitKind], config: &GameConfig) -> u32 {
    if kinds.iter().all(|kind| kind.domain() == UnitDomain::Land) {
        config.land_route_water_cost_pct.max(100)
    } else {
        100
    }
}

fn route_step_cost(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    ticks: u32,
    water_cost_pct: u32,
) -> u32 {
    if water_cost_pct <= 100
        || ![from, to]
            .iter()
            .any(|id| provinces.get(id).is_some_and(|p| p.is_sea))
    {
        return ticks;
    }
    (u64::from(ticks) * u64::from(water_cost_pct))
        .div_ceil(100)
        .min(u64::from(u32::MAX)) as u32
}

pub(crate) fn air_current_point(
    state: &GameState,
    army: &Army,
    mission: &AirMission,
) -> Option<[i32; 2]> {
    let center = |id| state.config.air_centers.get(&id).copied();
    let target = mission.point.or_else(|| center(mission.target))?;
    let Some(movement) = army.movement.as_ref() else {
        if mission.kind.loiters() && !mission.returning {
            let radius = u32::from(state.config.unit(UnitKind::Tank).vision_range.max(1)) * 112;
            let envelope = state.config.air_intercept_radius_km;
            let mut distance = if envelope > 0 {
                radius.min(envelope)
            } else {
                radius
            };
            if let Some(base) = center(mission.home_base) {
                let range = army_max_flight_range_km(state, &army.units);
                distance = distance.min(range.saturating_sub(air_point_distance_km(base, target)));
            }
            let bearing = ((state.tick % 120) * 3 + u64::from(army.id) * 47) % 360;
            return Some(orbit_position(target, distance, bearing as u32));
        }
        return Some(target);
    };
    let base = center(mission.home_base)?;
    let (from, to) = if mission.returning {
        (target, base)
    } else {
        (mission.leg_origin.unwrap_or(base), target)
    };
    let fraction = f64::from(movement.ticks_total.saturating_sub(movement.ticks_left))
        / f64::from(movement.ticks_total.max(1));
    Some(interpolate_air_point(from, to, fraction))
}

pub(crate) fn interpolate_air_point(from: [i32; 2], to: [i32; 2], fraction: f64) -> [i32; 2] {
    let lon_diff = (to[0] - from[0] + 540_000_000).rem_euclid(360_000_000) - 180_000_000;
    let lon = (from[0] + (f64::from(lon_diff) * fraction).round() as i32 + 540_000_000)
        .rem_euclid(360_000_000)
        - 180_000_000;
    let lat = from[1] + (f64::from(to[1] - from[1]) * fraction).round() as i32;
    [lon, lat]
}

pub(crate) fn air_point_distance_km(from: [i32; 2], to: [i32; 2]) -> u32 {
    let radians = |n: i32| (f64::from(n) / 1_000_000.0).to_radians();
    let [lon1, lat1] = from.map(radians);
    let [lon2, lat2] = to.map(radians);
    let hav = ((lat2 - lat1) / 2.0).sin().powi(2)
        + lat1.cos() * lat2.cos() * ((lon2 - lon1) / 2.0).sin().powi(2);
    (12_742.0 * hav.clamp(0.0, 1.0).sqrt().asin()).ceil() as u32
}

fn orbit_position(center: [i32; 2], km: u32, bearing: u32) -> [i32; 2] {
    let [longitude, latitude] = center.map(|value| (f64::from(value) / 1e6).to_radians());
    let angle = f64::from(km) / 6371.0;
    let bearing = f64::from(bearing).to_radians();
    let lat = (latitude.sin() * angle.cos() + latitude.cos() * angle.sin() * bearing.cos()).asin();
    let lon = longitude
        + (bearing.sin() * angle.sin() * latitude.cos())
            .atan2(angle.cos() - latitude.sin() * lat.sin());
    [
        (((lon.to_degrees() + 180.0).rem_euclid(360.0) - 180.0) * 1e6).round() as i32,
        (lat.to_degrees() * 1e6).round() as i32,
    ]
}
