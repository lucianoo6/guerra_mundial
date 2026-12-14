use super::*;

pub(super) fn launch_from_army(
    state: &mut GameState,
    player: PlayerId,
    army_id: ArmyId,
    target: ProvinceId,
) -> Result<(), CommandError> {
    let origin = launcher_position(state, player, army_id)?;
    let from = state.armies[&army_id].location;
    launch(state, player, from, target, Some(origin))
}

fn launcher_position(
    state: &GameState,
    player: PlayerId,
    army_id: ArmyId,
) -> Result<[i32; 2], CommandError> {
    let army = state
        .armies
        .get(&army_id)
        .ok_or(CommandError::UnknownArmy)?;
    if army.owner != player {
        return Err(CommandError::NotYourArmy);
    }
    if !army.units.iter().any(|id| {
        state
            .units
            .get(id)
            .is_some_and(|unit| unit.hp > 0 && state.stats_for_unit(unit).can_launch_missile)
    }) || army.amphibious != AmphibiousState::OnLand
    {
        return Err(CommandError::InvalidTarget);
    }
    if let Some(mission) = &army.air_mission {
        air_current_point(state, army, mission)
    } else {
        if army
            .movement
            .as_ref()
            .is_some_and(Movement::is_between_nodes)
            || army.units.iter().any(|id| {
                state
                    .units
                    .get(id)
                    .is_some_and(|unit| unit.kind == UnitKind::Aircraft)
            })
        {
            return Err(CommandError::InvalidTarget);
        }
        state.config.air_centers.get(&army.location).copied()
    }
    .ok_or(CommandError::InvalidTarget)
}

pub(super) fn guide(
    state: &mut GameState,
    player: PlayerId,
    army: ArmyId,
    target_army: ArmyId,
) -> Result<(), CommandError> {
    let origin = launcher_position(state, player, army)?;
    let view = state.visible_for(player);
    let target = view
        .armies
        .get(&target_army)
        .filter(|a| !state.are_allied(player, a.owner))
        .ok_or(CommandError::InvalidTarget)?;
    let position = crate::view::radar_position(
        &state.config.air_centers,
        target.location,
        target.movement.as_ref(),
    )
    .ok_or(CommandError::InvalidTarget)?;
    let from = state.armies[&army].location;
    launch_missile(
        state,
        player,
        from,
        target.location,
        Some(origin),
        Some((target_army, position)),
    )
}

pub(super) fn launch(
    state: &mut GameState,
    player: PlayerId,
    from_province: ProvinceId,
    target_province: ProvinceId,
    origin: Option<[i32; 2]>,
) -> Result<(), CommandError> {
    launch_missile(state, player, from_province, target_province, origin, None)
}

fn launch_missile(
    state: &mut GameState,
    player: PlayerId,
    from_province: ProvinceId,
    target_province: ProvinceId,
    origin: Option<[i32; 2]>,
    guided: Option<(ArmyId, [i32; 2])>,
) -> Result<(), CommandError> {
    let ordnance = state.config.ordnance.as_ref();
    let research = ordnance.map_or("tactical_missiles", |config| {
        config.missile_research.as_str()
    });
    let has_tech = state
        .players
        .get(&player)
        .is_some_and(|pl| pl.researched_techs.contains(research));
    if !has_tech {
        return Err(CommandError::TechRequired);
    }
    if origin.is_none() && from_province == target_province {
        return Err(CommandError::InvalidTarget);
    }
    if origin.is_none() {
        let from = state
            .provinces
            .get(&from_province)
            .ok_or(CommandError::UnknownProvince)?;
        if from.owner != Some(player) {
            return Err(CommandError::NotYourProvince);
        }
        if !from.has_operational_building(BuildingKind::Factory)
            && !from.has_operational_building(BuildingKind::Airbase)
        {
            return Err(CommandError::BuildingRequired);
        }
    }
    let target_p = state
        .provinces
        .get(&target_province)
        .ok_or(CommandError::UnknownProvince)?;
    if guided.is_none()
        && (target_p.is_sea || target_p.owner.is_some_and(|o| state.are_allied(o, player)))
    {
        return Err(CommandError::InvalidTarget);
    }
    let dist_km = if let (Some(point), Some((_, target))) = (origin, guided) {
        air_point_distance_km(point, target)
    } else if let Some(point) = origin {
        let target = state
            .config
            .air_centers
            .get(&target_province)
            .ok_or(CommandError::InvalidTarget)?;
        air_point_distance_km(point, *target)
    } else {
        shortest_distance_km(&state.provinces, from_province, target_province)
            .ok_or(CommandError::NoPath)?
    };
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
        if ordnance.is_some() {
            pl.ordnance.missiles = pl
                .ordnance
                .missiles
                .checked_sub(1)
                .ok_or(CommandError::NotEnoughOrdnance)?;
        }
        pl.resources.sub(&cost);
    }
    let speed = state.config.missile_speed_km_per_hour.max(100) as u64;
    let scaled_km = (dist_km as u64).saturating_mul(state.config.travel_time_scale.max(1) as u64);
    let ticks = scaled_km.div_ceil(speed).clamp(1, u32::MAX as u64) as u32;
    let mid = state.next_missile_id.max(1);
    state.next_missile_id = mid + 1;
    state.missiles.push(MissileFlight {
        id: mid,
        owner: player,
        from: from_province,
        launch_position: origin,
        target: target_province,
        target_army: guided.map(|(id, _)| id),
        target_position: guided.map(|(_, point)| point),
        ticks_left: ticks,
        ticks_total: ticks,
        hp: state.config.missile_hp.max(1),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disparo_movel_exige_habilitacao_e_consumo_uma_vez() {
        let mut state = GameState::demo();
        state.config.air_centers.insert(1, [0, 0]);
        state.config.air_centers.insert(2, [100_000, 0]);
        state.provinces.get_mut(&2).unwrap().owner = Some(2);
        let player = state.players.get_mut(&1).unwrap();
        let research = state
            .config
            .ordnance
            .as_ref()
            .map_or("tactical_missiles", |config| &config.missile_research);
        player.researched_techs.insert(research.into());
        player.resources = state.config.missile_cost;
        player.ordnance.missiles = 1;
        let army = state.spawn_army_for_unit(Unit {
            id: 800,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let order = Command::LaunchUnitMissile {
            army,
            target_province: 2,
        };
        assert_eq!(
            apply(&mut state, 1, order.clone()),
            Err(CommandError::InvalidTarget)
        );
        state
            .config
            .units
            .get_mut(&UnitKind::Tank)
            .unwrap()
            .can_launch_missile = true;
        assert_eq!(
            apply(&mut state, 2, order.clone()),
            Err(CommandError::NotYourArmy)
        );
        apply(&mut state, 1, order.clone()).unwrap();
        assert_eq!(state.missiles[0].launch_position, Some([0, 0]));
        assert_eq!(
            apply(&mut state, 1, order),
            Err(CommandError::NotEnoughResources)
        );
        assert_eq!(state.missiles.len(), 1);
    }
    #[test]
    fn aeronave_dispara_da_posicao_de_voo() {
        let mut state = GameState::demo();
        state.config.air_centers.insert(1, [0, 0]);
        state.config.air_centers.insert(2, [100_000, 0]);
        state.provinces.get_mut(&2).unwrap().owner = Some(2);
        state
            .config
            .units
            .get_mut(&UnitKind::Aircraft)
            .unwrap()
            .can_launch_missile = true;
        let player = state.players.get_mut(&1).unwrap();
        let research = state
            .config
            .ordnance
            .as_ref()
            .map_or("tactical_missiles", |config| &config.missile_research);
        player.researched_techs.insert(research.into());
        player.resources = state.config.missile_cost;
        player.ordnance.missiles = 1;
        let army = state.spawn_army_for_unit(Unit {
            id: 801,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let order = Command::LaunchUnitMissile {
            army,
            target_province: 2,
        };
        assert_eq!(
            apply(&mut state, 1, order.clone()),
            Err(CommandError::InvalidTarget)
        );
        state.armies.get_mut(&army).unwrap().air_mission = Some(AirMission {
            kind: AirMissionKind::Recon,
            home_base: 1,
            target: 2,
            point: Some([75_000, 0]),
            sortie: None,
            leg_origin: None,
            returning: false,
            patrol_fuel_ticks: 0,
            intercept_cooldown_ticks: 0,
        });
        apply(&mut state, 1, order).unwrap();
        assert_eq!(state.missiles[0].launch_position, Some([75_000, 0]));
    }
}
