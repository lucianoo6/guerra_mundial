//! Rotas terrestres/navais, tempos de trecho e geometria de voo usados pelos comandos.

use super::*;

const EARTH_RADIUS_KM: f64 = 6371.0;
/// Coordenadas de voo são inteiros em micrograus (graus × 10⁶).
const MICRODEGREES: f64 = 1_000_000.0;
/// Limite superior de micrograus de latitude por km, para descartar candidatos antes do haversine.
pub(crate) const MICRODEG_PER_KM_BOUND: u32 = 9100;
/// Órbita de patrulha: volta completa em `ORBIT_PERIOD_TICKS` × `ORBIT_DEGREES_PER_TICK` = 360°.
const ORBIT_PERIOD_TICKS: u64 = 120;
const ORBIT_DEGREES_PER_TICK: u64 = 3;
/// Defasagem angular entre aeronaves na mesma órbita, para não se sobreporem.
const ORBIT_PHASE_SPREAD_DEGREES: u64 = 47;

pub(super) const PROVINCE_SNAP_PER_MILLE: u16 = 50;

pub(super) fn move_army_to_road_point(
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

pub(super) fn edge_ticks_for_stats(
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
pub(super) fn is_land_edge(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
) -> bool {
    let is_land = |pid| provinces.get(&pid).is_some_and(|p| !p.is_sea);
    is_land(from) && is_land(to)
}

/// Verifica se uma unidade naval pode entrar em `to` (zona marítima ou porto aliado/próprio).
pub(super) fn naval_can_enter(state: &GameState, player: PlayerId, to: ProvinceId) -> bool {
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

pub(super) fn route_path_score(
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

pub(super) fn land_water_cost_pct(kinds: &[UnitKind], config: &GameConfig) -> u32 {
    if kinds.iter().all(|kind| kind.domain() == UnitDomain::Land) {
        config.land_route_water_cost_pct.max(100)
    } else {
        100
    }
}

pub(super) fn route_step_cost(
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
            let radius = u32::from(state.config.unit(UnitKind::Tank).vision_range.max(1))
                * crate::view::VISION_KM_PER_LEVEL;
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
            let bearing = ((state.tick % ORBIT_PERIOD_TICKS) * ORBIT_DEGREES_PER_TICK
                + army.id * ORBIT_PHASE_SPREAD_DEGREES)
                % 360;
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
    let radians = |n: i32| (f64::from(n) / MICRODEGREES).to_radians();
    let [lon1, lat1] = from.map(radians);
    let [lon2, lat2] = to.map(radians);
    let hav = ((lat2 - lat1) / 2.0).sin().powi(2)
        + lat1.cos() * lat2.cos() * ((lon2 - lon1) / 2.0).sin().powi(2);
    (2.0 * EARTH_RADIUS_KM * hav.clamp(0.0, 1.0).sqrt().asin()).ceil() as u32
}

pub(super) fn orbit_position(center: [i32; 2], km: u32, bearing: u32) -> [i32; 2] {
    let [longitude, latitude] = center.map(|value| (f64::from(value) / MICRODEGREES).to_radians());
    let angle = f64::from(km) / EARTH_RADIUS_KM;
    let bearing = f64::from(bearing).to_radians();
    let lat = (latitude.sin() * angle.cos() + latitude.cos() * angle.sin() * bearing.cos()).asin();
    let lon = longitude
        + (bearing.sin() * angle.sin() * latitude.cos())
            .atan2(angle.cos() - latitude.sin() * lat.sin());
    [
        (((lon.to_degrees() + 180.0).rem_euclid(360.0) - 180.0) * MICRODEGREES).round() as i32,
        (lat.to_degrees() * MICRODEGREES).round() as i32,
    ]
}
