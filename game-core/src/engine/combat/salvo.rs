//! Salvas de fogo à distância (artilharia, navios, patrulha aérea agressiva).

use super::*;

/// Patrulhas agressivas disparam em ticks alternados (por id) para espalhar a carga do tick.
const AGGRESSIVE_PATROL_STAGGER_TICKS: u64 = 5;

pub(in crate::engine) fn ranged_salvo_damage(
    state: &GameState,
    owner: PlayerId,
    ranged_members: &[UnitId],
    hostile_ids: &[UnitId],
    embarked: &BTreeSet<UnitId>,
) -> Vec<(UnitId, i32)> {
    let mut salvo_damage: Vec<(UnitId, i32)> = Vec::new();
    if !hostile_ids.is_empty() {
        let cnt = (hostile_ids.len() as i64).max(1);
        for &hid in hostile_ids {
            let h = &state.units[&hid];
            let mut total_eff: i64 = 0;
            for &attacker_id in ranged_members {
                let attacker = &state.units[&attacker_id];
                let attacker_stats = state.stats_for_unit(attacker);
                let target_kind = if embarked.contains(&hid) {
                    UnitKind::Navy
                } else {
                    h.kind
                };
                let bonus = attacker_stats.bonus_against(target_kind) as i64;
                let sup = if attacker.supplied {
                    100i64
                } else {
                    state.config.unsupplied_attack_percent as i64
                };
                let tech_att =
                    100i64 + state.tech_attack_bonus_percent(owner, attacker.kind) as i64;
                total_eff += (attacker_stats.attack as i64 * bonus * sup * tech_att) / 1_000_000;
            }
            let inc = ((total_eff + cnt / 2) / cnt) as i32;
            let def = if embarked.contains(&hid) {
                state.config.transport_ship_stats().defense
            } else {
                state.stats_for_unit(h).defense + state.tech_defense_bonus(h.owner, h.kind)
            };
            salvo_damage.push((hid, (inc - def).max(1)));
        }
    }
    salvo_damage
}

pub(super) fn ranged_salvo_timing(
    state: &GameState,
    ranged_members: &[UnitId],
    distance: u32,
) -> (u64, u32) {
    let (speed, interval) = ranged_members
        .iter()
        .filter_map(|id| state.units.get(id))
        .map(|unit| (state.stats_for_unit(unit), unit.kind))
        .fold((u32::MAX, 1), |(speed, interval), (stats, kind)| {
            (
                speed.min(stats.projectile_speed()),
                interval.max(stats.salvo_interval(kind)),
            )
        });
    let config = &state.config;
    let travel_ticks = if config.legacy_salvo_travel {
        u64::from(config.legacy_salvo_base_ticks)
            + u64::from(distance) * u64::from(config.legacy_salvo_ticks_per_km)
    } else {
        (u64::from(distance) * u64::from(config.travel_time_scale.max(1)))
            .div_ceil(u64::from(speed))
    }
    .div_ceil(u64::from(config.salvo_travel_time_divisor.max(1)));
    (travel_ticks, interval)
}

pub(super) fn aggressive_patrol_salvos(state: &mut GameState, embarked: &BTreeSet<UnitId>) {
    if !state.config.aggressive_air_patrol {
        return;
    }
    let shooters: Vec<_> = state
        .armies
        .values()
        .filter(|army| {
            army.ranged_cooldown_ticks == 0
                && army.id % AGGRESSIVE_PATROL_STAGGER_TICKS
                    == state.tick % AGGRESSIVE_PATROL_STAGGER_TICKS
                && army.movement.is_none()
                && army.air_mission.as_ref().is_some_and(|mission| {
                    mission.kind == AirMissionKind::Patrol && !mission.returning
                })
                && state
                    .players
                    .get(&army.owner)
                    .is_some_and(|p| p.resources.metal > 0)
        })
        .map(|army| army.id)
        .collect();
    if shooters.is_empty() {
        return;
    }

    // Indexa alvos de superfície pela latitude. A distância final usa as coordenadas
    // na hora do disparo, incluindo tropas em movimento entre províncias.
    let mut latitude_bands = BTreeMap::<i32, Vec<(ArmyId, [i32; 2])>>::new();
    for army in state
        .armies
        .values()
        .filter(|army| army.air_mission.is_none())
    {
        if !army.units.iter().any(|id| {
            state.units.get(id).is_some_and(|unit| {
                unit.hp > 0
                    && (unit.kind != UnitKind::Aircraft || state.aircraft_is_grounded(unit))
                    && !state.unit_is_stealth(unit)
            })
        }) {
            continue;
        }
        if let Some(point) = crate::view::radar_position(
            &state.config.air_centers,
            army.location,
            army.movement.as_ref(),
        ) {
            latitude_bands
                .entry(point[1].div_euclid(1_000_000))
                .or_default()
                .push((army.id, point));
        }
    }
    for id in shooters {
        let army = &state.armies[&id];
        let mission = army.air_mission.as_ref().unwrap();
        let Some(from) = crate::commands::air_current_point(state, army, mission) else {
            continue;
        };
        let members: Vec<_> = army
            .units
            .iter()
            .filter_map(|id| state.units.get(id))
            .filter(|unit| unit.hp > 0 && unit.kind == UnitKind::Aircraft)
            .map(|unit| {
                let stats = state.stats_for_unit(unit);
                let radar = stats.effective_radar_range_km().saturating_add(
                    u32::from(state.tech_vision_bonus(unit.owner, unit.kind))
                        * crate::view::VISION_KM_PER_LEVEL,
                );
                (unit.id, stats.attack_range_km.min(radar))
            })
            .filter(|(_, range)| *range > 0)
            .collect();
        let Some(range) = members.iter().map(|(_, range)| *range).max() else {
            continue;
        };
        let margin = range
            .saturating_mul(crate::commands::MICRODEG_PER_KM_BOUND)
            .min(180_000_000) as i32;
        let bands =
            (from[1] - margin).div_euclid(1_000_000)..=(from[1] + margin).div_euclid(1_000_000);
        let Some((distance, target_id, to)) = latitude_bands
            .range(bands)
            .flat_map(|(_, candidates)| candidates)
            .filter(|(target, _)| !state.are_allied(army.owner, state.armies[target].owner))
            .filter_map(|&(target, point)| {
                let distance = crate::commands::air_point_distance_km(from, point);
                (distance <= range).then_some((distance, target, point))
            })
            .min()
        else {
            continue;
        };
        let target = &state.armies[&target_id];
        let hostile_ids: Vec<_> = target
            .units
            .iter()
            .copied()
            .filter(|id| {
                state.units.get(id).is_some_and(|unit| {
                    unit.hp > 0
                        && (unit.kind != UnitKind::Aircraft || state.aircraft_is_grounded(unit))
                        && !state.unit_is_stealth(unit)
                })
            })
            .collect();
        let ranged_members: Vec<_> = members
            .into_iter()
            .filter(|(_, range)| *range >= distance)
            .map(|(id, _)| id)
            .collect();
        let damage =
            ranged_salvo_damage(state, army.owner, &ranged_members, &hostile_ids, embarked);
        let (travel, interval) = ranged_salvo_timing(state, &ranged_members, distance);
        let impact_tick = state.tick.saturating_add(travel.max(1));
        state.ranged_impacts.push(RangedImpact {
            impact_tick,
            attacker: army.owner,
            attacker_army: Some(id),
            target_province: target.location,
            damage,
            visual: Some(SalvoVisual {
                launch_tick: state.tick,
                impact_tick,
                from: salvo_position(army),
                to: salvo_position(target),
                coordinates: Some([from, to]),
            }),
        });
        state.armies.get_mut(&id).unwrap().ranged_cooldown_ticks = interval;
    }
}
