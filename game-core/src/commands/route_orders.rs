use super::*;

const MAX_ROUTE_WAYPOINTS: usize = 32;
const MAX_ROUTE_LEGS: usize = 128;

pub(super) fn move_army_route(
    state: &mut GameState,
    player: PlayerId,
    army: ArmyId,
    waypoints: Vec<ProvinceId>,
) -> Result<(), CommandError> {
    if waypoints.is_empty() {
        return Err(CommandError::EmptySelection);
    }
    if waypoints.len() > MAX_ROUTE_WAYPOINTS {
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
                target,
                mission: AirMissionKind::Ferry,
            },
        );
    }
    let full_path = expand_route(state, player, from, current_next, waypoints, &kinds)?;
    let first = *full_path.front().ok_or(CommandError::NoPath)?;
    let ticks = army_march_edge_ticks_for_player(state, player, from, first, &kinds)
        .ok_or(CommandError::NoPath)?;
    if let Some(a) = state.armies.get_mut(&army) {
        a.stance = ArmyStance::Normal;
        a.paused = false;
        a.attack_target = None;
        a.bombard_target = None;
    }
    let movement = if let Some(current) = current_movement.filter(|_| current_next.is_some()) {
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

fn expand_route(
    state: &GameState,
    player: PlayerId,
    from: ProvinceId,
    current_next: Option<ProvinceId>,
    waypoints: Vec<ProvinceId>,
    kinds: &[UnitKind],
) -> Result<VecDeque<ProvinceId>, CommandError> {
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
        let seg = find_army_path_for_player(state, player, cursor, wp, kinds)
            .ok_or(CommandError::NoPath)?;
        for step in seg {
            if full_path.len() >= MAX_ROUTE_LEGS {
                return Err(CommandError::NoPath);
            }
            full_path.push_back(step);
        }
        cursor = wp;
    }
    Ok(full_path)
}

pub(super) fn edit_army_route(
    state: &mut GameState,
    player: PlayerId,
    army: ArmyId,
    from: ProvinceId,
    expected_path: Vec<ProvinceId>,
    waypoints: Vec<ProvinceId>,
) -> Result<(), CommandError> {
    if waypoints.is_empty() || waypoints.len() > MAX_ROUTE_LEGS {
        return Err(CommandError::NoPath);
    }
    let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
    if a.owner != player {
        return Err(CommandError::NotYourArmy);
    }
    let movement = a.movement.as_ref().ok_or(CommandError::InvalidTarget)?;
    let kinds = army_unit_kinds(state, &a.units);
    if from != a.location
        || !movement.path.iter().copied().eq(expected_path)
        || movement.path.back() != waypoints.last()
        || movement.retreating
        || movement.stop.is_some()
        || movement.direct_km.is_some()
        || a.air_mission.is_some()
        || army_is_in_combat(state, a)
        || kinds.is_empty()
        || kinds.contains(&UnitKind::Aircraft)
    {
        return Err(CommandError::InvalidTarget);
    }
    let mut edited = movement.clone();
    edited.path = expand_route(
        state,
        player,
        from,
        movement.path.front().copied(),
        waypoints,
        &kinds,
    )?;
    if std::iter::once(&from)
        .chain(movement.path.iter())
        .chain(edited.path.iter())
        .any(|id| state.provinces.get(id).is_none_or(|p| p.is_sea))
    {
        return Err(CommandError::InvalidTarget);
    }
    set_army_movement(state, army, Some(edited));
    Ok(())
}
