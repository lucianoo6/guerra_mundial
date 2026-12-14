//! Missões aéreas: chegada ao alvo, retorno obrigatório e defesa antiaérea passiva.

use super::*;

pub(super) fn resolve_air_mission_arrival(state: &mut GameState, aid: ArmyId, mission: AirMission) {
    let Some((owner, loc, members)) = state
        .armies
        .get(&aid)
        .map(|a| (a.owner, a.location, a.units.clone()))
    else {
        return;
    };

    if mission.returning {
        // Retorno à base concluído: verifica se a base de destino ainda está operacional (>=40% HP e aliada).
        let base_ok = state.provinces.get(&loc).is_some_and(|p| {
            !p.is_sea
                && p.owner.is_some_and(|o| state.are_allied(owner, o))
                && p.has_operational_building(BuildingKind::Airbase)
        });
        if base_ok {
            if let Some(sortie) = &mission.sortie {
                let elapsed = state
                    .tick
                    .saturating_sub(sortie.launched_at)
                    .min(u64::from(sortie.ticks));
                let spare = u64::from(sortie.ticks).saturating_sub(elapsed);
                let refund = (i128::from(sortie.reserved_liters) * i128::from(spare)
                    / i128::from(sortie.ticks.max(1))) as i64;
                if let Some(player) = state.players.get_mut(&owner) {
                    player.fuel_aviation = player.fuel_aviation.saturating_add(refund);
                }
                if let Some(report) = state.boss_air_feedback(owner) {
                    report.fuel_refunded_liters =
                        report.fuel_refunded_liters.saturating_add(refund);
                }
            }
            if let Some(a) = state.armies.get_mut(&aid) {
                a.air_mission = None;
                a.home_base = Some(loc);
                a.refuel_ticks_left = state.config.air_refuel_ticks;
            }
            return;
        }
        // Base destruída ou capturada durante o voo de retorno -> tenta fallback dentro do ferry_radius!
        start_air_return_or_crash(state, aid, mission);
        return;
    }

    let target = mission.target;
    let reveal_province = state.config.air_centers.is_empty();
    let target_name = state
        .provinces
        .get(&target)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| format!("#{target}"));

    match mission.kind {
        AirMissionKind::Ferry => {
            let base_ok = state.provinces.get(&loc).is_some_and(|p| {
                !p.is_sea
                    && p.owner.is_some_and(|o| state.are_allied(owner, o))
                    && p.has_operational_building(BuildingKind::Airbase)
            });
            if base_ok {
                if let Some(a) = state.armies.get_mut(&aid) {
                    a.air_mission = None;
                    a.home_base = Some(loc);
                    a.refuel_ticks_left = state.config.air_refuel_ticks;
                }
            } else {
                start_air_return_or_crash(state, aid, mission);
            }
            return;
        }
        AirMissionKind::Patrol | AirMissionKind::Intercept => {
            let route_fuel_cap = state.config.air_patrol_route_fuel_ticks;
            if let Some(a) = state
                .armies
                .get_mut(&aid)
                .filter(|a| !a.patrol_waypoints.is_empty())
            {
                if let Some(mission) = a.air_mission.as_mut() {
                    mission.patrol_fuel_ticks = mission.patrol_fuel_ticks.min(route_fuel_cap);
                }
            }
            let until = state.tick + mission.patrol_fuel_ticks.max(1) as u64;
            if let Some(pl) = state.players.get_mut(&owner).filter(|_| reveal_province) {
                pl.recon_reveals
                    .entry(target)
                    .and_modify(|t| *t = (*t).max(until))
                    .or_insert(until);
            }
            // Permanece em patrulha sobre o alvo enquanto houver combustível.
            if mission.patrol_fuel_ticks > 0 {
                return;
            }
        }
        AirMissionKind::Recon => {
            let until = state.tick + state.config.air_recon_duration_ticks as u64;
            if let Some(pl) = state.players.get_mut(&owner).filter(|_| reveal_province) {
                pl.recon_reveals
                    .entry(target)
                    .and_modify(|t| *t = (*t).max(until))
                    .or_insert(until);
            }
            state.push_intel_report(
                owner,
                target,
                "Reconhecimento Aéreo",
                true,
                format!("Sobrevoo em {target_name} concluído (área revelada até T:{until})."),
            );
        }
        AirMissionKind::Bombard => {
            super::ordnance::resolve_bombardment(state, aid, owner, &mission, &members);
        }
        AirMissionKind::Strike => {
            let embarked = embarked_units(state);
            // Dano aéreo imediato nas forças hostis em `target` + dano às construções + fogo AA de resposta.
            let hostile_ids: Vec<UnitId> = state
                .units
                .values()
                .filter(|u| u.location == target && !state.are_allied(u.owner, owner))
                .map(|u| u.id)
                .collect();

            let mut dmg_to_hostiles: Vec<(UnitId, i32)> = Vec::new();
            let mut dmg_to_air: Vec<(UnitId, i32)> = Vec::new();

            if !hostile_ids.is_empty() {
                let tech_att_pct =
                    100i64 + state.tech_attack_bonus_percent(owner, UnitKind::Aircraft) as i64;
                let target_count = (hostile_ids.len() as i64).max(1);
                for &hid in &hostile_ids {
                    let h = &state.units[&hid];
                    let mut total_eff: i64 = 0;
                    for &uid in &members {
                        if let Some(au) = state.units.get(&uid) {
                            let air_stats = state.stats_for_unit(au);
                            let target_kind = if embarked.contains(&hid) {
                                UnitKind::Navy
                            } else {
                                h.kind
                            };
                            let bonus = air_stats.bonus_against(target_kind) as i64;
                            let sup = if au.supplied {
                                100i64
                            } else {
                                state.config.unsupplied_attack_percent as i64
                            };
                            total_eff +=
                                (air_stats.attack as i64 * bonus * sup * tech_att_pct) / 1_000_000;
                        }
                    }
                    let total_inc = ((total_eff + target_count / 2) / target_count) as i32;
                    let def = if embarked.contains(&hid) {
                        state.config.transport_ship_stats().defense
                    } else {
                        state.stats_for_unit(h).defense + state.tech_defense_bonus(h.owner, h.kind)
                    };
                    dmg_to_hostiles.push((hid, (total_inc - def).max(1)));
                }

                // Defesa antiaérea (AntiAir e Aircraft inimigos em `target`) responde ao ataque aéreo.
                let aa_defenders: Vec<UnitId> = hostile_ids
                    .iter()
                    .copied()
                    .filter(|id| {
                        !embarked.contains(id) && !state.aircraft_is_grounded(&state.units[id])
                    })
                    .filter(|id| {
                        matches!(
                            state.units[id].kind,
                            UnitKind::AntiAir | UnitKind::Aircraft | UnitKind::Navy
                        )
                    })
                    .collect();
                if !aa_defenders.is_empty() {
                    let air_count = (members.len() as i64).max(1);
                    for &uid in &members {
                        let mut total_flak: i64 = 0;
                        for &did in &aa_defenders {
                            let d = &state.units[&did];
                            let ds = state.stats_for_unit(d);
                            let bonus = ds.bonus_against(UnitKind::Aircraft) as i64;
                            total_flak += (ds.attack as i64 * bonus) / 100;
                        }
                        let raw_flak = ((total_flak + air_count / 2) / air_count) as i32;
                        let is_stealth = state
                            .units
                            .get(&uid)
                            .is_some_and(|unit| state.unit_is_stealth(unit));
                        let flak = if is_stealth {
                            ((raw_flak as i64 * 35 + 50) / 100).max(1) as i32
                        } else {
                            raw_flak
                        };
                        let air_def = state
                            .units
                            .get(&uid)
                            .map(|unit| state.stats_for_unit(unit).defense)
                            .unwrap_or(0)
                            + state.tech_defense_bonus(owner, UnitKind::Aircraft);
                        dmg_to_air.push((uid, (flak - air_def).max(1)));
                    }
                }
            }

            for (id, d) in dmg_to_hostiles {
                apply_combat_damage(state, id, d, target, [(owner, Some(aid))]);
            }
            for (id, d) in dmg_to_air {
                apply_combat_damage(state, id, d, target, []);
            }
            let m_pen = state.config.morale_combat_penalty;
            let hostile_target = state
                .provinces
                .get(&target)
                .and_then(|p| p.owner)
                .is_some_and(|po| !state.are_allied(po, owner));
            if hostile_target {
                if let Some(p) = state.provinces.get_mut(&target) {
                    p.morale = p.morale.saturating_sub(m_pen);
                }
            }
            prune_dead_units_and_empty_armies(state);
            state.push_intel_report(
                owner,
                target,
                "Ataque Aéreo",
                true,
                format!("Ataque aéreo executado sobre {target_name}; retornando à base."),
            );
            // Mantém o contato conhecido durante o reabastecimento, permitindo
            // que a ordem automática repita a missão se ainda houver inimigos.
            if let Some(player) = state.players.get_mut(&owner).filter(|_| reveal_province) {
                player.recon_reveals.insert(
                    target,
                    state.tick + u64::from(state.config.air_refuel_ticks.max(1)) + 1,
                );
            }
        }
    }

    // Se o esquadrão sobreviveu ao fogo AA, inicia retorno obrigatório à base de origem (ou fallback dentro do ferry_radius)!
    start_air_return_or_crash(state, aid, mission);
}

pub(super) fn start_air_return_or_crash(state: &mut GameState, aid: ArmyId, mission: AirMission) {
    let Some((owner, loc, surviving_members)) = state
        .armies
        .get(&aid)
        .map(|a| (a.owner, a.location, a.units.clone()))
    else {
        return;
    };
    let ferry_max = state.config.air_mission_max_km.saturating_mul(2);
    let distance_to = |pid| {
        if let Some(point) = mission.point {
            state
                .config
                .air_centers
                .get(&pid)
                .map(|center| crate::commands::air_point_distance_km(point, *center))
        } else {
            shortest_distance_km(&state.provinces, loc, pid)
        }
    };
    let is_valid_base = |pid: ProvinceId| -> bool {
        state.provinces.get(&pid).is_some_and(|p| {
            !p.is_sea
                && p.owner.is_some_and(|o| state.are_allied(owner, o))
                && p.has_operational_building(BuildingKind::Airbase)
        })
    };

    let return_dest: Option<ProvinceId> = if is_valid_base(mission.home_base) {
        Some(mission.home_base)
    } else {
        // Fallback: Base Aérea aliada operacional mais próxima dentro do ferry_radius (2x combat_radius).
        let mut best: Option<(u32, ProvinceId)> = None;
        for (&pid, p) in &state.provinces {
            if !p.is_sea
                && p.owner.is_some_and(|o| state.are_allied(owner, o))
                && p.has_operational_building(BuildingKind::Airbase)
            {
                if let Some(d) = distance_to(pid) {
                    if d <= ferry_max && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, pid));
                    }
                }
            }
        }
        best.map(|(_, pid)| pid)
    };

    let Some(dest) = return_dest else {
        // Sem base aliada operacional dentro do ferry_radius -> esquadrão perde combustível e é destruído!
        for uid in surviving_members {
            if let Some(u) = state.units.get_mut(&uid) {
                u.hp = 0;
            }
        }
        prune_dead_units_and_empty_armies(state);
        state.push_intel_report(
            owner,
            loc,
            "Esquadrão Perdido",
            false,
            "Base aérea destruída sem alternativa no alcance de traslado; esquadrão perdido."
                .into(),
        );
        return;
    };

    if dest == loc && mission.point.is_none() {
        if let Some(a) = state.armies.get_mut(&aid) {
            a.air_mission = None;
            a.home_base = Some(loc);
            a.refuel_ticks_left = state.config.air_refuel_ticks;
        }
        return;
    }

    if let Some((km, ticks)) = distance_to(dest).and_then(|km| {
        crate::commands::air_direct_ticks_for_km(state, owner, km, &surviving_members)
            .map(|ticks| (km, ticks))
    }) {
        let mv = Movement::direct(dest, ticks, km);
        if let Some(a) = state.armies.get_mut(&aid) {
            a.movement = Some(mv.clone());
            a.air_mission = Some(AirMission {
                kind: mission.kind,
                home_base: dest,
                target: mission.target,
                returning: true,
                point: mission.point,
                sortie: mission.sortie,
                leg_origin: None,
                patrol_fuel_ticks: 0,
                intercept_cooldown_ticks: 0,
            });
        }
        for uid in surviving_members {
            if let Some(u) = state.units.get_mut(&uid) {
                u.movement = Some(mv.clone());
            }
        }
        return;
    }
    if let Some(a) = state.armies.get_mut(&aid) {
        a.air_mission = None;
    }
}

/// Defesa Antiaérea (AA) passiva por envelope (`aa_radius` = própria província + vizinhas) com cooldown.
pub(super) fn passive_aa_defense(state: &mut GameState) {
    let cooldown_cfg = state.config.aa_cooldown_ticks.max(1);
    let aa_armies: Vec<(ArmyId, PlayerId, ProvinceId, Vec<UnitId>)> = state
        .armies
        .values()
        .filter(|a| a.aa_cooldown == 0)
        .filter_map(|a| {
            let aa_units: Vec<UnitId> = a
                .units
                .iter()
                .copied()
                .filter(|uid| {
                    state
                        .units
                        .get(uid)
                        .is_some_and(|u| u.hp > 0 && u.kind == UnitKind::AntiAir)
                })
                .collect();
            if aa_units.is_empty() {
                None
            } else {
                Some((a.id, a.owner, a.location, aa_units))
            }
        })
        .collect();

    if aa_armies.is_empty() {
        return;
    }

    let mut fired_armies: Vec<ArmyId> = Vec::new();
    let mut air_dmg = Vec::new();
    let mut missile_dmg: Vec<(MissileId, i32)> = Vec::new();

    for (aid, owner, loc, aa_units) in aa_armies {
        let mut envelope: BTreeSet<ProvinceId> = BTreeSet::new();
        envelope.insert(loc);
        if let Some(p) = state.provinces.get(&loc) {
            for nb in &p.neighbors {
                envelope.insert(nb.id);
            }
        }
        let total_air_power: i64 = aa_units
            .iter()
            .filter_map(|uid| state.units.get(uid))
            .map(|unit| {
                let aa_stats = state.stats_for_unit(unit);
                (aa_stats.attack as i64
                    * aa_stats.bonus_against_armor(UnitKind::AntiAir, ArmorClass::Air) as i64)
                    / 100
            })
            .sum();

        // 1) Dispara contra esquadrões aéreos hostis em voo dentro do envelope AA.
        // Esquadrões furtivos (stealth) só podem ser engajados na mesma província (curta distância)
        // e recebem dano reduzido a 35% pela baixa assinatura radar.
        let mut fired = false;
        let hostile_air_units: Vec<(UnitId, bool)> = state
            .armies
            .values()
            .filter(|a| {
                a.air_mission.is_some()
                    && !state.are_allied(a.owner, owner)
                    && if state.army_is_stealth(a) {
                        a.location == loc
                    } else {
                        envelope.contains(&a.location)
                    }
            })
            .flat_map(|a| {
                let stealth = state.army_is_stealth(a);
                a.units.iter().copied().map(move |uid| (uid, stealth))
            })
            .collect();
        if !hostile_air_units.is_empty() {
            fired = true;
            let cnt = (hostile_air_units.len() as i64).max(1);
            let dmg_each = ((total_air_power + cnt / 2) / cnt).max(1) as i32;
            for (uid, stealth) in hostile_air_units {
                let eff_dmg = if stealth {
                    ((dmg_each as i64 * 35 + 50) / 100).max(1) as i32
                } else {
                    dmg_each
                };
                air_dmg.push((uid, eff_dmg, owner));
            }
        }

        // 2) Dispara contra mísseis hostis dentro do envelope AA (reduz HP do míssil em voo).
        let total_msl_power: i64 = aa_units
            .iter()
            .filter_map(|uid| state.units.get(uid))
            .map(|unit| {
                let aa_stats = state.stats_for_unit(unit);
                (aa_stats.attack as i64
                    * aa_stats.bonus_against_armor(UnitKind::AntiAir, ArmorClass::Missile) as i64)
                    / 100
            })
            .sum();
        for m in &state.missiles {
            if !state.are_allied(m.owner, owner) && envelope.contains(&m.target) {
                fired = true;
                missile_dmg.push((m.id, total_msl_power.max(1) as i32));
            }
        }

        if fired {
            fired_armies.push(aid);
        }
    }

    for aid in fired_armies {
        if let Some(a) = state.armies.get_mut(&aid) {
            a.aa_cooldown = cooldown_cfg;
        }
    }
    for (uid, d, owner) in air_dmg {
        if let Some(province) = state.units.get(&uid).map(|unit| unit.location) {
            apply_combat_damage(state, uid, d, province, [(owner, None)]);
        }
    }
    for (mid, d) in missile_dmg {
        if let Some(m) = state.missiles.iter_mut().find(|x| x.id == mid) {
            m.hp -= d;
        }
    }
    // Remove mísseis destruídos em voo pelo fogo AA antes do impacto.
    let destroyed_missiles: Vec<MissileFlight> = state
        .missiles
        .iter()
        .filter(|m| m.hp <= 0)
        .cloned()
        .collect();
    state.missiles.retain(|m| m.hp > 0);
    for dm in destroyed_missiles {
        let target_name = state
            .provinces
            .get(&dm.target)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("#{}", dm.target));
        state.push_intel_report(
            dm.owner,
            dm.target,
            "Míssil Interceptado",
            false,
            format!("Míssil tático rumo a {target_name} foi abatido em voo pela Defesa Antiaérea!"),
        );
    }
    prune_dead_units_and_empty_armies(state);
}
