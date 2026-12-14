use super::*;

pub(in crate::engine) fn refresh_targets(state: &GameState, missiles: &mut [MissileFlight]) {
    let mut views = BTreeMap::new();
    for missile in missiles {
        let Some(target) = missile.target_army else {
            continue;
        };
        let visible = views
            .entry(missile.owner)
            .or_insert_with(|| state.visible_for(missile.owner));
        let seen = visible
            .armies
            .get(&target)
            .filter(|army| !state.are_allied(missile.owner, army.owner));
        if let Some((province, point)) = seen.and_then(|army| {
            let actual = state.armies.get(&target)?;
            let point = army_position(state, actual)?;
            missile
                .launch_position
                .is_none_or(|origin| {
                    crate::commands::air_point_distance_km(origin, point)
                        <= state.config.missile_max_km
                })
                .then_some((army.location, point))
        }) {
            missile.target = province;
            missile.target_position = Some(point);
        } else {
            // Perdeu a trava. O foguete continua rumo ao ponto já registrado.
            missile.target_army = None;
        }
    }
}

fn army_position(state: &GameState, army: &Army) -> Option<[i32; 2]> {
    army.air_mission
        .as_ref()
        .and_then(|flight| crate::commands::air_current_point(state, army, flight))
        .or_else(|| {
            crate::view::radar_position(
                &state.config.air_centers,
                army.location,
                army.movement.as_ref(),
            )
        })
}

pub(in crate::engine) fn impact(state: &mut GameState, missile: &MissileFlight, center: [i32; 2]) {
    let radius = state.config.missile_blast_radius_km;
    let targets: Vec<_> = state
        .armies
        .values()
        .filter(|army| !state.are_allied(missile.owner, army.owner))
        .filter(|army| {
            army_position(state, army).is_some_and(|point| {
                crate::commands::air_point_distance_km(center, point) <= radius
            })
        })
        .flat_map(|army| army.units.iter().map(|&id| (id, army.location)))
        .collect();
    for (unit, province) in targets {
        apply_combat_damage(
            state,
            unit,
            state.config.missile_unit_damage,
            province,
            [(missile.owner, None)],
        );
    }
    prune_dead_units_and_empty_armies(state);
}
