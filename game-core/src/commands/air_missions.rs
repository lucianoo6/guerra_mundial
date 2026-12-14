use super::*;

struct FlightPlan {
    army: ArmyId,
    flight: AirMission,
    movement: Movement,
    fuel: i64,
    bombs: u32,
    repeat_patrol: Option<[i32; 2]>,
}

pub(crate) fn planned_fuel(
    state: &GameState,
    player: PlayerId,
    order: &Command,
) -> Result<i64, CommandError> {
    Ok(plan(state, player, order.clone())?.fuel)
}

pub(super) fn launch(
    state: &mut GameState,
    player: PlayerId,
    order: Command,
) -> Result<(), CommandError> {
    let FlightPlan {
        army,
        flight,
        movement,
        fuel,
        bombs,
        repeat_patrol,
    } = plan(state, player, order)?;
    let pl = state
        .players
        .get_mut(&player)
        .ok_or(CommandError::NotEnoughResources)?;
    pl.fuel_aviation -= fuel;
    pl.ordnance.bombs -= bombs;
    if let Some(report) = state.boss_air_feedback(player) {
        report.fuel_reserved_liters = report.fuel_reserved_liters.saturating_add(fuel);
    }
    if let Some(a) = state.armies.get_mut(&army) {
        a.stance = ArmyStance::Normal;
        a.paused = false;
        a.attack_target = None;
        a.bombard_target = None;
        a.home_base = Some(flight.home_base);
        a.repeat_air_strike_target =
            (flight.kind == AirMissionKind::Strike).then_some(flight.target);
        a.repeat_air_patrol_point = repeat_patrol;
        if flight.kind != AirMissionKind::Patrol {
            a.patrol_waypoints.clear();
        }
        a.air_mission = Some(flight);
    }
    set_army_movement(state, army, Some(movement));
    Ok(())
}

fn plan(state: &GameState, player: PlayerId, order: Command) -> Result<FlightPlan, CommandError> {
    let free_mission = match &order {
        Command::BombardPoint { .. } => AirMissionKind::Bombard,
        Command::FlyToPoint { patrol: true, .. } => AirMissionKind::Patrol,
        _ => AirMissionKind::Recon,
    };
    let (army, target, mission, point) = match order {
        Command::LaunchAirMission {
            army,
            target,
            mission,
        } => (army, target, mission, None),
        Command::FlyToPoint { army, point, .. } | Command::BombardPoint { army, point } => {
            if !(-180_000_000..=180_000_000).contains(&point[0])
                || !(-85_000_000..=85_000_000).contains(&point[1])
            {
                return Err(CommandError::InvalidTarget);
            }
            let target = state
                .config
                .air_centers
                .iter()
                .filter(|(id, _)| {
                    state.provinces.contains_key(id) && !state.road_junctions.contains(id)
                })
                .min_by_key(|(_, center)| air_point_distance_km(**center, point))
                .map(|(&id, _)| id)
                .ok_or(CommandError::InvalidTarget)?;
            (army, target, free_mission, Some(point))
        }
        _ => return Err(CommandError::InvalidTarget),
    };
    if mission == AirMissionKind::Strike && state.config.ordnance.is_some() {
        return Err(CommandError::BombardmentUnavailable);
    }
    if !state.provinces.contains_key(&target) {
        return Err(CommandError::UnknownProvince);
    }
    if mission == AirMissionKind::Strike && player_resource_is_empty(state, player, "metal") {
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
                        AirMissionKind::Recon | AirMissionKind::Patrol | AirMissionKind::Strike
                    ) =>
            {
                Some((
                    active.clone(),
                    air_current_point(state, a, active).ok_or(CommandError::InvalidTarget)?,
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
    let bombs = if mission == AirMissionKind::Bombard {
        required_bombs(state, player, &members)?
    } else {
        0
    };
    if from == target && point.is_none() && airborne.is_none() {
        return Err(CommandError::InvalidTarget);
    }
    let has_airbase = state.provinces.get(&from).is_some_and(|p| {
        p.has_operational_building(BuildingKind::Airbase)
            && (mission != AirMissionKind::Bombard
                || p.owner.is_some_and(|owner| state.are_allied(owner, player)))
    });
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
    if mission == AirMissionKind::Bombard && point.is_none() {
        return Err(CommandError::InvalidTarget);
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
        air_point_distance_km(*current, destination.ok_or(CommandError::InvalidTarget)?).max(1)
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
    if mission == AirMissionKind::Intercept && !has_detected_hostile_air_at(state, player, target) {
        return Err(CommandError::InvalidTarget);
    }
    // O voo é direto: a aeronave não percorre os nós da malha terrestre.
    let ticks =
        air_direct_ticks_for_km(state, player, dist_km, &members).ok_or(CommandError::NoPath)?;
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
    if sortie_ticks > 0 && (transit > remaining || (mission.loiters() && transit == remaining)) {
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
        .get(&player)
        .ok_or(CommandError::NotEnoughResources)?;
    let fuel = if airborne.is_some() { 0 } else { fuel_cost };
    if airborne.is_none() && pl.fuel_aviation < fuel {
        return Err(CommandError::NotEnoughAviationFuel);
    }
    Ok(FlightPlan {
        army,
        flight: AirMission {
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
        },
        movement: Movement::direct(
            target,
            ticks,
            if airborne.is_some() {
                dist_km
            } else {
                province_dist_km
            },
        ),
        fuel,
        bombs,
        repeat_patrol: point.filter(|_| mission == AirMissionKind::Patrol),
    })
}

fn required_bombs(
    state: &GameState,
    player: PlayerId,
    units: &[UnitId],
) -> Result<u32, CommandError> {
    let config = state
        .config
        .ordnance
        .as_ref()
        .ok_or(CommandError::BombardmentUnavailable)?;
    let player = state
        .players
        .get(&player)
        .ok_or(CommandError::UnknownPlayer)?;
    if !player.researched_techs.contains(&config.bomb_research) {
        return Err(CommandError::TechRequired);
    }
    if units.iter().any(|id| {
        state.units.get(id).is_none_or(|unit| {
            state
                .stats_for_unit(unit)
                .bombing_radius_km
                .unwrap_or_default()
                == 0
        })
    }) {
        return Err(CommandError::BombardmentUnavailable);
    }
    let bombs = u32::try_from(units.len()).map_err(|_| CommandError::NotEnoughOrdnance)?;
    if player.ordnance.bombs < bombs {
        return Err(CommandError::NotEnoughOrdnance);
    }
    Ok(bombs)
}
