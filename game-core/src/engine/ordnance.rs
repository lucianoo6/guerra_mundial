use super::*;

pub(super) fn production(state: &mut GameState) {
    let Some(config) = &state.config.ordnance else {
        return;
    };
    if !state.tick.is_multiple_of(config.cycle_ticks.max(1)) {
        return;
    }
    for province in state
        .provinces
        .values()
        .filter(|province| province.has_operational_building(BuildingKind::MunitionsPlant))
    {
        let Some(player) = province.owner.and_then(|id| state.players.get_mut(&id)) else {
            continue;
        };
        if player.researched_techs.contains(&config.bomb_research) {
            player.ordnance.bombs = player
                .ordnance
                .bombs
                .saturating_add(config.bombs_per_cycle)
                .min(config.stockpile_limit);
        }
        if player.researched_techs.contains(&config.missile_research) {
            player.ordnance.missiles = player
                .ordnance
                .missiles
                .saturating_add(config.missiles_per_cycle)
                .min(config.stockpile_limit);
        }
    }
}

pub(super) fn resolve_bombardment(
    state: &mut GameState,
    army: ArmyId,
    owner: PlayerId,
    mission: &AirMission,
    members: &[UnitId],
) {
    let Some(center) = mission.point else { return };
    let radii: Vec<_> = members
        .iter()
        .filter_map(|id| {
            let unit = state.units.get(id).filter(|unit| unit.hp > 0)?;
            Some((*id, state.stats_for_unit(unit).bombing_radius_km?))
        })
        .collect();
    let embarked = embarked_units(state);
    let targets = state.units.values().filter(|unit| {
        unit.hp > 0
            && !state.are_allied(owner, unit.owner)
            && (unit.kind != UnitKind::Aircraft || state.aircraft_is_grounded(unit))
    });
    let damage: Vec<_> = targets
        .filter_map(|unit| {
            let point = unit_point(state, unit)?;
            let bombers: Vec<_> = radii
                .iter()
                .filter(|(_, km)| in_radius(center, point, *km))
                .map(|(id, _)| *id)
                .collect();
            if bombers.is_empty() {
                return None;
            }
            let (_, hp) =
                super::combat::ranged_salvo_damage(state, owner, &bombers, &[unit.id], &embarked)
                    .into_iter()
                    .next()?;
            Some((unit.id, unit.location, hp))
        })
        .collect();
    for (id, province, hp) in damage {
        apply_combat_damage(state, id, hp, province, [(owner, Some(army))]);
    }
    damage_structures(state, owner, center, &radii);
    prune_dead_units_and_empty_armies(state);
    state.push_intel_report(
        owner,
        mission.target,
        "Bombardeio aéreo",
        true,
        "Bombas lançadas. Aeronaves retornando à base.".into(),
    );
}

fn damage_structures(
    state: &mut GameState,
    owner: PlayerId,
    center: [i32; 2],
    radii: &[(UnitId, u32)],
) {
    let Some(config) = &state.config.ordnance else {
        return;
    };
    let damage_per_bomb = config.bomb_building_damage.max(0);
    let impacts: Vec<_> = state
        .provinces
        .values()
        .filter(|province| {
            !province.buildings.is_empty()
                && province
                    .owner
                    .is_some_and(|id| !state.are_allied(owner, id))
        })
        .filter_map(|province| {
            let point = *state.config.air_centers.get(&province.id)?;
            let hits = radii
                .iter()
                .filter(|(_, km)| in_radius(center, point, *km))
                .count();
            (hits > 0).then_some((province.id, damage_per_bomb.saturating_mul(hits as i32)))
        })
        .collect();
    for (id, damage) in impacts {
        if let Some(province) = state.provinces.get_mut(&id) {
            super::conquest::damage_buildings(province, |_| damage);
        }
    }
}

// Coordenadas do trecho, com longitude contínua ao cruzar o antimeridiano.
fn unit_point(state: &GameState, unit: &Unit) -> Option<[i32; 2]> {
    let from = *state.config.air_centers.get(&unit.location)?;
    let Some(movement) = &unit.movement else {
        return Some(from);
    };
    let Some(to) = movement
        .path
        .front()
        .and_then(|id| state.config.air_centers.get(id))
    else {
        return Some(from);
    };
    let total = i64::from(movement.ticks_total.max(1));
    let elapsed = i64::from(movement.ticks_total.saturating_sub(movement.ticks_left));
    let lon = i64::from(from[0]) + longitude_delta(from[0], to[0]) * elapsed / total;
    let lat = i64::from(from[1]) + (i64::from(to[1]) - i64::from(from[1])) * elapsed / total;
    Some([lon as i32, lat as i32])
}

const HALF_TURN_MICRODEGREES: i64 = 180_000_000;
const FIXED_ONE: i128 = 1_000_000_000;
const PI_FIXED: i128 = 3_141_592_654;
const EARTH_RADIUS_KM: i128 = 6_371;

fn longitude_delta(from: i32, to: i32) -> i64 {
    let half = HALF_TURN_MICRODEGREES;
    (i64::from(to) - i64::from(from) + half).rem_euclid(2 * half) - half
}

// Seno em ponto fixo. Todos os ângulos usados estão entre -π/2 e π/2.
fn sin_fixed(angle: i128) -> i128 {
    let (mut term, mut result) = (angle, angle);
    for order in 1..=7 {
        let degree = 2 * order;
        term = -(term * angle * angle) / (FIXED_ONE * FIXED_ONE * degree * (degree + 1));
        result += term;
    }
    result
}

fn in_radius(from: [i32; 2], to: [i32; 2], km: u32) -> bool {
    if km == 0 {
        return false;
    }
    let half_turn = i128::from(HALF_TURN_MICRODEGREES);
    let latitude = |lat| i128::from(lat) * PI_FIXED / half_turn;
    let lon = i128::from(longitude_delta(from[0], to[0])) * PI_FIXED / half_turn;
    let [a, b] = [latitude(from[1]), latitude(to[1])];
    let square = |value| value * value;
    let cos_product = sin_fixed(PI_FIXED / 2 - a.abs()) * sin_fixed(PI_FIXED / 2 - b.abs());
    let hav = square(sin_fixed((b - a) / 2))
        + cos_product * square(sin_fixed(lon / 2)) / square(FIXED_ONE);
    let limit = (i128::from(km) * FIXED_ONE / (2 * EARTH_RADIUS_KM)).min(PI_FIXED / 2);
    hav <= square(sin_fixed(limit))
}
