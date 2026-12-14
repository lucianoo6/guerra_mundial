use super::*;
use crate::commands::{air_missions::planned_fuel, air_point_distance_km};

pub(super) fn order(
    state: &GameState,
    army: &Army,
    frontier: &BTreeSet<ProvinceId>,
    fuel_available: i64,
) -> Option<(Command, i64)> {
    if army.refuel_ticks_left > 0 || army.repeat_air_patrol_point.is_some() {
        return None;
    }
    let home = state.provinces.get(&army.location)?;
    if !is_friendly_airbase(state, army.owner, home) {
        return None;
    }
    let origin = *state.config.air_centers.get(&home.id)?;
    let affordable = |order| {
        let fuel = planned_fuel(state, army.owner, &order).ok()?;
        (fuel <= fuel_available).then_some((order, fuel))
    };

    // Transfere para uma base da frente somente quando há uma base operacional no destino.
    if !frontier.contains(&home.id) {
        let mut bases: Vec<_> = frontier
            .iter()
            .filter_map(|id| {
                let p = state.provinces.get(id)?;
                let point = state.config.air_centers.get(id)?;
                is_friendly_airbase(state, army.owner, p)
                    .then_some((air_point_distance_km(origin, *point), *id))
            })
            .collect();
        bases.sort_unstable();
        for (_, target) in bases {
            if let Some(order) = affordable(Command::LaunchAirMission {
                army: army.id,
                target,
                mission: AirMissionKind::Ferry,
            }) {
                return Some(order);
            }
        }
    }

    // A patrulha não exige pista no alvo. A validação oficial confere autonomia,
    // tempo para ida e retorno, combustível e o estado da aeronave.
    let candidates = home.neighbors.iter().filter_map(|neighbor| {
        let p = state.provinces.get(&neighbor.id)?;
        (!p.is_sea && !state.road_junctions.contains(&p.id)).then_some(p)
    });
    let mut points: Vec<_> = candidates
        .filter_map(|p| {
            let point = state.config.air_centers.get(&p.id)?;
            let hostile = p
                .owner
                .is_some_and(|owner| !state.are_allied(owner, army.owner));
            Some((
                !hostile,
                !frontier.contains(&p.id),
                air_point_distance_km(origin, *point),
                p.id,
                *point,
            ))
        })
        .collect();
    points.sort_unstable();
    points
        .into_iter()
        .map(|(_, _, _, _, point)| point)
        .chain(std::iter::once(origin))
        .find_map(|point| {
            affordable(Command::FlyToPoint {
                army: army.id,
                point,
                patrol: true,
            })
        })
}

/// O reconhecimento acompanha os corredores de avanço e evita repetir o último sobrevoo.
pub(super) fn reconnaissance_order(
    state: &GameState,
    army: &Army,
    frontier: &BTreeSet<ProvinceId>,
    visible_provinces: &BTreeMap<ProvinceId, crate::view::ProvinceView>,
    fuel_available: i64,
) -> Option<(Command, i64)> {
    if army.refuel_ticks_left > 0 {
        return None;
    }
    let home = state.provinces.get(&army.location)?;
    let origin = *state.config.air_centers.get(&home.id)?;
    let player = state.players.get(&army.owner)?;
    let mut corridors = frontier.clone();
    corridors.extend(
        state
            .armies
            .values()
            .filter(|a| a.owner == army.owner && a.id != army.id)
            .filter(|a| {
                a.units.iter().any(|id| {
                    state
                        .units
                        .get(id)
                        .is_some_and(|u| u.kind == UnitKind::Infantry)
                })
            })
            .filter_map(|a| a.movement.as_ref()?.path.back().copied()),
    );
    let recent: BTreeMap<_, _> = player
        .intel_reports
        .iter()
        .filter(|report| report.category == "Reconhecimento Aéreo")
        .map(|report| (report.province, report.tick))
        .collect();
    let mut targets = BTreeSet::new();
    for site in corridors {
        let Some(province) = state.provinces.get(&site) else {
            continue;
        };
        for id in std::iter::once(site).chain(province.neighbors.iter().map(|n| n.id)) {
            let Some(p) = visible_provinces.get(&id) else {
                continue;
            };
            if p.is_sea || state.road_junctions.contains(&id) || id == home.id {
                continue;
            }
            let Some(&point) = state.config.air_centers.get(&id) else {
                continue;
            };
            targets.insert((
                p.owner
                    .is_some_and(|owner| state.are_allied(army.owner, owner)),
                state
                    .air_feedback
                    .get(&army.owner)
                    .and_then(|report| report.losses_by_target.get(&id))
                    .copied()
                    .unwrap_or(0),
                recent.get(&id).copied(),
                p.visible,
                air_point_distance_km(origin, point),
                id,
            ));
        }
    }
    targets.into_iter().find_map(|(_, _, _, _, _, target)| {
        let order = Command::FlyToPoint {
            army: army.id,
            point: *state.config.air_centers.get(&target)?,
            patrol: false,
        };
        let fuel = planned_fuel(state, army.owner, &order).ok()?;
        (fuel <= fuel_available).then_some((order, fuel))
    })
}

/// O chefe considera alvos identificados e usa as mesmas validações do jogador.
pub(super) fn combat_order(
    state: &GameState,
    army: &Army,
    visible: &BTreeMap<UnitId, Unit>,
    fuel_available: i64,
    bombs: u32,
) -> Option<(Command, i64)> {
    if army.refuel_ticks_left > 0 {
        return None;
    }
    let origin = *state.config.air_centers.get(&army.location)?;
    if !is_friendly_airbase(state, army.owner, state.provinces.get(&army.location)?) {
        return None;
    }
    let can_bomb = army.units.len() <= bombs as usize
        && army.units.iter().all(|id| {
            state
                .units
                .get(id)
                .is_some_and(|unit| state.stats_for_unit(unit).bombing_radius_km.unwrap_or(0) > 0)
        });
    let can_intercept = army.units.iter().any(|id| {
        state.units.get(id).is_some_and(|unit| {
            let stats = state.stats_for_unit(unit);
            !stats.low_flight && stats.bonus_against(UnitKind::Aircraft) >= 100 && stats.attack > 0
        })
    });
    if !can_bomb && !can_intercept {
        return None;
    }

    let targets: BTreeSet<_> = visible
        .values()
        .filter(|unit| unit.hp > 0 && !state.are_allied(army.owner, unit.owner))
        .filter_map(|unit| {
            let point = *state.config.air_centers.get(&unit.location)?;
            let airborne = unit.kind == UnitKind::Aircraft && !state.aircraft_is_grounded(unit);
            if (airborne && !can_intercept)
                || (!airborne && !can_bomb)
                || (!airborne && unit.movement.is_some())
            {
                return None;
            }
            Some((
                !airborne,
                air_point_distance_km(origin, point),
                unit.location,
                point,
            ))
        })
        .collect();
    for (surface, _, target, point) in targets {
        let order = if surface {
            Command::BombardPoint {
                army: army.id,
                point,
            }
        } else {
            Command::LaunchAirMission {
                army: army.id,
                target,
                mission: AirMissionKind::Intercept,
            }
        };
        if let Ok(fuel) = planned_fuel(state, army.owner, &order) {
            if fuel <= fuel_available {
                return Some((order, fuel));
            }
        }
    }
    None
}

fn is_friendly_airbase(state: &GameState, player: PlayerId, province: &Province) -> bool {
    !province.is_sea
        && province
            .owner
            .is_some_and(|owner| state.are_allied(owner, player))
        && province.has_operational_building(BuildingKind::Airbase)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::apply;

    #[test]
    fn bot_patrulha_dentro_do_alcance_e_respeita_combustivel_e_pista() {
        let mut state = GameState::demo();
        state.config.air_centers = BTreeMap::from([(1, [0, 0]), (2, [1_000_000, 0])]);
        let aircraft = state.config.units.get_mut(&UnitKind::Aircraft).unwrap();
        aircraft.flight_range_km = 25;
        aircraft.fuel_liters_per_km = 1;
        aircraft.fuel_milliliters_per_km = Some(1000);
        let home = state.provinces.get_mut(&1).unwrap();
        home.buildings.insert(
            BuildingKind::Airbase,
            BuildingInstance {
                kind: BuildingKind::Airbase,
                hp: 100,
                max_hp: 100,
            },
        );
        let id = state.spawn_army_for_unit(Unit {
            id: 991,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let frontier = BTreeSet::from([1]);
        state.players.get_mut(&1).unwrap().fuel_aviation = 0;
        assert!(order(&state, &state.armies[&id], &frontier, 0).is_none());
        state.players.get_mut(&1).unwrap().fuel_aviation = 100_000;
        let (chosen, fuel) = order(&state, &state.armies[&id], &frontier, 100_000).unwrap();
        assert!(matches!(
            chosen,
            Command::FlyToPoint {
                point: [0, 0],
                patrol: true,
                ..
            }
        ));
        assert!(fuel > 0);
        assert!(order(&state, &state.armies[&id], &frontier, fuel - 1).is_none());
        state
            .provinces
            .get_mut(&1)
            .unwrap()
            .buildings
            .remove(&BuildingKind::Airbase);
        assert!(order(&state, &state.armies[&id], &frontier, 100_000).is_none());
        state.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::Airbase,
            BuildingInstance {
                kind: BuildingKind::Airbase,
                hp: 100,
                max_hp: 100,
            },
        );
        apply(&mut state, 1, chosen).unwrap();
        assert_eq!(
            state.armies[&id].air_mission.as_ref().unwrap().kind,
            AirMissionKind::Patrol
        );
    }
    #[test]
    fn reconhecimento_muda_de_alvo_depois_de_sobrevoar() {
        let mut state = GameState::demo();
        state.config.air_centers =
            BTreeMap::from([(1, [0, 0]), (2, [100_000, 0]), (3, [200_000, 0])]);
        state
            .config
            .units
            .get_mut(&UnitKind::Aircraft)
            .unwrap()
            .flight_range_km = 300;
        state.players.get_mut(&1).unwrap().fuel_aviation = 100_000;
        state.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::Airbase,
            BuildingInstance {
                kind: BuildingKind::Airbase,
                hp: 100,
                max_hp: 100,
            },
        );
        for target in [2, 3] {
            state.provinces.get_mut(&target).unwrap().owner = Some(2);
        }
        let army = state.spawn_army_for_unit(Unit {
            id: 900,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let frontier = BTreeSet::from([2, 3]);
        let target = |state: &GameState| {
            reconnaissance_order(
                state,
                &state.armies[&army],
                &frontier,
                &state.visible_for(1).provinces,
                100_000,
            )
            .unwrap()
            .0
        };
        let Command::FlyToPoint {
            point: first,
            patrol: false,
            ..
        } = target(&state)
        else {
            panic!("esperava reconhecimento")
        };
        let surveyed = state
            .config
            .air_centers
            .iter()
            .find(|(_, point)| **point == first)
            .unwrap()
            .0;
        state.push_intel_report(1, *surveyed, "Reconhecimento Aéreo", true, String::new());
        let Command::FlyToPoint {
            point: second,
            patrol: false,
            ..
        } = target(&state)
        else {
            panic!("esperava reconhecimento")
        };
        assert_ne!(first, second);
    }
}
