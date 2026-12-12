//! Captura de províncias e condição de vitória.

use super::*;

pub(super) fn damage_buildings(province: &mut Province, damage: impl Fn(&BuildingInstance) -> i32) {
    province.buildings.retain(|_, building| {
        building.hp = building.hp.saturating_sub(damage(building).max(0));
        building.hp > 0
    });
}

pub(super) fn capture(state: &mut GameState) {
    let embarked = embarked_units(state);
    // Somente infantaria ocupa e conquista território; as demais armas apenas apoiam.
    let mut owners: BTreeMap<ProvinceId, BTreeSet<PlayerId>> = BTreeMap::new();
    let mut infantry_owners: BTreeMap<ProvinceId, BTreeSet<PlayerId>> = BTreeMap::new();
    for u in state.units.values() {
        // Ao inverter um trecho, location troca de extremidade para manter a
        // interpolação. Só unidades no ponto da província participam da captura.
        if u.hp <= 0
            || embarked.contains(&u.id)
            || u.movement.as_ref().is_some_and(Movement::is_between_nodes)
        {
            continue;
        }
        owners.entry(u.location).or_default().insert(u.owner);
        if u.kind == UnitKind::Infantry {
            infantry_owners
                .entry(u.location)
                .or_default()
                .insert(u.owner);
        }
    }
    let building_damage_pct = u64::from(state.config.capture_damage_pct.min(100));
    let init_morale = state.config.conquest_initial_morale;
    let occ_ticks = state.config.occupation_duration_ticks;
    for (pid, set) in owners {
        if has_hostiles(state, &set) {
            continue;
        }
        if state.road_junctions.contains(&pid) || state.provinces.get(&pid).is_none_or(|p| p.is_sea)
        {
            for a in state.armies.values_mut() {
                if a.location == pid && a.attack_target == Some(pid) {
                    a.attack_target = None;
                }
            }
            continue;
        }
        let Some(captors) = infantry_owners.get(&pid) else {
            for a in state.armies.values_mut() {
                if a.location == pid && a.attack_target == Some(pid) {
                    a.attack_target = None;
                }
            }
            continue;
        };
        let Some(&captor) = captors.iter().next() else {
            continue;
        };
        let already_ally = state
            .provinces
            .get(&pid)
            .and_then(|p| p.owner)
            .is_some_and(|cur| captors.iter().any(|&owner| state.are_allied(cur, owner)));
        if !already_ally {
            let is_core = state
                .players
                .get(&captor)
                .is_some_and(|pl| pl.core_provinces.contains(&pid));
            if let Some(p) = state.provinces.get_mut(&pid) {
                p.owner = Some(captor);
                damage_buildings(p, |building| {
                    ((building.max_hp.max(0) as u64) * building_damage_pct).div_ceil(100) as i32
                });
                if !is_core {
                    p.morale = init_morale;
                    p.occupation_ticks = occ_ticks;
                }
            }
            // Cancela ordens de produção e construção do antigo dono nesta província.
            state
                .production
                .retain(|o| o.province != pid || o.owner == captor);
            state
                .constructions
                .retain(|c| c.province != pid || c.owner == captor);
        }
        for a in state.armies.values_mut() {
            if a.location == pid && a.attack_target == Some(pid) {
                a.attack_target = None;
            }
        }
    }
}

pub(super) fn check_victory(state: &mut GameState) {
    let total_vp = state.total_victory_points() as u64;
    if total_vp == 0 || state.players.is_empty() {
        return;
    }

    let mut owned_vp: BTreeMap<PlayerId, u64> = BTreeMap::new();
    let mut owned_counts: BTreeMap<PlayerId, u64> = BTreeMap::new();
    for p in state.provinces.values() {
        if !p.is_sea {
            if let Some(owner) = p.owner {
                *owned_counts.entry(owner).or_default() += 1;
                *owned_vp.entry(owner).or_default() += p.victory_points as u64;
            }
        }
    }

    // Condição 1 (E3): Vitória por Pontos de Vitória (meta fixa do cenário ou % do total de VP).
    if let Some(target_vp) = state.victory_points_target {
        let tgt = target_vp.max(1) as u64;
        for (&pid, &vp) in &owned_vp {
            if vp >= tgt {
                state.finished = true;
                state.winner = Some(pid);
                return;
            }
        }
    } else {
        let threshold = state.config.victory_control_percent as u64;
        for (&pid, &vp) in &owned_vp {
            if vp * 100 >= total_vp * threshold {
                state.finished = true;
                state.winner = Some(pid);
                return;
            }
        }
    }

    // Condição 2: eliminação de todos os adversários (em partidas com 2+ jogadores).
    if state.players.len() >= 2 {
        let mut active: Vec<PlayerId> = Vec::new();
        for &pid in state.players.keys() {
            let has_prov = owned_counts.get(&pid).copied().unwrap_or(0) > 0;
            let has_unit = state.units.values().any(|u| u.owner == pid);
            if has_prov || has_unit {
                active.push(pid);
            }
        }
        if active.len() == 1 {
            state.finished = true;
            state.winner = Some(active[0]);
        }
    }
}
