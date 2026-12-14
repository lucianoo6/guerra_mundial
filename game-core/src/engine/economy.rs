//! Abastecimento, economia, construção, pesquisa e produção.

use super::*;

/// Conjunto de províncias com linha de suprimento ativa para o jogador.
pub(super) fn supplied_provinces(
    state: &GameState,
    player: PlayerId,
    contested: &BTreeSet<ProvinceId>,
) -> BTreeSet<ProvinceId> {
    supply_network(state, player, contested, None)
}

pub(crate) fn supply_network(
    state: &GameState,
    player: PlayerId,
    contested: &BTreeSet<ProvinceId>,
    visible_buildings: Option<&BTreeSet<ProvinceId>>,
) -> BTreeSet<ProvinceId> {
    let knows_buildings = |id| visible_buildings.is_none_or(|known| known.contains(&id));
    let mut seeds: Vec<ProvinceId> = state
        .players
        .get(&player)
        .map(|pl| {
            pl.core_provinces
                .iter()
                .copied()
                .filter(|pid| {
                    !contested.contains(pid)
                        && state
                            .provinces
                            .get(pid)
                            .is_some_and(|p| p.owner == Some(player))
                })
                .collect()
        })
        .unwrap_or_default();

    // Depósitos de suprimento operacionais (J5) atuam como centros avançados de abastecimento.
    for p in state.provinces.values() {
        if p.owner == Some(player) && !contested.contains(&p.id) && knows_buildings(p.id) {
            let has_hub = p
                .buildings
                .values()
                .any(|b| b.hp > 0 && state.config.building(b.kind).is_supply_hub);
            if has_hub && !seeds.contains(&p.id) {
                seeds.push(p.id);
            }
        }
    }

    // Fallback caso o jogador tenha perdido todas as províncias iniciais.
    if seeds.is_empty() {
        seeds = state
            .provinces
            .values()
            .filter(|p| p.owner == Some(player) && !contested.contains(&p.id))
            .map(|p| p.id)
            .collect();
    }

    let max_id = state.provinces.keys().next_back().copied().unwrap_or(0) as usize;
    let mut visited = vec![false; max_id + 1];
    let mut reached = BTreeSet::new();
    let mut queue = VecDeque::new();
    for s in seeds {
        let idx = s as usize;
        if idx <= max_id && !visited[idx] {
            visited[idx] = true;
            reached.insert(s);
            queue.push_back(s);
        }
    }
    while let Some(cur) = queue.pop_front() {
        let Some(p) = state.provinces.get(&cur) else {
            continue;
        };
        let cur_has_port =
            !p.is_sea && knows_buildings(p.id) && p.has_operational_building(BuildingKind::Port);
        for nb in &p.neighbors {
            let nb_idx = nb.id as usize;
            if nb_idx > max_id || visited[nb_idx] || contested.contains(&nb.id) {
                continue;
            }
            let Some(np) = state.provinces.get(&nb.id) else {
                continue;
            };
            let can_propagate = if np.is_sea {
                // Suprimento marítimo propaga a partir de Porto operacional ou entre zonas marítimas livres.
                p.is_sea || cur_has_port
            } else if p.is_sea {
                // Do mar para terra: exige província aliada com Porto operacional.
                np.owner.is_some_and(|o| state.are_allied(player, o))
                    && knows_buildings(np.id)
                    && np.has_operational_building(BuildingKind::Port)
            } else {
                // Entroncamentos conectam os trechos entre províncias aliadas.
                state.road_junctions.contains(&np.id)
                    || np.owner.is_some_and(|o| state.are_allied(player, o))
            };
            if can_propagate {
                visited[nb_idx] = true;
                reached.insert(nb.id);
                queue.push_back(nb.id);
            }
        }
    }
    reached
}

pub(crate) fn location_has_supply(
    provinces: &BTreeMap<ProvinceId, Province>,
    network: &BTreeSet<ProvinceId>,
    location: ProvinceId,
) -> bool {
    network.contains(&location)
        || provinces
            .get(&location)
            .is_some_and(|p| p.neighbors.iter().any(|nb| network.contains(&nb.id)))
}

pub(crate) fn province_income_and_unit_upkeep(
    state: &GameState,
) -> (BTreeMap<PlayerId, Resources>, BTreeMap<PlayerId, Resources>) {
    let mut gains: BTreeMap<PlayerId, Resources> = BTreeMap::new();
    for p in state.provinces.values() {
        if p.is_sea {
            continue;
        }
        if let Some(owner) = p.owner {
            let mut raw = p.income;
            for b in p.buildings.values() {
                if b.hp > 0 {
                    raw.add(state.config.building(b.kind).income_bonus);
                }
            }
            // J8: renda efetiva escalada pela moral local (e reduzida pela metade sob ocupação).
            // Usa arredondamento para o inteiro mais próximo para não zerar províncias com renda 1.
            let morale_pct = i64::from(p.morale.max(10));
            let occ_div = if p.occupation_ticks > 0 { 200 } else { 100 };
            let scaled = Resources {
                money: (raw.money * morale_pct + occ_div / 2) / occ_div,
                metal: (raw.metal * morale_pct + occ_div / 2) / occ_div,
                oil: ((raw.oil * morale_pct + occ_div / 2) / occ_div).saturating_mul(1_000),
            };
            gains.entry(owner).or_default().add(scaled);
        }
    }

    let mut upkeeps: BTreeMap<PlayerId, Resources> = BTreeMap::new();
    for u in state.units.values() {
        let mut up = state.stats_for_unit(u).upkeep;
        // Combustível é gasto durante deslocamentos, não como manutenção passiva.
        up.oil = 0;
        upkeeps.entry(u.owner).or_default().add(up);
    }

    (gains, upkeeps)
}

pub(super) fn economy_and_supply(state: &mut GameState) {
    let interval = state.config.income_interval.max(1);
    if !state.tick.is_multiple_of(interval) {
        return;
    }

    let (gains, upkeeps) = province_income_and_unit_upkeep(state);
    let mut upkeep_shortfall: BTreeSet<PlayerId> = BTreeSet::new();
    let player_ids: Vec<PlayerId> = state.players.keys().copied().collect();
    let refining_caps: BTreeMap<PlayerId, RefiningCapabilities> = player_ids
        .iter()
        .map(|&pid| (pid, state.refining_capabilities_for(pid)))
        .collect();
    let refining_cfg = state.config.refining.clone();
    for (&pid, pl) in state.players.iter_mut() {
        if let Some(g) = gains.get(&pid) {
            pl.resources.add(*g);
        }
        if let Some(up) = upkeeps.get(&pid) {
            if !pl.resources.sub_upkeep(up) {
                upkeep_shortfall.insert(pid);
            }
        }
        // Refino automático: consome diretamente do estoque de petróleo bruto (até `barrels_per_cycle`),
        // preservando uma reserva estratégica mínima de 10 barris para indústria/pesquisa.
        if let Some(&caps) = refining_caps.get(&pid) {
            let eff_g = if pl.refining.auto_ground {
                i64::from(pl.refining.ground_rate_pct.min(100))
            } else {
                0
            };
            let eff_a = if pl.refining.auto_aviation && caps.can_aviation {
                i64::from(pl.refining.aviation_rate_pct.min(100))
            } else {
                0
            };
            let eff_b = if pl.refining.auto_byproducts && caps.can_byproducts {
                i64::from(pl.refining.byproducts_rate_pct.min(100))
            } else {
                0
            };
            let max_rate = eff_g.max(eff_a).max(eff_b);
            if max_rate > 0 {
                let lpb = i64::from(caps.liters_per_barrel);
                let max_batch =
                    lpb.saturating_mul(i64::from(refining_cfg.barrels_per_cycle.max(1)));
                let desired_crude = (max_batch.saturating_mul(max_rate)) / 100;
                let strategic_reserve = lpb.saturating_mul(10);
                let available_stock = pl.resources.oil.saturating_sub(strategic_reserve).max(0);
                let crude = desired_crude.min(available_stock);
                if crude > 0 {
                    pl.resources.oil -= crude;
                    if eff_g > 0 {
                        let g_liters = (crude
                            .saturating_mul(i64::from(caps.ground_pct))
                            .saturating_mul(eff_g))
                            / (100 * max_rate);
                        pl.fuel_ground = pl.fuel_ground.saturating_add(g_liters);
                    }
                    if eff_a > 0 {
                        let a_liters = (crude
                            .saturating_mul(i64::from(caps.aviation_pct))
                            .saturating_mul(eff_a))
                            / (100 * max_rate);
                        pl.fuel_aviation = pl.fuel_aviation.saturating_add(a_liters);
                    }
                    if eff_b > 0 {
                        let by_liters = (crude
                            .saturating_mul(i64::from(caps.byproducts_pct))
                            .saturating_mul(eff_b))
                            / (100 * max_rate);
                        let money_gain = by_liters
                            .saturating_mul(i64::from(refining_cfg.byproduct_money_per_liter_milli))
                            .saturating_mul(100 + i64::from(caps.byproduct_bonus_pct))
                            / 100_000;
                        pl.resources.money = pl.resources.money.saturating_add(money_gain);
                    }
                }
            }
        }
    }

    // Atualiza linha de suprimento por exército (e unidades soltas legadas) e aplica atrito.
    let contested = contested_provinces(state);

    // J8: recupera moral em províncias pacíficas cujo dono não está falido.
    let rec = state.config.morale_recovery_per_interval;
    if rec > 0 {
        for p in state.provinces.values_mut() {
            if !p.is_sea && !contested.contains(&p.id) {
                if let Some(owner) = p.owner {
                    if !upkeep_shortfall.contains(&owner) {
                        p.morale = p.morale.saturating_add(rec).min(100);
                    }
                }
            }
        }
    }
    let mut supply_nets: BTreeMap<PlayerId, BTreeSet<ProvinceId>> = BTreeMap::new();
    for &pid in state.players.keys() {
        supply_nets.insert(pid, supplied_provinces(state, pid, &contested));
    }

    let is_supplied = |owner: PlayerId, loc: ProvinceId| -> bool {
        if let Some(net) = supply_nets.get(&owner) {
            location_has_supply(&state.provinces, net, loc)
        } else {
            false
        }
    };

    let attrition = state.config.unsupplied_attrition;
    let heal = state.config.base_heal_per_interval;
    state
        .recovery_blocked_until
        .retain(|id, until| *until > state.tick && state.units.contains_key(id));
    let mut in_army: BTreeSet<UnitId> = BTreeSet::new();
    let army_updates: Vec<(ArmyId, PlayerId, ProvinceId, bool, bool, Vec<UnitId>)> = state
        .armies
        .values()
        .map(|a| {
            (
                a.id,
                a.owner,
                a.location,
                is_supplied(a.owner, a.location),
                a.movement.is_none() && a.air_mission.is_none() && !contested.contains(&a.location),
                a.units.clone(),
            )
        })
        .collect();

    for (aid, owner, loc, sup, can_heal_pos, members) in army_updates {
        if let Some(a) = state.armies.get_mut(&aid) {
            a.supplied = sup;
        }
        let prov_ref = state.provinces.get(&loc);
        let land_base_ok = prov_ref.is_some_and(|p| {
            !p.is_sea
                && p.owner.is_some_and(|o| state.are_allied(owner, o))
                && (p.has_operational_building(BuildingKind::SupplyDepot)
                    || state
                        .players
                        .get(&owner)
                        .is_some_and(|pl| pl.core_provinces.contains(&loc)))
        });
        let air_base_ok = prov_ref.is_some_and(|p| {
            !p.is_sea
                && p.owner.is_some_and(|o| state.are_allied(owner, o))
                && p.has_operational_building(BuildingKind::Airbase)
        });
        let naval_base_ok = prov_ref.is_some_and(|p| {
            if !p.is_sea {
                p.owner.is_some_and(|o| state.are_allied(owner, o))
                    && p.has_operational_building(BuildingKind::Port)
            } else {
                p.neighbors.iter().any(|nb| {
                    state.provinces.get(&nb.id).is_some_and(|np| {
                        !np.is_sea
                            && np.owner.is_some_and(|o| state.are_allied(owner, o))
                            && np.has_operational_building(BuildingKind::Port)
                    })
                })
            }
        });
        for uid in members {
            in_army.insert(uid);
            let max_hp = state
                .units
                .get(&uid)
                .map(|unit| state.stats_for_unit(unit).max_hp)
                .unwrap_or(0);
            if let Some(u) = state.units.get_mut(&uid) {
                u.supplied = sup;
                if !sup && attrition > 0 {
                    u.hp -= attrition;
                } else if sup
                    && can_heal_pos
                    && heal > 0
                    && !state.recovery_blocked_until.contains_key(&uid)
                {
                    let base_ok = match u.kind.domain() {
                        UnitDomain::Land => land_base_ok,
                        UnitDomain::Naval => naval_base_ok,
                        UnitDomain::Air => air_base_ok,
                    };
                    if base_ok && u.hp < max_hp {
                        u.hp = (u.hp + heal).min(max_hp);
                    }
                }
            }
        }
    }

    // Compatibilidade para unidades criadas fora de exército em testes legados.
    let loose_updates: Vec<(UnitId, bool)> = state
        .units
        .values()
        .filter(|u| !in_army.contains(&u.id))
        .map(|u| (u.id, is_supplied(u.owner, u.location)))
        .collect();
    for (uid, sup) in loose_updates {
        if let Some(u) = state.units.get_mut(&uid) {
            u.supplied = sup;
            if !sup && attrition > 0 {
                u.hp -= attrition;
            }
        }
    }

    prune_dead_units_and_empty_armies(state);
}

pub(super) fn construction(state: &mut GameState) {
    // Cancela obras cuja província foi perdida para outro jogador.
    state.constructions.retain(|c| {
        state
            .provinces
            .get(&c.province)
            .is_some_and(|p| p.owner == Some(c.owner))
    });
    for c in state.constructions.iter_mut() {
        c.ticks_left = c.ticks_left.saturating_sub(1);
    }
    let orders = std::mem::take(&mut state.constructions);
    let (ready, pending): (Vec<_>, Vec<_>) = orders.into_iter().partition(|o| o.ticks_left == 0);
    state.constructions = pending;
    for o in ready {
        let max_hp = state.config.building(o.kind).max_hp;
        if let Some(prov) = state.provinces.get_mut(&o.province) {
            if prov.owner == Some(o.owner) {
                prov.buildings.insert(
                    o.kind,
                    BuildingInstance {
                        kind: o.kind,
                        hp: max_hp,
                        max_hp,
                    },
                );
            }
        }
    }
}

pub(super) fn research(state: &mut GameState) {
    for pl in state.players.values_mut() {
        let finished_id = if let Some(ref mut order) = pl.active_research {
            order.ticks_left = order.ticks_left.saturating_sub(1);
            if order.ticks_left == 0 {
                Some(order.tech_id.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(tid) = finished_id {
            pl.researched_techs.insert(tid);
            pl.active_research = None;
        }
    }
}

pub(super) fn production(state: &mut GameState) {
    // Cancela ordens de produção em províncias perdidas pelo dono.
    state.production.retain(|o| {
        state
            .provinces
            .get(&o.province)
            .is_some_and(|p| p.owner == Some(o.owner))
    });
    for o in state.production.iter_mut() {
        o.ticks_left = o.ticks_left.saturating_sub(1);
    }
    let orders = std::mem::take(&mut state.production);
    let (ready, pending): (Vec<_>, Vec<_>) = orders.into_iter().partition(|o| o.ticks_left == 0);
    state.production = pending;
    for o in ready {
        let stats = state
            .config
            .definition_stats(o.definition_id.as_deref(), o.kind);
        let can_spawn = state.provinces.get(&o.province).is_some_and(|p| {
            p.owner == Some(o.owner)
                && stats
                    .required_building
                    .is_none_or(|req| p.has_operational_building(req))
        });
        if !can_spawn {
            continue;
        }
        let id = state.next_unit_id;
        state.next_unit_id += 1;
        let max_hp = stats.max_hp;
        let unit = Unit {
            id,
            owner: o.owner,
            kind: o.kind,
            hp: max_hp,
            location: o.province,
            movement: None,
            supplied: true,
        };
        if let Some(definition_id) = o.definition_id {
            state.unit_definitions.insert(id, definition_id);
        }
        state.spawn_army_for_unit(unit);
    }
}
