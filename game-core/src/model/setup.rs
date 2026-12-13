//! Construção do estado inicial a partir de mundo, cenário e configuração.

use super::*;

impl GameState {
    pub fn from_data(world: &World, scenario: &Scenario) -> Result<Self, String> {
        Self::from_data_with_config(world, scenario, GameConfig::default())
    }

    pub fn from_data_with_config(
        world: &World,
        scenario: &Scenario,
        config: GameConfig,
    ) -> Result<Self, String> {
        let mut s = GameState {
            config,
            victory_points_target: scenario.victory_points_target,
            ..GameState::default()
        };
        s.next_unit_id = 1;
        s.next_army_id = 1;
        s.next_missile_id = 1;
        let key_vp = s.config.key_province_vp.max(1);
        for wp in &world.provinces {
            let is_sea = wp.is_sea || wp.terrain == Terrain::Sea;
            let is_junction = wp.country == "JCT";
            if is_junction {
                s.road_junctions.insert(wp.id);
            }
            let is_key =
                !is_sea && !is_junction && scenario.key_provinces.iter().any(|c| c == &wp.iso);
            s.provinces.insert(
                wp.id,
                Province {
                    id: wp.id,
                    name: wp.name.clone(),
                    owner: None,
                    terrain: if is_sea { Terrain::Sea } else { wp.terrain },
                    is_sea,
                    neighbors: wp.neighbors.clone(),
                    income: wp.income,
                    buildings: BTreeMap::new(),
                    morale: 100,
                    occupation_ticks: 0,
                    victory_points: if is_sea || is_junction {
                        0
                    } else if is_key {
                        key_vp
                    } else {
                        1
                    },
                    is_key_province: is_key,
                },
            );
        }
        for sp in &scenario.players {
            let mut cores = BTreeSet::new();
            let mut first_prov: Option<ProvinceId> = None;
            let mut explicit_cap: Option<ProvinceId> = None;
            for code in &sp.provinces {
                let matches: Vec<(ProvinceId, &str)> = world
                    .provinces
                    .iter()
                    .filter(|p| {
                        !p.is_sea
                            && !s.road_junctions.contains(&p.id)
                            && (&p.iso == code || &p.country == code)
                    })
                    .map(|p| (p.id, p.iso.as_str()))
                    .collect();
                if matches.is_empty() {
                    return Err(format!("'{code}' não existe no mapa"));
                }
                for (id, iso) in matches {
                    let prov = s
                        .provinces
                        .get_mut(&id)
                        .ok_or_else(|| format!("província {id} ausente"))?;
                    if prov.owner.is_some() {
                        return Err(format!("'{code}' inclui província que já tem dono"));
                    }
                    prov.owner = Some(sp.id);
                    if let Some(m) = sp.resource_multipliers {
                        let scale = |v: i64, pct: u16| -> i64 {
                            if v <= 0 {
                                0
                            } else {
                                ((v * i64::from(pct.clamp(25, 300)) + 50) / 100).max(1)
                            }
                        };
                        prov.income.money = scale(prov.income.money, m.money_pct);
                        prov.income.metal = scale(prov.income.metal, m.metal_pct);
                        prov.income.oil = scale(prov.income.oil, m.oil_pct);
                    }
                    Self::seed_starting_buildings(prov, &s.config);
                    if first_prov.is_none() {
                        first_prov = Some(id);
                    }
                    if sp.capital.as_deref() == Some(iso) {
                        explicit_cap = Some(id);
                    }
                    cores.insert(id);
                }
            }
            let capital = explicit_cap.or(first_prov);
            if let Some(cap_id) = capital {
                if let Some(prov) = s.provinces.get_mut(&cap_id) {
                    prov.is_key_province = true;
                    prov.victory_points = key_vp;
                }
            }
            let researched_techs: BTreeSet<String> = sp
                .starting_techs
                .iter()
                .filter(|id| s.config.tech(id).is_some())
                .cloned()
                .collect();
            let research_speed_pct = if sp.research_speed_pct == 0 {
                100
            } else {
                sp.research_speed_pct.clamp(50, 250)
            };
            s.players.insert(
                sp.id,
                Player {
                    id: sp.id,
                    name: sp.name.clone(),
                    resources: s.config.starting_resources,
                    fuel_ground: 72_000,
                    fuel_aviation: 25_000,
                    fuel_ground_credit_ml: 0,
                    fuel_aviation_credit_ml: 0,
                    ordnance: Default::default(),
                    refining: RefiningSettings::default(),
                    core_provinces: cores,
                    researched_techs,
                    active_research: None,
                    research_speed_pct,
                    recon_reveals: BTreeMap::new(),
                    intel_reports: Vec::new(),
                },
            );
            let mut initial_units: Vec<(UnitKind, Option<&str>)> =
                sp.starting_units.iter().map(|&kind| (kind, None)).collect();
            for id in &sp.starting_unit_models {
                let definition = s.config.unit_definitions.get(id).ok_or_else(|| {
                    format!(
                        "{}: modelo inicial de tropa '{id}' não existe no catálogo",
                        sp.name
                    )
                })?;
                initial_units.push((definition.kind, Some(id.as_str())));
            }
            if let Some(cap) = capital.filter(|_| !initial_units.is_empty()) {
                let mut members_by_domain = BTreeMap::<UnitDomain, Vec<UnitId>>::new();
                for (kind, model) in initial_units {
                    let uid = s.next_unit_id;
                    s.next_unit_id += 1;
                    let hp = s.config.definition_stats(model, kind).max_hp;
                    s.units.insert(
                        uid,
                        Unit {
                            id: uid,
                            owner: sp.id,
                            kind,
                            hp,
                            location: cap,
                            movement: None,
                            supplied: true,
                        },
                    );
                    if let Some(model) = model {
                        s.unit_definitions.insert(uid, model.to_string());
                    }
                    members_by_domain
                        .entry(kind.domain())
                        .or_default()
                        .push(uid);
                }
                if members_by_domain.contains_key(&UnitDomain::Air) {
                    let max_hp = s.config.building(BuildingKind::Airbase).max_hp;
                    s.provinces
                        .get_mut(&cap)
                        .unwrap()
                        .buildings
                        .entry(BuildingKind::Airbase)
                        .or_insert(BuildingInstance {
                            kind: BuildingKind::Airbase,
                            hp: max_hp,
                            max_hp,
                        });
                }
                for (domain, units) in members_by_domain {
                    let aid = s.next_army_id.max(1);
                    s.next_army_id = aid + 1;
                    s.armies.insert(
                        aid,
                        Army {
                            id: aid,
                            owner: sp.id,
                            location: cap,
                            units,
                            movement: None,
                            previous_location: None,
                            supplied: true,
                            stance: ArmyStance::Normal,
                            paused: false,
                            attack_target: None,
                            home_base: (domain == UnitDomain::Air).then_some(cap),
                            air_mission: None,
                            repeat_air_strike_target: None,
                            repeat_air_patrol_point: None,
                            patrol_waypoints: Default::default(),
                            bombard_target: None,
                            amphibious: AmphibiousState::OnLand,
                            embark_canceling: false,
                            refuel_ticks_left: 0,
                            aa_cooldown: 0,
                            ranged_cooldown_ticks: 0,
                            keep_separate: false,
                        },
                    );
                }
            }
        }
        s.apply_single_province_head_start();
        Ok(s)
    }

    fn apply_single_province_head_start(&mut self) {
        let cycles = i64::from(self.config.single_province_head_start_hours) * 3600
            / i64::try_from(self.config.income_interval.max(1)).unwrap_or(i64::MAX);
        if cycles == 0 {
            return;
        }

        let (income, upkeep) = crate::engine::province_income_and_unit_upkeep(self);
        let net = |id| {
            let g = income.get(&id).copied().unwrap_or_default();
            let u = upkeep.get(&id).copied().unwrap_or_default();
            [g.money - u.money, g.metal - u.metal, g.oil - u.oil]
        };
        let mut reference = [Vec::new(), Vec::new(), Vec::new()];
        for player in self
            .players
            .values()
            .filter(|player| player.core_provinces.len() > 1)
        {
            for (values, rate) in reference.iter_mut().zip(net(player.id)) {
                values.push(rate);
            }
        }
        if reference[0].is_empty() {
            return;
        }

        let median = reference.map(|mut rates| {
            rates.sort_unstable();
            let mid = rates.len() / 2;
            (rates[(rates.len() - 1) / 2] + rates[mid]) / 2
        });
        for player in self
            .players
            .values_mut()
            .filter(|player| player.core_provinces.len() == 1)
        {
            let [money, metal, oil] = net(player.id);
            let bonus = |reference: i64, rate: i64| {
                reference.saturating_sub(rate).max(0).saturating_mul(cycles)
            };
            player.resources.add(Resources {
                money: bonus(median[0], money),
                metal: bonus(median[1], metal),
                oil: bonus(median[2], oil),
            });
        }
    }
}
