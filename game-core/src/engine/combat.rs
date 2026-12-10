//! Mísseis em voo e combate nas províncias.

use super::*;

fn salvo_position(army: &Army) -> (ProvinceId, ProvinceId, u16) {
    let Some(movement) = army.movement.as_ref() else {
        return (army.location, army.location, 0);
    };
    let next = movement.path.front().copied().unwrap_or(army.location);
    let elapsed = movement.ticks_total.saturating_sub(movement.ticks_left);
    let progress = u64::from(elapsed) * 1000 / u64::from(movement.ticks_total.max(1));
    (army.location, next, progress as u16)
}

pub(super) fn missiles(state: &mut GameState) {
    for m in state.missiles.iter_mut() {
        m.ticks_left = m.ticks_left.saturating_sub(1);
    }
    let flights = std::mem::take(&mut state.missiles);
    let (arrived, pending): (Vec<_>, Vec<_>) = flights.into_iter().partition(|m| m.ticks_left == 0);
    state.missiles = pending;

    for m in arrived {
        let target_name = state
            .provinces
            .get(&m.target)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("#{}", m.target));
        let target_owner = state.provinces.get(&m.target).and_then(|p| p.owner);

        // Defesa Antiaérea no alvo tenta interceptar o míssil (determinístico via PRNG).
        let aa_count = state
            .units
            .values()
            .filter(|u| {
                u.location == m.target
                    && u.kind == UnitKind::AntiAir
                    && !state.are_allied(u.owner, m.owner)
            })
            .count() as u32;
        let intercept_chance = (aa_count * state.config.antiair_intercept_chance_percent).min(90);
        let intercepted = if intercept_chance > 0 {
            ((state.next_rand_u64() % 100) as u32) < intercept_chance
        } else {
            false
        };

        if intercepted {
            state.push_intel_report(
                m.owner,
                m.target,
                "Míssil Interceptado",
                false,
                format!("Míssil tático sobre {target_name} foi abatido pela Defesa Antiaérea!"),
            );
            if let Some(def_owner) = target_owner {
                state.push_intel_report(
                    def_owner,
                    m.target,
                    "Defesa Antiaérea",
                    true,
                    format!("Bateria Antiaérea interceptou míssil inimigo em {target_name}!"),
                );
            }
            continue;
        }

        // Impacto convencional: dano em unidades hostis e moral. Construções
        // permanecem até uma eventual conquista da província.
        let u_dmg = state.config.missile_unit_damage;
        let m_drop = state.config.missile_morale_drop;

        let hostile_ids: Vec<UnitId> = state
            .units
            .values()
            .filter(|u| u.location == m.target && !state.are_allied(u.owner, m.owner))
            .map(|u| u.id)
            .collect();
        for uid in hostile_ids {
            apply_combat_damage(state, uid, u_dmg, m.target, [(m.owner, None)]);
        }
        let hostile_target = target_owner.is_some_and(|po| !state.are_allied(po, m.owner));
        if hostile_target {
            if let Some(p) = state.provinces.get_mut(&m.target) {
                p.morale = p.morale.saturating_sub(m_drop);
            }
        }
        prune_dead_units_and_empty_armies(state);

        state.push_intel_report(
            m.owner,
            m.target,
            "Impacto de Míssil",
            true,
            format!(
                "Míssil tático atingiu {target_name} (-{u_dmg} HP nas unidades; construções preservadas)."
            ),
        );
        if let Some(def_owner) = target_owner {
            if def_owner != m.owner {
                state.push_intel_report(
                    def_owner,
                    m.target,
                    "Alerta de Ataque",
                    false,
                    format!("{target_name} foi atingida por míssil tático inimigo!"),
                );
            }
        }
    }
}

pub(super) fn combat(state: &mut GameState) {
    let embarked = embarked_units(state);
    // Resolve salvas cujo tempo de viagem terminou.
    let pending = std::mem::take(&mut state.ranged_impacts);
    for impact in pending {
        if impact.impact_tick > state.tick {
            state.ranged_impacts.push(impact);
            continue;
        }
        let air_salvo = impact
            .visual
            .as_ref()
            .is_some_and(|visual| visual.coordinates.is_some());
        let mut nonlethal_loss = 0i64;
        for (unit_id, damage) in impact.damage {
            if air_salvo {
                if let Some(unit) = state
                    .units
                    .get(&unit_id)
                    .filter(|unit| damage > 0 && unit.hp > damage)
                {
                    if !state.are_allied(impact.attacker, unit.owner) {
                        nonlethal_loss += i64::from(damage);
                    }
                }
            }
            apply_combat_damage(
                state,
                unit_id,
                damage,
                impact.target_province,
                [(impact.attacker, impact.attacker_army)],
            );
        }
        if nonlethal_loss > 0 {
            let source = impact
                .attacker_army
                .map(|id| format!(" do exército #{id}"))
                .unwrap_or_default();
            state.push_intel_report(
                impact.attacker,
                impact.target_province,
                "Rajada aérea",
                true,
                format!("Rajada{source} acertou · −{nonlethal_loss} HP"),
            );
        }
    }

    // Aeronaves em missão aérea (sobrevoo/retorno) não entram em combate terrestre corpo a corpo.
    let air_mission_units: BTreeSet<UnitId> = state
        .armies
        .values()
        .filter(|a| a.air_mission.is_some())
        .flat_map(|a| a.units.iter().copied())
        .collect();
    let mut by_province: BTreeMap<ProvinceId, Vec<UnitId>> = BTreeMap::new();
    for u in state.units.values() {
        if air_mission_units.contains(&u.id) {
            continue;
        }
        // Uma parada programada no trecho não ocupa o ponto da província.
        if u.movement.as_ref().is_some_and(|movement| {
            movement.stop.is_some() && movement.ticks_left < movement.ticks_total
        }) {
            continue;
        }
        by_province.entry(u.location).or_default().push(u.id);
    }

    // Mapeia postura, alvo de assalto e estado anfíbio do exército de cada unidade (J4 + FSM).
    let mut unit_army_flags: BTreeMap<UnitId, (bool, Option<ProvinceId>, AmphibiousState)> =
        BTreeMap::new();
    let mut army_by_unit = BTreeMap::new();
    for a in state.armies.values() {
        let fortified = a.stance == ArmyStance::Fortified
            && a.movement.is_none()
            && a.amphibious == AmphibiousState::OnLand;
        for &uid in &a.units {
            army_by_unit.insert(uid, a.id);
            unit_army_flags.insert(uid, (fortified, a.attack_target, a.amphibious.clone()));
        }
    }

    let mut damage = Vec::new();
    let mut combat_provinces: Vec<ProvinceId> = Vec::new();
    for (&pid, ids) in &by_province {
        let owners: BTreeSet<PlayerId> = ids.iter().map(|id| state.units[id].owner).collect();
        if !has_hostiles(state, &owners) {
            continue; // só aliados (ou um dono) na província: sem combate
        }
        combat_provinces.push(pid);
        let (prov_terrain, prov_owner, building_def) = state
            .provinces
            .get(&pid)
            .map(|p| {
                let b_def: i32 = p
                    .buildings
                    .values()
                    .filter(|b| b.hp > 0)
                    .map(|b| state.config.building(b.kind).defense_bonus)
                    .sum();
                (p.terrain, p.owner, b_def)
            })
            .unwrap_or((Terrain::Plains, None, 0));

        // Conta unidades por jogador na província para penalidade de empilhamento (Stacking).
        let mut count_by_owner: BTreeMap<PlayerId, usize> = BTreeMap::new();
        for &uid in ids {
            *count_by_owner.entry(state.units[&uid].owner).or_default() += 1;
        }

        for &target_id in ids {
            let target = &state.units[&target_id];
            let target_kind = if embarked.contains(&target_id) {
                UnitKind::Navy
            } else {
                target.kind
            };
            // Acumula ataque em milésimos antes de arredondar para evitar truncamento a 0 em exércitos grandes.
            let mut incoming_milli: i64 = 0;
            let mut attacked = false;

            for &att_id in ids {
                let att = &state.units[&att_id];
                if embarked.contains(&att_id) || state.are_allied(att.owner, target.owner) {
                    continue;
                }
                attacked = true;
                let enemy_targets = ids
                    .iter()
                    .filter(|id| !state.are_allied(state.units[id].owner, att.owner))
                    .count() as i64;
                let att_stats = state.stats_for_unit(att);
                let bonus =
                    att_stats.bonus_against_armor(att.kind, target_kind.armor_class()) as i64;
                let supply_pct = if att.supplied {
                    100i64
                } else {
                    state.config.unsupplied_attack_percent as i64
                };
                let tech_att_pct =
                    100i64 + state.tech_attack_bonus_percent(att.owner, att.kind) as i64;
                let is_assault = unit_army_flags
                    .get(&att_id)
                    .is_some_and(|(_, tgt, _)| *tgt == Some(pid));
                let assault_pct = if is_assault {
                    state.config.assault_attack_percent as i64
                } else {
                    100i64
                };
                let (terrain_att_pct, _) = state
                    .config
                    .terrain_combat_modifiers(prov_terrain, att.kind);
                let stack_cnt = count_by_owner.get(&att.owner).copied().unwrap_or(1);
                let stack_eff = state
                    .config
                    .stacking_efficiency_percent(stack_cnt, att.kind == UnitKind::Aircraft);
                let eff_milli =
                    (att_stats.attack as i64 * bonus * supply_pct * tech_att_pct * assault_pct)
                        / 100_000;
                let eff_milli = (eff_milli * terrain_att_pct * stack_eff) / 10_000;
                incoming_milli += eff_milli / enemy_targets.max(1);
            }

            if attacked {
                let incoming = ((incoming_milli + 500) / 1000) as i32;
                let tech_def = state.tech_defense_bonus(target.owner, target.kind);
                let (_, terrain_def) = state
                    .config
                    .terrain_combat_modifiers(prov_terrain, target.kind);
                let (fortified, target_amp) = unit_army_flags
                    .get(&target_id)
                    .map(|(f, _, amp)| (*f, amp.clone()))
                    .unwrap_or((false, AmphibiousState::OnLand));
                let fortify_def = if fortified {
                    state.config.fortify_defense_bonus
                } else {
                    0
                };
                let prov_b_def = if prov_owner.is_some_and(|po| state.are_allied(po, target.owner))
                {
                    building_def
                } else {
                    0
                };
                let raw_def = state.stats_for_unit(target).defense
                    + terrain_def
                    + tech_def
                    + fortify_def
                    + prov_b_def;
                let def = match target_amp {
                    AmphibiousState::OnLand => raw_def,
                    _ => state.config.transport_ship_stats().defense,
                };
                damage.push((target_id, (incoming - def).max(1), pid));
            }
        }
    }

    for (id, d, province) in damage {
        let attackers = if state
            .units
            .get(&id)
            .is_some_and(|unit| unit.hp > 0 && unit.hp <= d)
        {
            by_province[&province]
                .iter()
                .map(|id| (state.units[id].owner, army_by_unit.get(id).copied()))
                .collect::<BTreeSet<_>>()
        } else {
            BTreeSet::new()
        };
        apply_combat_damage(state, id, d, province, attackers);
    }

    // Combates reduzem a moral, mas não danificam construções. Elas só são
    // removidas quando a província é efetivamente conquistada.
    let m_pen = state.config.morale_combat_penalty;
    let mut attack_alerts: Vec<(PlayerId, ProvinceId, String)> = Vec::new();
    for pid in combat_provinces {
        if let Some(prov) = state.provinces.get_mut(&pid) {
            if !prov.is_sea && m_pen > 0 {
                prov.morale = prov.morale.saturating_sub(m_pen);
            }
            if let Some(po) = prov.owner {
                attack_alerts.push((po, pid, prov.name.clone()));
            }
        }
    }
    for (owner, pid, pname) in attack_alerts {
        // Evita flood: só registra novo alerta de combate se não houve alerta nessa província nos últimos 10 ticks.
        let recent = state.players.get(&owner).is_some_and(|pl| {
            pl.intel_reports.iter().any(|r| {
                r.province == pid
                    && r.category == "Alerta de Ataque"
                    && state.tick.saturating_sub(r.tick) < 10
            })
        });
        if !recent {
            state.push_intel_report(
                owner,
                pid,
                "Alerta de Ataque",
                false,
                format!("Suas forças em {pname} estão sob ataque!"),
            );
        }
    }

    // Aquisição automática: artilharia e forças navais paradas escolhem o
    // contato hostil visível mais próximo que esteja dentro do alcance.
    // Cada exército procura a cada cinco ticks, mas em fases diferentes. Um
    // índice por província restringe os candidatos à área coberta pelo radar.
    const AUTO_TARGET_SCAN_INTERVAL: u64 = 5;
    let scan_phase = state.tick % AUTO_TARGET_SCAN_INTERVAL;
    let mut armies_by_province: BTreeMap<ProvinceId, Vec<ArmyId>> = BTreeMap::new();
    let mut armies_by_edge: BTreeMap<(ProvinceId, ProvinceId), Vec<ArmyId>> = BTreeMap::new();
    for army in state.armies.values() {
        for (province_id, _) in force_position_anchors(state, army) {
            armies_by_province
                .entry(province_id)
                .or_default()
                .push(army.id);
        }
        if let Some((edge, _)) = force_edge_position(state, army) {
            armies_by_edge.entry(edge).or_default().push(army.id);
        }
    }
    let auto_targets: Vec<(ArmyId, Option<ProvinceId>)> = state
        .armies
        .values()
        .filter(|army| army.amphibious == AmphibiousState::OnLand)
        .filter(|army| army.id % AUTO_TARGET_SCAN_INTERVAL == scan_phase)
        .filter(|army| {
            !army
                .movement
                .as_ref()
                .is_some_and(|movement| movement.retreating)
        })
        .filter_map(|army| {
            let mobile_artillery = army.units.iter().any(|uid| {
                state
                    .units
                    .get(uid)
                    .is_some_and(|unit| unit.hp > 0 && unit.kind == UnitKind::Artillery)
            });
            if army.movement.is_some()
                && !army.paused
                && army.attack_target.is_none()
                && !mobile_artillery
            {
                return None;
            }
            if state
                .players
                .get(&army.owner)
                .is_none_or(|player| player.resources.metal <= 0)
            {
                return Some((army.id, None));
            }
            let max_range = army
                .units
                .iter()
                .filter_map(|uid| state.units.get(uid))
                .filter(|unit| unit.hp > 0 && unit.kind != UnitKind::Aircraft)
                .map(|unit| state.stats_for_unit(unit).attack_range_km)
                .max()
                .unwrap_or(0);
            if max_range == 0 {
                return None;
            }
            let max_radar = army
                .units
                .iter()
                .filter_map(|uid| state.units.get(uid))
                .filter(|unit| unit.hp > 0)
                .map(|unit| state.stats_for_unit(unit).effective_radar_range_km())
                .max()
                .unwrap_or(0);
            let mut nearby_ids: BTreeSet<ArmyId> =
                provinces_in_army_range(state, army, max_range.min(max_radar))
                    .into_iter()
                    .filter_map(|province_id| armies_by_province.get(&province_id))
                    .flatten()
                    .copied()
                    .collect();
            // Forças podem estar próximas no meio de um trecho longo, mesmo
            // quando ambas ainda estão longe dos centroides das extremidades.
            if let Some((edge, _)) = force_edge_position(state, army) {
                if let Some(ids) = armies_by_edge.get(&edge) {
                    nearby_ids.extend(ids.iter().copied());
                }
            }
            let target = nearby_ids
                .into_iter()
                .filter_map(|army_id| state.armies.get(&army_id))
                .filter(|hostile| !state.are_allied(army.owner, hostile.owner))
                .filter(|hostile| {
                    hostile
                        .units
                        .iter()
                        .any(|uid| state.units.get(uid).is_some_and(|unit| unit.hp > 0))
                })
                .filter(|hostile| {
                    mobile_artillery
                        || army
                            .attack_target
                            .is_none_or(|target| hostile.location == target)
                })
                .filter_map(|hostile| {
                    let distance = army_distance_km(state, army, hostile)?;
                    (distance <= max_range && distance <= max_radar)
                        .then_some((distance, hostile.location))
                })
                .min();
            Some((army.id, target.map(|(_, province)| province)))
        })
        .collect();
    for (army_id, target) in auto_targets {
        if let Some(army) = state.armies.get_mut(&army_id) {
            army.bombard_target = target;
            if army.movement.is_some() && !army.paused && target.is_some() {
                // Mantém o progresso do trecho e apenas pausa no ponto atual;
                // remover o movimento faria a unidade voltar ao centro anterior.
                army.paused = true;
                army.attack_target = target;
            } else if target.is_none() && army.paused && army.attack_target.is_some() {
                army.attack_target = None;
                army.paused = false;
            }
        }
    }

    // Ataques à distância de artilharia e forças navais contra contatos visíveis.
    let bombardments: Vec<(ArmyId, PlayerId, ProvinceId, ProvinceId, Vec<UnitId>)> = state
        .armies
        .values()
        .filter(|army| army.amphibious == AmphibiousState::OnLand)
        .filter_map(|a| {
            let tgt = a.bombard_target?;
            Some((a.id, a.owner, a.location, tgt, a.units.clone()))
        })
        .collect();
    let mut clear_bombard: Vec<ArmyId> = Vec::new();
    let mut new_impacts: Vec<RangedImpact> = Vec::new();
    for (aid, owner, loc, tgt, members) in bombardments {
        if state
            .armies
            .get(&aid)
            .is_some_and(|army| army.ranged_cooldown_ticks > 0)
        {
            continue;
        }
        let hostile_armies_in_range: Vec<(ArmyId, u32)> = state
            .armies
            .values()
            .filter(|hostile| {
                hostile.location == tgt
                    && !state.are_allied(owner, hostile.owner)
                    && hostile
                        .units
                        .iter()
                        .any(|uid| state.units.get(uid).is_some_and(|unit| unit.hp > 0))
            })
            .filter_map(|hostile| {
                let attacker = state.armies.get(&aid)?;
                army_distance_km(state, attacker, hostile).map(|distance| (hostile.id, distance))
            })
            .collect();
        let distance_km = hostile_armies_in_range
            .iter()
            .map(|(_, distance)| *distance)
            .min()
            .or_else(|| shortest_distance_km(&state.provinces, loc, tgt));
        let max_range = members
            .iter()
            .filter_map(|uid| state.units.get(uid))
            .map(|unit| state.stats_for_unit(unit).attack_range_km)
            .max()
            .unwrap_or(0);
        let valid_pos = distance_km.is_some_and(|distance| max_range > 0 && distance <= max_range);
        if !valid_pos {
            clear_bombard.push(aid);
            continue;
        }
        let ranged_members: Vec<UnitId> = members
            .into_iter()
            .filter(|uid| {
                state.units.get(uid).is_some_and(|unit| {
                    unit.hp > 0
                        && distance_km.is_some_and(|distance| {
                            state.stats_for_unit(unit).attack_range_km >= distance
                        })
                })
            })
            .collect();
        if ranged_members.is_empty() {
            clear_bombard.push(aid);
            continue;
        }
        let hostile_army_ids: BTreeSet<ArmyId> = hostile_armies_in_range
            .iter()
            .filter(|(_, distance)| *distance <= max_range)
            .map(|(army_id, _)| *army_id)
            .collect();
        let hostile_ids: Vec<UnitId> = state
            .armies
            .values()
            .filter(|army| hostile_army_ids.contains(&army.id))
            .flat_map(|army| army.units.iter().copied())
            .filter(|uid| state.units.get(uid).is_some_and(|unit| unit.hp > 0))
            .collect();
        let salvo_damage =
            ranged_salvo_damage(state, owner, &ranged_members, &hostile_ids, &embarked);
        if !salvo_damage.is_empty() {
            let (travel_ticks, interval) =
                ranged_salvo_timing(state, &ranged_members, distance_km.unwrap_or(0));
            let impact_tick = state.tick.saturating_add(travel_ticks.max(1));
            let visual = hostile_armies_in_range
                .iter()
                .min_by_key(|(_, km)| *km)
                .and_then(|(target, _)| state.armies.get(target))
                .zip(state.armies.get(&aid))
                .map(|(target, attacker)| SalvoVisual {
                    launch_tick: state.tick,
                    impact_tick,
                    from: salvo_position(attacker),
                    to: salvo_position(target),
                    coordinates: None,
                });
            new_impacts.push(RangedImpact {
                impact_tick,
                attacker: owner,
                attacker_army: Some(aid),
                target_province: tgt,
                damage: salvo_damage,
                visual,
            });
            if let Some(army) = state.armies.get_mut(&aid) {
                army.ranged_cooldown_ticks = interval;
            }
        }
        let coast_info = state
            .provinces
            .get(&tgt)
            .and_then(|tp| tp.owner.map(|po| (po, tp.name.clone())));
        let hostile_coast = coast_info
            .as_ref()
            .is_some_and(|(po, _)| !state.are_allied(*po, owner));
        if hostile_coast {
            if let Some(tp) = state.provinces.get_mut(&tgt) {
                tp.morale = tp.morale.saturating_sub(m_pen.min(5));
            }
            if let Some((def_owner, pname)) = coast_info {
                let recent = state.players.get(&def_owner).is_some_and(|pl| {
                    pl.intel_reports.iter().any(|r| {
                        r.province == tgt
                            && r.category == "Alerta de Ataque"
                            && state.tick.saturating_sub(r.tick) < 10
                    })
                });
                if !recent {
                    state.push_intel_report(
                        def_owner,
                        tgt,
                        "Alerta de Ataque",
                        false,
                        format!("{pname} está sob ataque inimigo à distância!"),
                    );
                }
            }
        } else if hostile_ids.is_empty() {
            // Alvo tornou-se aliado e não há hostis: encerra bombardeio automaticamente.
            clear_bombard.push(aid);
        }
    }
    for aid in clear_bombard {
        if let Some(a) = state.armies.get_mut(&aid) {
            a.bombard_target = None;
        }
    }
    state.ranged_impacts.extend(new_impacts);
    aggressive_patrol_salvos(state, &embarked);

    // Informa explicitamente a perda do exército; sem isso o marcador apenas
    // desaparecia e uma derrota na estrada parecia teleport ou falha visual.
    let destroyed_armies: Vec<(ArmyId, PlayerId, ProvinceId)> = state
        .armies
        .values()
        .filter(|army| {
            !army.units.is_empty()
                && army
                    .units
                    .iter()
                    .all(|uid| state.units.get(uid).is_none_or(|unit| unit.hp <= 0))
        })
        .map(|army| (army.id, army.owner, army.location))
        .collect();
    for (army, owner, province) in destroyed_armies {
        let place = state
            .provinces
            .get(&province)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("#{province}"));
        state.push_intel_report(
            owner,
            province,
            "Relatório de Combate",
            false,
            format!("Exército #{army} foi destruído em {place}."),
        );
    }

    prune_dead_units_and_empty_armies(state);
}

fn ranged_salvo_damage(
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

fn ranged_salvo_timing(state: &GameState, ranged_members: &[UnitId], distance: u32) -> (u64, u32) {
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
    let travel_ticks = if state.config.legacy_salvo_travel {
        50 + u64::from(distance) * 2
    } else {
        (u64::from(distance) * u64::from(state.config.travel_time_scale.max(1)))
            .div_ceil(u64::from(speed))
    }
    .div_ceil(24);
    (travel_ticks, interval)
}

fn aggressive_patrol_salvos(state: &mut GameState, embarked: &BTreeSet<UnitId>) {
    if !state.config.aggressive_air_patrol {
        return;
    }
    let shooters: Vec<_> = state
        .armies
        .values()
        .filter(|army| {
            army.ranged_cooldown_ticks == 0
                && u64::from(army.id) % 5 == state.tick % 5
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
                unit.hp > 0 && unit.kind != UnitKind::Aircraft && !state.unit_is_stealth(unit)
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
        let margin = range.saturating_mul(9100).min(180_000_000) as i32;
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
                    unit.hp > 0 && unit.kind != UnitKind::Aircraft && !state.unit_is_stealth(unit)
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
