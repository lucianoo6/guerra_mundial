use super::*;
use crate::commands::army_edge_ticks_for_player;
use crate::commands::{apply, Command, CommandError};

fn run(s: &mut GameState, n: u32) {
    for _ in 0..n {
        tick(s);
    }
}

fn resolve_next_ranged_impact(s: &mut GameState) {
    let impact_tick = s
        .ranged_impacts
        .iter()
        .map(|impact| impact.impact_tick)
        .min()
        .expect("uma salva deve estar em voo");
    while s.tick <= impact_tick {
        tick(s);
    }
}

#[test]
fn save_antigo_separa_exercito_misto_por_dominio() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    let land = s.spawn_army_for_unit(Unit {
        id: 100,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.units.insert(
        101,
        Unit {
            id: 101,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        },
    );
    s.armies.get_mut(&land).unwrap().units.push(101);

    tick(&mut s);

    let same_owner: Vec<&Army> = s.armies.values().filter(|a| a.owner == 1).collect();
    assert_eq!(same_owner.len(), 2);
    assert_eq!(s.armies[&land].units, vec![100]);
    let air = same_owner
        .iter()
        .find(|a| a.units == vec![101])
        .expect("aeronave deve ganhar um exército separado");
    assert_ne!(air.id, land);
    assert_eq!(air.location, 1);
    assert_eq!(air.home_base, Some(1));
}

#[test]
fn formar_exercito_nao_aceita_dominios_diferentes() {
    let mut s = GameState::demo();
    let land = Unit {
        id: 100,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    };
    let air = Unit {
        id: 101,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    };
    s.units.insert(land.id, land);
    s.units.insert(air.id, air);

    assert_eq!(
        apply(
            &mut s,
            1,
            Command::FormArmy {
                units: vec![100, 101]
            }
        ),
        Err(CommandError::InvalidTarget)
    );
}

#[test]
fn esquadroes_aereos_se_fundem_em_exercito_real_ao_pousar() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 100,
            max_hp: 100,
        },
    );

    for uid in [100, 101] {
        let aid = s.spawn_army_for_unit(Unit {
            id: uid,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        });
        let movement = Movement::new(VecDeque::from([1]), 1, false);
        let army = s.armies.get_mut(&aid).unwrap();
        army.movement = Some(movement.clone());
        army.air_mission = Some(AirMission {
            kind: AirMissionKind::Strike,
            home_base: 1,
            target: 2,
            returning: true,
            point: None,
            sortie: None,
            leg_origin: None,
            patrol_fuel_ticks: 0,
            intercept_cooldown_ticks: 0,
        });
        s.units.get_mut(&uid).unwrap().movement = Some(movement);
    }

    tick(&mut s);

    let air_armies: Vec<&Army> = s
        .armies
        .values()
        .filter(|army| {
            army.owner == 1
                && army
                    .units
                    .iter()
                    .all(|uid| s.units[uid].kind == UnitKind::Aircraft)
        })
        .collect();
    assert_eq!(air_armies.len(), 1);
    assert_eq!(air_armies[0].units, vec![100, 101]);
    assert_eq!(air_armies[0].location, 1);
    assert!(air_armies[0].refuel_ticks_left > 0);
}

#[test]
fn relatorio_de_baixa_mostra_alvo_e_hp_perdido() {
    let mut s = GameState::demo();
    let attacker = s.spawn_army_for_unit(Unit {
        id: 920,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    let defender = s.spawn_army_for_unit(Unit {
        id: 921,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 1,
        location: 1,
        movement: None,
        supplied: true,
    });
    apply_combat_damage(&mut s, 921, 1, 1, [(1, Some(attacker))]);
    prune_dead_units_and_empty_armies(&mut s);
    let losses: Vec<_> = s.players[&2]
        .intel_reports
        .iter()
        .filter(|r| r.category == "Baixa Própria")
        .collect();
    assert_eq!(losses.len(), 1);
    assert_eq!(
        losses[0].detail,
        format!("#921 · Infantaria · Exército #{defender} · −1 HP")
    );
    assert!(s.players[&1]
        .intel_reports
        .iter()
        .any(|report| report.category == "Baixa Inimiga" && report.detail == losses[0].detail));
}

#[test]
fn bombardeio_reinicia_a_espera_para_recuperar_hp() {
    let mut s = GameState::demo();
    s.config.income_interval = 60;
    s.config.base_heal_per_interval = 5;
    s.config.combat_recovery_delay_ticks = 300;
    s.spawn_army_for_unit(Unit {
        id: 912,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    apply_combat_damage(&mut s, 912, 10, 1, [(2, None)]);
    s.tick = 240;
    economy_and_supply(&mut s);
    assert_eq!(s.units[&912].hp, 90);
    apply_combat_damage(&mut s, 912, 10, 1, [(2, None)]);
    s.tick = 300;
    economy_and_supply(&mut s);
    assert_eq!(s.units[&912].hp, 80);
    s.tick = 540;
    economy_and_supply(&mut s);
    assert_eq!(s.units[&912].hp, 85);
}

#[test]
fn renda_e_paga_a_cada_intervalo() {
    let mut s = GameState::demo();
    run(&mut s, INCOME_INTERVAL as u32);
    assert_eq!(s.players[&1].resources.money, 1050);
}

#[test]
fn bot_so_encomenda_modelo_do_catalogo_quando_pode_pagar() {
    let mut state = GameState::demo();
    let player = 1;
    let definition_id = "infantaria-teste".to_string();
    let stats = state.config.unit(UnitKind::Infantry).clone();
    let cost = stats.cost;
    state.config.unit_definitions.insert(
        definition_id.clone(),
        crate::config::UnitDefinition {
            id: definition_id.clone(),
            name: "Infantaria de teste".into(),
            kind: UnitKind::Infantry,
            stats,
        },
    );
    state.players.get_mut(&player).unwrap().resources = Resources::default();
    assert!(!crate::bot::decide_bot_commands(&state, player)
        .iter()
        .any(|command| matches!(command, Command::ProduceUnit { .. })));

    state.players.get_mut(&player).unwrap().resources = cost;
    let mut orders = crate::bot::decide_bot_commands(&state, player)
        .into_iter()
        .filter(|command| matches!(command, Command::ProduceUnit { .. }));
    apply(
        &mut state,
        player,
        orders.next().expect("bot deve encomendar uma tropa"),
    )
    .unwrap();
    assert!(orders.next().is_none());
    assert_eq!(state.players[&player].resources, Resources::default());
    assert_eq!(state.production.len(), 1);
    assert_eq!(
        state.production[0].definition_id.as_deref(),
        Some(definition_id.as_str())
    );
}

#[test]
fn producao_cria_unidade_e_cobra_custo() {
    let mut s = GameState::demo();
    apply(
        &mut s,
        1,
        Command::Produce {
            province: 1,
            kind: UnitKind::Infantry,
        },
    )
    .unwrap();
    assert_eq!(s.players[&1].resources.money, 900);
    let build = s.config.unit(UnitKind::Infantry).build_ticks;
    run(&mut s, build);
    assert_eq!(s.units.len(), 1);
}

#[test]
fn unidade_especifica_usa_atributos_proprios_sem_quebrar_categoria() {
    let mut s = GameState::demo();
    let mut stats = s.config.unit(UnitKind::Infantry).clone();
    stats.cost = Resources {
        money: 7,
        metal: 0,
        oil: 0,
    };
    stats.max_hp = 333;
    stats.build_ticks = 1;
    s.config.unit_definitions.insert(
        "infantaria-teste".into(),
        crate::UnitDefinition {
            id: "infantaria-teste".into(),
            name: "Infantaria Teste".into(),
            kind: UnitKind::Infantry,
            stats,
        },
    );
    apply(
        &mut s,
        1,
        Command::ProduceUnit {
            province: 1,
            definition_id: "infantaria-teste".into(),
        },
    )
    .unwrap();
    assert_eq!(s.players[&1].resources.money, 993);
    tick(&mut s);
    let unit = s.units.values().find(|unit| unit.hp == 333).unwrap();
    assert_eq!(unit.kind, UnitKind::Infantry);
    assert_eq!(s.unit_definition_id(unit.id), Some("infantaria-teste"));
}

#[test]
fn nao_produz_em_provincia_alheia() {
    let mut s = GameState::demo();
    let r = apply(
        &mut s,
        1,
        Command::Produce {
            province: 4,
            kind: UnitKind::Infantry,
        },
    );
    assert_eq!(r, Err(CommandError::NotYourProvince));
}

#[test]
fn unidade_anda_e_conquista() {
    let mut s = GameState::demo();
    apply(
        &mut s,
        1,
        Command::Produce {
            province: 1,
            kind: UnitKind::Infantry,
        },
    )
    .unwrap();
    let build = s.config.unit(UnitKind::Infantry).build_ticks;
    run(&mut s, build);
    apply(&mut s, 1, Command::Move { unit: 1, to: 3 }).unwrap();
    let leg = s.config.unit(UnitKind::Infantry).travel_ticks(400, false);
    run(&mut s, leg * 2);
    assert_eq!(s.units[&1].location, 3);
    assert_eq!(s.provinces[&2].owner, Some(1));
    assert_eq!(s.provinces[&3].owner, Some(1));
}

#[test]
fn unidade_lenta_leva_mais_ticks_que_rapida_na_mesma_rota() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    s.units.insert(
        1,
        Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: s.config.unit(UnitKind::Infantry).max_hp,
            location: 1,
            movement: None,
            supplied: true,
        },
    );
    s.units.insert(
        2,
        Unit {
            id: 2,
            owner: 1,
            kind: UnitKind::Tank,
            hp: s.config.unit(UnitKind::Tank).max_hp,
            location: 1,
            movement: None,
            supplied: true,
        },
    );
    apply(&mut s, 1, Command::Move { unit: 1, to: 3 }).unwrap();
    apply(&mut s, 1, Command::Move { unit: 2, to: 3 }).unwrap();

    // 2 arestas de 400 km: Tanque leva 4 ticks (2+2), Infantaria leva 8 ticks (4+4).
    run(&mut s, 4);
    assert_eq!(s.units[&2].location, 3);
    assert_eq!(s.units[&1].location, 2);

    run(&mut s, 4);
    assert_eq!(s.units[&1].location, 3);
}

#[test]
fn dijkstra_minimiza_tempo_e_nao_numero_de_saltos() {
    let income = Resources::default();
    let nb = |id, km| Neighbor { id, km, sea: false };
    let mut s = GameState::default();
    for (id, neighbors) in [
        (1, vec![nb(3, 1000), nb(2, 150)]),
        (2, vec![nb(1, 150), nb(3, 150)]),
        (3, vec![nb(1, 1000), nb(2, 150)]),
    ] {
        s.provinces.insert(
            id,
            Province {
                id,
                name: format!("P{id}"),
                owner: Some(1),
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors,
                income,
                buildings: BTreeMap::new(),
                morale: 100,
                occupation_ticks: 0,
                victory_points: 1,
                is_key_province: false,
            },
        );
    }
    let path =
        crate::commands::find_path(&s.provinces, 1, 3, UnitKind::Infantry, &s.config).unwrap();
    assert_eq!(path.into_iter().collect::<Vec<_>>(), vec![2, 3]);
}

#[test]
fn combate_causa_dano_aos_dois_lados() {
    let mut s = GameState::demo();
    for (id, owner) in [(1u64, 1u32), (2, 2)] {
        s.units.insert(
            id,
            Unit {
                id,
                owner,
                kind: UnitKind::Infantry,
                hp: 100,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
    }
    tick(&mut s);
    assert!(s.units[&1].hp < 100);
    assert!(s.units[&2].hp < 100);
}

#[test]
fn contra_ataque_artilharia_causa_mais_dano_em_tanque_que_infantaria() {
    let mut s1 = GameState::demo();
    s1.units.insert(
        1,
        Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Artillery,
            hp: 90,
            location: 2,
            movement: None,
            supplied: true,
        },
    );
    s1.units.insert(
        2,
        Unit {
            id: 2,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        },
    );
    tick(&mut s1);
    let dmg_by_artillery = 200 - s1.units[&2].hp;

    let mut s2 = GameState::demo();
    s2.units.insert(
        1,
        Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        },
    );
    s2.units.insert(
        2,
        Unit {
            id: 2,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        },
    );
    tick(&mut s2);
    let dmg_by_infantry = 200 - s2.units[&2].hp;

    assert!(dmg_by_artillery > dmg_by_infantry * 5);
}

#[test]
fn retirada_desengaja_unidade_em_combate() {
    let mut s = GameState::demo();
    s.units.insert(
        1,
        Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        },
    );
    s.units.insert(
        2,
        Unit {
            id: 2,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        },
    );

    // Movimento normal fica bloqueado enquanto há inimigo na província.
    apply(&mut s, 1, Command::Move { unit: 1, to: 1 }).unwrap();
    run(&mut s, 2);
    assert_eq!(s.units[&1].location, 2);

    // Retirada tática para província adjacente segura (1) funciona.
    apply(&mut s, 1, Command::Retreat { unit: 1, to: 1 }).unwrap();
    run(&mut s, 2);
    assert_eq!(s.units[&1].location, 1);
}

#[test]
fn unidade_cercada_perde_suprimento_e_sofre_atrito() {
    let mut s = GameState::demo();
    // Jogador 1 está apenas na província 1; colocamos unidade dele isolada na província 3
    // (sem adjacência a províncias supridas de J1).
    s.units.insert(
        1,
        Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 3,
            movement: None,
            supplied: true,
        },
    );
    // Bloqueia província 2 com inimigo para garantir isolamento.
    s.provinces.get_mut(&2).unwrap().owner = Some(2);
    run(&mut s, INCOME_INTERVAL as u32);
    assert!(!s.units[&1].supplied);
    assert!(s.units[&1].hp < 100);
}

#[test]
fn petroleo_so_e_consumido_em_movimento_e_retomada_e_automatica() {
    let mut s = GameState::demo();
    for province in s.provinces.values_mut() {
        province.income.oil = 0;
    }
    s.players.get_mut(&1).unwrap().fuel_ground = 0;
    let army = s.spawn_army_for_unit(Unit {
        id: 701,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });

    apply(&mut s, 1, Command::MoveArmy { army, to: 2 }).unwrap();
    let before = s.armies[&army].movement.as_ref().unwrap().ticks_left;
    tick(&mut s);
    assert_eq!(
        s.armies[&army].movement.as_ref().unwrap().ticks_left,
        before
    );

    s.players.get_mut(&1).unwrap().fuel_ground = 1_000;
    tick(&mut s);
    assert!(s.armies[&army].movement.as_ref().unwrap().ticks_left < before);
    assert!(s.players[&1].fuel_ground < 1_000);

    if let Some(a) = s.armies.get_mut(&army) {
        a.movement = None;
    }
    s.units.get_mut(&701).unwrap().movement = None;
    let stopped_fuel = s.players[&1].fuel_ground;
    s.players.get_mut(&1).unwrap().resources.oil = 0;
    run(&mut s, INCOME_INTERVAL as u32);
    assert_eq!(s.players[&1].fuel_ground, stopped_fuel);
    assert_eq!(s.units[&701].hp, 100);
    assert!(s.units[&701].supplied);
}

#[test]
fn aeronave_reserva_combustivel_de_ida_e_volta_antes_de_decolar() {
    let mut s = GameState::demo();
    s.config.air_mission_max_km = 10_000;
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 100,
            max_hp: 100,
        },
    );
    let army = s.spawn_army_for_unit(Unit {
        id: 702,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 120,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.players.get_mut(&1).unwrap().fuel_aviation = 0;
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::LaunchAirMission {
                army,
                target: 2,
                mission: AirMissionKind::Recon,
            },
        ),
        Err(CommandError::NotEnoughAviationFuel)
    );

    s.players.get_mut(&1).unwrap().fuel_aviation = 100_000;
    let before = s.players[&1].fuel_aviation;
    let mut ferry = s.clone();
    ferry
        .config
        .units
        .get_mut(&UnitKind::Aircraft)
        .unwrap()
        .flight_range_km = 1;
    let destination = ferry.provinces.get_mut(&3).unwrap();
    destination.owner = Some(1);
    destination.buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 100,
            max_hp: 100,
        },
    );
    apply(&mut ferry, 1, Command::MoveArmy { army, to: 3 }).unwrap();
    let movement = ferry.armies[&army].movement.as_ref().unwrap();
    assert_eq!(movement.path, VecDeque::from([3]));
    assert_eq!(movement.direct_km, Some(800));
    assert_eq!(before - ferry.players[&1].fuel_aviation, 4_000);
    for (mission, cost) in [
        (AirMissionKind::Strike, 4_000),
        (AirMissionKind::Patrol, 5_125),
    ] {
        let mut mission_state = s.clone();
        mission_state.config.travel_time_scale = 3_600;
        mission_state.config.air_patrol_fuel_ticks = 1_800;
        apply(
            &mut mission_state,
            1,
            Command::LaunchAirMission {
                army,
                target: 2,
                mission,
            },
        )
        .unwrap();
        assert_eq!(before - mission_state.players[&1].fuel_aviation, cost);
    }
    apply(
        &mut s,
        1,
        Command::LaunchAirMission {
            army,
            target: 2,
            mission: AirMissionKind::Recon,
        },
    )
    .unwrap();
    assert_eq!(before - s.players[&1].fuel_aviation, 4_000);

    // Mesmo zerando o estoque depois da decolagem, a reserva já paga garante o retorno.
    s.players.get_mut(&1).unwrap().fuel_aviation = 0;
    for _ in 0..2_000 {
        tick(&mut s);
        if s.armies[&army].air_mission.is_none() {
            break;
        }
    }
    assert!(s.armies[&army].air_mission.is_none());
    assert_eq!(s.armies[&army].location, 1);
}

#[test]
fn consumo_terrestre_e_distancia_vezes_litros_por_km() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    for province in s.provinces.values_mut() {
        province.income.oil = 0;
    }
    s.players.get_mut(&1).unwrap().fuel_ground = 10_000;
    let army = s.spawn_army_for_unit(Unit {
        id: 703,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });

    apply(&mut s, 1, Command::MoveArmy { army, to: 2 }).unwrap();
    for _ in 0..2_000 {
        tick(&mut s);
        if s.armies[&army].movement.is_none() {
            break;
        }
    }

    assert_eq!(s.armies[&army].location, 2);
    assert_eq!(s.players[&1].fuel_ground, 10_000 - (400 * 7));
}

#[test]
fn artilharia_ataca_contato_visivel_sem_entrar_na_provincia() {
    let mut s = GameState::demo();
    s.config
        .units
        .get_mut(&UnitKind::Artillery)
        .unwrap()
        .attack_range_km = 500;
    s.config
        .units
        .get_mut(&UnitKind::Artillery)
        .unwrap()
        .radar_range_km = 500;
    let artillery = s.spawn_army_for_unit(Unit {
        id: 704,
        owner: 1,
        kind: UnitKind::Artillery,
        hp: 90,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.spawn_army_for_unit(Unit {
        id: 705,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });

    apply(
        &mut s,
        1,
        Command::AttackProvince {
            army: artillery,
            target: 2,
        },
    )
    .unwrap();
    assert_eq!(s.armies[&artillery].location, 1);
    assert!(s.armies[&artillery].movement.is_none());
    assert_eq!(s.armies[&artillery].bombard_target, Some(2));

    tick(&mut s);
    resolve_next_ranged_impact(&mut s);
    assert!(s.units.get(&705).is_none_or(|unit| unit.hp < 200));
    assert_eq!(s.armies[&artillery].location, 1);
}

#[test]
fn artilharia_adquire_e_ataca_alvo_visivel_automaticamente() {
    let mut s = GameState::demo();
    s.config.legacy_salvo_travel = false;
    s.config.travel_time_scale = 3_600;
    let stats = s.config.units.get_mut(&UnitKind::Artillery).unwrap();
    stats.projectile_speed_km_per_hour = 14_400;
    stats.salvo_interval_ticks = 95;
    s.config
        .units
        .get_mut(&UnitKind::Artillery)
        .unwrap()
        .attack_range_km = 500;
    s.config
        .units
        .get_mut(&UnitKind::Artillery)
        .unwrap()
        .radar_range_km = 500;
    let artillery = s.spawn_army_for_unit(Unit {
        id: 706,
        owner: 1,
        kind: UnitKind::Artillery,
        hp: 90,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.spawn_army_for_unit(Unit {
        id: 707,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });

    for _ in 0..5 {
        tick(&mut s);
        if s.armies[&artillery].bombard_target.is_some() {
            break;
        }
    }
    assert_eq!(s.armies[&artillery].bombard_target, Some(2));
    assert_eq!(s.units[&707].hp, 200, "dano não pode ser instantâneo");
    assert_eq!(s.armies[&artillery].ranged_cooldown_ticks, 95);
    assert_eq!(s.ranged_impacts[0].impact_tick - s.tick, 5);
    resolve_next_ranged_impact(&mut s);
    assert!(s.units.get(&707).is_none_or(|unit| unit.hp < 200));
    assert_eq!(s.armies[&artillery].location, 1);
}

#[test]
fn patrulha_aerea_nao_contesta_suprimento_terrestre() {
    let mut s = GameState::demo();
    let aircraft = s.spawn_army_for_unit(Unit {
        id: 706,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    s.spawn_army_for_unit(Unit {
        id: 707,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    s.armies.get_mut(&aircraft).unwrap().air_mission = Some(AirMission {
        kind: AirMissionKind::Patrol,
        home_base: 1,
        target: 2,
        returning: false,
        point: None,
        sortie: None,
        leg_origin: None,
        patrol_fuel_ticks: 300,
        intercept_cooldown_ticks: 0,
    });
    assert!(!contested_provinces(&s).contains(&2));
}

#[test]
fn artilharia_avanca_e_para_no_alcance_ao_atacar_provincia_distante() {
    let mut s = GameState::demo();
    let stats = s.config.units.get_mut(&UnitKind::Artillery).unwrap();
    stats.attack_range_km = 150;
    stats.radar_range_km = 150;
    let artillery = s.spawn_army_for_unit(Unit {
        id: 7_080,
        owner: 1,
        kind: UnitKind::Artillery,
        hp: 90,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.spawn_army_for_unit(Unit {
        id: 7_090,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });

    apply(
        &mut s,
        1,
        Command::AttackProvince {
            army: artillery,
            target: 2,
        },
    )
    .expect("ataque distante deve criar rota para a artilharia");
    assert!(s.armies[&artillery].movement.is_some());
    assert_eq!(s.armies[&artillery].attack_target, Some(2));
    // Mantém a unidade tempo suficiente no trecho para validar a parada
    // intermediária, independentemente da escala curta do cenário demo.
    if let Some(movement) = s.armies.get_mut(&artillery).unwrap().movement.as_mut() {
        movement.ticks_left = 100;
        movement.ticks_total = 100;
    }
    if let Some(movement) = s.units.get_mut(&7_080).unwrap().movement.as_mut() {
        movement.ticks_left = 100;
        movement.ticks_total = 100;
    }

    for _ in 0..500 {
        tick(&mut s);
        if s.armies[&artillery].bombard_target == Some(2) {
            break;
        }
    }
    let army = &s.armies[&artillery];
    assert_eq!(army.bombard_target, Some(2));
    assert!(army.paused, "deve parar no ponto atual para disparar");
    assert!(
        army.movement.is_some(),
        "deve preservar a posição no trecho"
    );
    let remaining = army.movement.as_ref().unwrap().ticks_left;
    s.units.get_mut(&7_090).unwrap().hp = 0;
    for _ in 0..20 {
        tick(&mut s);
        if !s.armies[&artillery].paused {
            break;
        }
    }
    let army = &s.armies[&artillery];
    assert!(!army.paused, "deve retomar após a destruição do alvo");
    assert_eq!(army.movement.as_ref().unwrap().ticks_left, remaining);
    s.spawn_army_for_unit(Unit {
        id: 7_091,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });
    for _ in 0..20 {
        tick(&mut s);
        if s.armies[&artillery].paused {
            break;
        }
    }
    assert!(s.armies[&artillery].paused);
    assert_eq!(s.armies[&artillery].bombard_target, Some(2));
}

#[test]
fn alcance_na_estrada_usa_distancia_entre_marcadores() {
    let mut s = GameState::demo();
    let stats = s.config.units.get_mut(&UnitKind::Artillery).unwrap();
    stats.attack_range_km = 150;
    stats.radar_range_km = 150;
    let artillery = s.spawn_army_for_unit(Unit {
        id: 708,
        owner: 1,
        kind: UnitKind::Artillery,
        hp: 90,
        location: 1,
        movement: None,
        supplied: true,
    });
    let enemy = s.spawn_army_for_unit(Unit {
        id: 709,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });
    let artillery_move = Movement {
        path: VecDeque::from([2]),
        ticks_left: 200,
        ticks_total: 400,
        retreating: false,
        stop: None,
        direct_km: None,
    };
    let enemy_move = Movement {
        path: VecDeque::from([1]),
        ticks_left: 300,
        ticks_total: 400,
        retreating: false,
        stop: None,
        direct_km: None,
    };
    s.armies.get_mut(&artillery).unwrap().movement = Some(artillery_move.clone());
    s.armies.get_mut(&artillery).unwrap().paused = true;
    s.units.get_mut(&708).unwrap().movement = Some(artillery_move);
    s.armies.get_mut(&enemy).unwrap().movement = Some(enemy_move.clone());
    s.units.get_mut(&709).unwrap().movement = Some(enemy_move);

    assert_eq!(
        shortest_distance_km(&s.provinces, 1, 2),
        Some(400),
        "os centros continuam separados por 400 km"
    );
    assert_eq!(
        army_distance_km(&s, &s.armies[&artillery], &s.armies[&enemy]),
        Some(100),
        "os marcadores na estrada estão separados por somente 100 km"
    );

    for _ in 0..5 {
        tick(&mut s);
        if s.armies[&artillery].bombard_target.is_some() {
            break;
        }
    }
    assert_eq!(s.armies[&artillery].bombard_target, Some(2));
    assert_eq!(s.units[&709].hp, 200, "dano não pode ser instantâneo");
    resolve_next_ranged_impact(&mut s);
    assert!(s.units.get(&709).is_none_or(|unit| unit.hp < 200));
}

#[test]
fn falta_de_metal_bloqueia_ataque_mas_preserva_defesa() {
    let mut s = GameState::demo();
    s.players.get_mut(&1).unwrap().resources.metal = 0;
    s.players.get_mut(&1).unwrap().resources.oil = 100;
    let mover = s.spawn_army_for_unit(Unit {
        id: 710,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    assert_eq!(
        apply(&mut s, 1, Command::MoveArmy { army: mover, to: 2 }),
        Ok(())
    );
    if let Some(army) = s.armies.get_mut(&mover) {
        army.movement = None;
    }
    s.units.get_mut(&710).unwrap().movement = None;
    let attacker = s.spawn_army_for_unit(Unit {
        id: 711,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.spawn_army_for_unit(Unit {
        id: 712,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });

    assert_eq!(
        apply(
            &mut s,
            1,
            Command::AttackProvince {
                army: attacker,
                target: 2,
            },
        ),
        Err(CommandError::NotEnoughResources)
    );

    s.armies.get_mut(&attacker).unwrap().location = 2;
    s.units.get_mut(&711).unwrap().location = 2;
    tick(&mut s);
    assert!(
        s.units[&712].hp < 100,
        "a defesa deve continuar causando dano"
    );
}

#[test]
fn condicao_de_vitoria_encerra_partida_e_bloqueia_comandos() {
    let mut s = GameState::demo();
    // Jogador 1 controla 3 de 4 províncias (75% >= 60%).
    s.provinces.get_mut(&2).unwrap().owner = Some(1);
    s.provinces.get_mut(&3).unwrap().owner = Some(1);
    tick(&mut s);
    assert!(s.finished);
    assert_eq!(s.winner, Some(1));
    let t = s.tick;
    tick(&mut s);
    assert_eq!(s.tick, t); // tick não avança após fim de partida

    let err = apply(
        &mut s,
        1,
        Command::Produce {
            province: 1,
            kind: UnitKind::Infantry,
        },
    );
    assert_eq!(err, Err(CommandError::GameFinished));
}

#[test]
fn terreno_montanha_reduz_velocidade_terrestre_e_da_bonus_de_defesa() {
    let mut s_plains = GameState::demo();
    let mut s_mtn = GameState::demo();
    s_mtn.provinces.get_mut(&2).unwrap().terrain = Terrain::Mountain;

    // Velocidade terrestre: Infantaria leva mais ticks para entrar em Montanha do que em Planície.
    let t_plains = edge_ticks(
        &s_plains.provinces,
        1,
        2,
        UnitKind::Infantry,
        &s_plains.config,
    )
    .unwrap();
    let t_mtn = edge_ticks(&s_mtn.provinces, 1, 2, UnitKind::Infantry, &s_mtn.config).unwrap();
    assert!(t_mtn > t_plains);

    // Aviação ignora penalidade de terreno terrestre.
    let air_plains = edge_ticks(
        &s_plains.provinces,
        1,
        2,
        UnitKind::Aircraft,
        &s_plains.config,
    )
    .unwrap();
    let air_mtn = edge_ticks(&s_mtn.provinces, 1, 2, UnitKind::Aircraft, &s_mtn.config).unwrap();
    assert_eq!(air_plains, air_mtn);

    // Combate: bônus de defesa da Montanha reduz o dano sofrido.
    for state in [&mut s_plains, &mut s_mtn] {
        for (id, owner) in [(1u64, 1u32), (2, 2)] {
            state.units.insert(
                id,
                Unit {
                    id,
                    owner,
                    kind: UnitKind::Tank,
                    hp: 200,
                    location: 2,
                    movement: None,
                    supplied: true,
                },
            );
        }
        tick(state);
    }
    assert!(s_mtn.units[&1].hp > s_plains.units[&1].hp);
}

#[test]
fn exercito_formar_mover_na_velocidade_da_mais_lenta_e_dividir() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    // Produz 1 Infantaria (lenta: 4 ticks/400km) e 1 Tanque (rápido: 2 ticks/400km) em 1.
    apply(
        &mut s,
        1,
        Command::Produce {
            province: 1,
            kind: UnitKind::Infantry,
        },
    )
    .unwrap();
    apply(
        &mut s,
        1,
        Command::Produce {
            province: 1,
            kind: UnitKind::Tank,
        },
    )
    .unwrap();
    run(&mut s, 10);
    assert_eq!(s.units.len(), 2);
    // Unidades ociosas produzidas no mesmo ponto formam um exército real.
    assert_eq!(s.armies.len(), 1);
    let army_id = *s.armies.keys().next().unwrap();
    assert_eq!(s.armies[&army_id].units, vec![1, 2]);

    // Move o exército para província 3 (2 arestas de 400km).
    apply(
        &mut s,
        1,
        Command::MoveArmy {
            army: army_id,
            to: 3,
        },
    )
    .unwrap();
    // Verifica ticks_total da etapa inicial = 4 (velocidade da Infantaria, não do Tanque!).
    let mv = s.armies[&army_id].movement.as_ref().unwrap();
    assert_eq!(mv.ticks_total, 4);
    assert_eq!(mv.ticks_left, 4);

    // Após 2 ticks (tempo que o Tanque sozinho levaria), o exército ainda não chegou em 2.
    run(&mut s, 2);
    assert_eq!(s.armies[&army_id].location, 1);
    assert_eq!(s.units[&2].location, 1);

    let mut mid_route = s.clone();
    let detached_id = mid_route.next_army_id;
    let original = mid_route.armies[&army_id].movement.clone().unwrap();
    apply(
        &mut mid_route,
        1,
        Command::SplitArmy {
            army: army_id,
            units: vec![2],
        },
    )
    .unwrap();
    for movement in [
        mid_route.armies[&detached_id].movement.as_ref(),
        mid_route.units[&2].movement.as_ref(),
    ] {
        let movement = movement.unwrap();
        assert_eq!(movement.path, original.path);
        assert_eq!(movement.ticks_left, original.ticks_left);
        assert_eq!(movement.ticks_total, original.ticks_total);
    }
    run(&mut mid_route, 2);
    assert_eq!(mid_route.armies[&detached_id].location, 2);

    // Após mais 2 ticks (4 total), ambos chegam juntos na província 2.
    run(&mut s, 2);
    assert_eq!(s.armies[&army_id].location, 2);
    assert_eq!(s.units[&1].location, 2);
    assert_eq!(s.units[&2].location, 2);

    // Após mais 4 ticks (8 total), ambos chegam na província 3.
    run(&mut s, 4);
    assert_eq!(s.armies[&army_id].location, 3);
    assert!(s.armies[&army_id].movement.is_none());

    // Divide o exército no destino extraindo a unidade 2.
    apply(
        &mut s,
        1,
        Command::SplitArmy {
            army: army_id,
            units: vec![2],
        },
    )
    .unwrap();
    assert_eq!(s.armies.len(), 2);
    assert_eq!(s.armies[&army_id].units, vec![1]);
    let new_id = *s.armies.keys().find(|&&id| id != army_id).unwrap();
    assert_eq!(s.armies[&new_id].units, vec![2]);
    assert_eq!(s.armies[&new_id].location, 3);
    tick(&mut s);
    assert_eq!(
        s.armies.len(),
        2,
        "a divisão manual deve permanecer separada"
    );
}

#[test]
fn exercitos_do_mesmo_dono_juntam_ao_chegar_na_mesma_provincia() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    let a1 = s.spawn_army_for_unit(Unit {
        id: 1,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    let a2 = s.spawn_army_for_unit(Unit {
        id: 2,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.next_unit_id = 3;

    apply(&mut s, 1, Command::MoveArmy { army: a2, to: 2 }).unwrap();
    run(&mut s, 2);

    // Ao chegar na província 2, a2 se funde automaticamente com a1.
    assert_eq!(s.armies.len(), 1);
    assert!(s.armies.contains_key(&a1));
    assert_eq!(s.armies[&a1].units, vec![1, 2]);
}

#[test]
fn j4_rota_multiplos_pontos_pausa_e_cancelamento_no_meio() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    let a1 = s.spawn_army_for_unit(Unit {
        id: 1,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.next_unit_id = 2;

    // Rota de múltiplos waypoints: 1 -> 3 -> 2 (passa por 2, 3, e volta a 2).
    apply(
        &mut s,
        1,
        Command::MoveArmyRoute {
            army: a1,
            waypoints: vec![3, 2],
        },
    )
    .unwrap();
    let path_vec: Vec<ProvinceId> = s.armies[&a1]
        .movement
        .as_ref()
        .unwrap()
        .path
        .iter()
        .copied()
        .collect();
    assert_eq!(path_vec, vec![2, 3, 2]);

    // Agenda uma emboscada na metade do primeiro trecho e para exatamente ali.
    apply(
        &mut s,
        1,
        Command::SetArmyRouteStop {
            army: a1,
            leg_index: 0,
            progress_per_mille: 500,
        },
    )
    .unwrap();
    run(&mut s, 1);
    assert!(s.armies[&a1].paused);
    assert_eq!(s.armies[&a1].location, 1);
    assert_eq!(s.armies[&a1].movement.as_ref().unwrap().ticks_left, 1);

    // Retoma e completa o restante do trecho até a província 2.
    apply(
        &mut s,
        1,
        Command::SetArmyPaused {
            army: a1,
            paused: false,
        },
    )
    .unwrap();
    run(&mut s, 1);
    assert_eq!(s.armies[&a1].location, 2);
    assert!(s.armies[&a1].movement.is_some());

    // Pausa a unidade no meio do caminho: não avança durante 5 ticks.
    apply(
        &mut s,
        1,
        Command::SetArmyPaused {
            army: a1,
            paused: true,
        },
    )
    .unwrap();
    let ticks_before_pause = s.armies[&a1].movement.as_ref().unwrap().ticks_left;
    run(&mut s, 5);
    assert_eq!(s.armies[&a1].location, 2);
    assert_eq!(
        s.armies[&a1].movement.as_ref().unwrap().ticks_left,
        ticks_before_pause
    );

    // Retoma e chega na província 3.
    apply(
        &mut s,
        1,
        Command::SetArmyPaused {
            army: a1,
            paused: false,
        },
    )
    .unwrap();
    run(&mut s, 2);
    assert_eq!(s.armies[&a1].location, 3);
    assert!(s.armies[&a1].movement.is_some()); // ainda voltaria para 2

    // Parar no meio do caminho preserva a rota e o progresso exato.
    let ticks_before_stop = s.armies[&a1].movement.as_ref().unwrap().ticks_left;
    apply(&mut s, 1, Command::CancelArmyMove { army: a1 }).unwrap();
    assert!(s.armies[&a1].paused);
    assert!(s.armies[&a1].movement.is_some());
    run(&mut s, 4);
    assert_eq!(s.armies[&a1].location, 3);
    assert_eq!(
        s.armies[&a1].movement.as_ref().unwrap().ticks_left,
        ticks_before_stop
    );
}

#[test]
fn nova_rota_no_meio_do_trecho_preserva_posicao_e_progresso() {
    let mut s = GameState::demo();
    let army = s.spawn_army_for_unit(Unit {
        id: 9_010,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    apply(&mut s, 1, Command::MoveArmy { army, to: 4 }).unwrap();
    {
        let movement = s.armies.get_mut(&army).unwrap().movement.as_mut().unwrap();
        movement.ticks_total = 100;
        movement.ticks_left = 60;
    }
    {
        let movement = s.units.get_mut(&9_010).unwrap().movement.as_mut().unwrap();
        movement.ticks_total = 100;
        movement.ticks_left = 60;
    }

    apply(
        &mut s,
        1,
        Command::MoveArmyRoute {
            army,
            waypoints: vec![3, 4],
        },
    )
    .unwrap();

    let army = &s.armies[&army];
    let movement = army.movement.as_ref().unwrap();
    assert_eq!(army.location, 1);
    assert_eq!(movement.path.front(), Some(&2));
    assert_eq!(movement.ticks_total, 100);
    assert_eq!(movement.ticks_left, 60);
}

#[test]
fn j4_fortificar_reduz_dano_e_assalto_aumenta_ataque() {
    let setup = |fortify_def: bool, use_assault: bool| -> (i32, i32) {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        // Remove construções na província 2 (neutra) e coloca ambos em 2.
        let a_att = s.spawn_army_for_unit(Unit {
            id: 1,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        let a_def = s.spawn_army_for_unit(Unit {
            id: 2,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });
        s.next_unit_id = 3;
        if fortify_def {
            apply(&mut s, 2, Command::FortifyArmy { army: a_def }).unwrap();
        }
        if use_assault {
            apply(
                &mut s,
                1,
                Command::AttackProvince {
                    army: a_att,
                    target: 2,
                },
            )
            .unwrap();
        } else {
            apply(&mut s, 1, Command::MoveArmy { army: a_att, to: 2 }).unwrap();
        }
        // 2 ticks de viagem + 1 tick de combate na chegada.
        run(&mut s, 3);
        (s.units[&1].hp, s.units[&2].hp)
    };

    let (_att_norm, def_norm) = setup(false, false);
    let (_att_fort, def_fort) = setup(true, false);
    let (_att_assault, def_vs_assault) = setup(false, true);

    assert!(
        def_fort > def_norm,
        "exército fortificado ({def_fort}) deve perder menos HP que não fortificado ({def_norm})"
    );
    assert!(
        def_vs_assault < def_norm,
        "assalto explícito deve causar mais dano (def HP {def_vs_assault} < {def_norm})"
    );
}

#[test]
fn j5_so_produz_aeronave_com_base_aerea_e_combate_preserva_construcoes() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    s.players.get_mut(&1).unwrap().resources = Resources {
        money: 3000,
        metal: 500,
        oil: 500,
    };

    // 1) Sem Base Aérea na província 1, produzir Aviação deve falhar com BuildingRequired.
    let err = apply(
        &mut s,
        1,
        Command::Produce {
            province: 1,
            kind: UnitKind::Aircraft,
        },
    );
    assert_eq!(err, Err(CommandError::BuildingRequired));

    // 2) Constrói Base Aérea (cobra recurso e leva build_ticks).
    let airbase_cost = s.config.building(BuildingKind::Airbase).cost;
    let airbase_ticks = s.config.building(BuildingKind::Airbase).build_ticks;
    let money_before = s.players[&1].resources.money;
    apply(
        &mut s,
        1,
        Command::Construct {
            province: 1,
            kind: BuildingKind::Airbase,
        },
    )
    .unwrap();
    assert_eq!(
        s.players[&1].resources.money,
        money_before - airbase_cost.money
    );
    assert!(!s.provinces[&1].has_operational_building(BuildingKind::Airbase));

    run(&mut s, airbase_ticks);
    assert!(s.provinces[&1].has_operational_building(BuildingKind::Airbase));

    // 3) Agora produzir Aviação na província 1 funciona!
    apply(
        &mut s,
        1,
        Command::Produce {
            province: 1,
            kind: UnitKind::Aircraft,
        },
    )
    .unwrap();
    let air_build = s.config.unit(UnitKind::Aircraft).build_ticks;
    run(&mut s, air_build);
    assert!(s.units.values().any(|u| u.kind == UnitKind::Aircraft));

    s.spawn_army_for_unit(Unit {
        id: 98,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    // 4) Combate na província não danifica construções existentes.
    let airbase_hp_before = s.provinces[&1].buildings[&BuildingKind::Airbase].hp;
    s.spawn_army_for_unit(Unit {
        id: 99,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    tick(&mut s);
    let airbase_hp_after = s.provinces[&1].buildings[&BuildingKind::Airbase].hp;
    assert_eq!(airbase_hp_after, airbase_hp_before);
}

#[test]
fn j6_pesquisa_desbloqueia_unidade_construcao_e_melhora_atributos() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    s.players.get_mut(&1).unwrap().resources = Resources {
        money: 5000,
        metal: 1000,
        oil: 1000,
    };

    // 1) Antes da pesquisa, Mechanized exige tecnologia e RadarStation exige tecnologia.
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Mechanized,
            },
        ),
        Err(CommandError::TechRequired)
    );
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::Construct {
                province: 1,
                kind: BuildingKind::RadarStation,
            },
        ),
        Err(CommandError::TechRequired)
    );

    // 2) Não pode pesquisar Doutrina Mecanizada sem o pré-requisito Logística de Campanha.
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::StartResearch {
                tech_id: "mechanized_doctrine".into(),
            },
        ),
        Err(CommandError::MissingPrerequisite)
    );

    // 3) Pesquisa Logística de Campanha (cobra custo, bloqueia pesquisa simultânea e melhora velocidade).
    let base_inf_ticks = army_edge_ticks_for_player(&s, 1, 1, 2, &[UnitKind::Infantry]).unwrap();
    let log_def = s.config.tech("field_logistics").unwrap().clone();
    let money_before = s.players[&1].resources.money;
    apply(
        &mut s,
        1,
        Command::StartResearch {
            tech_id: "field_logistics".into(),
        },
    )
    .unwrap();
    assert_eq!(
        s.players[&1].resources.money,
        money_before - log_def.cost.money
    );
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::StartResearch {
                tech_id: "radar_network".into(),
            },
        ),
        Err(CommandError::ResearchBusy)
    );
    run(&mut s, log_def.research_ticks);
    assert!(s.players[&1].researched_techs.contains("field_logistics"));
    let fast_inf_ticks = army_edge_ticks_for_player(&s, 1, 1, 2, &[UnitKind::Infantry]).unwrap();
    assert!(
        fast_inf_ticks <= base_inf_ticks,
        "logística deve manter ou reduzir tempo de marcha ({fast_inf_ticks} <= {base_inf_ticks})"
    );

    // 4) Agora pesquisa Doutrina Mecanizada e produz a unidade Mechanized desbloqueada!
    let mech_def = s.config.tech("mechanized_doctrine").unwrap().clone();
    apply(
        &mut s,
        1,
        Command::StartResearch {
            tech_id: "mechanized_doctrine".into(),
        },
    )
    .unwrap();
    run(&mut s, mech_def.research_ticks);
    assert!(s.players[&1]
        .researched_techs
        .contains("mechanized_doctrine"));

    apply(
        &mut s,
        1,
        Command::Produce {
            province: 1,
            kind: UnitKind::Mechanized,
        },
    )
    .unwrap();
    let mech_build = s.config.unit(UnitKind::Mechanized).build_ticks;
    run(&mut s, mech_build);
    assert!(s.units.values().any(|u| u.kind == UnitKind::Mechanized));

    // 5) Pesquisa Rede de Radar desbloqueia construção RadarStation e amplia visão da província!
    let radar_def = s.config.tech("radar_network").unwrap().clone();
    apply(
        &mut s,
        1,
        Command::StartResearch {
            tech_id: "radar_network".into(),
        },
    )
    .unwrap();
    run(&mut s, radar_def.research_ticks);
    apply(
        &mut s,
        1,
        Command::Construct {
            province: 1,
            kind: BuildingKind::RadarStation,
        },
    )
    .unwrap();
    let radar_build = s.config.building(BuildingKind::RadarStation).build_ticks;
    run(&mut s, radar_build);
    assert!(s.provinces[&1].has_operational_building(BuildingKind::RadarStation));
    // Província 3 fica a 2 saltos da província 1: agora visível graças à Estação de Radar!
    let vis = s.visible_provinces_for(1);
    assert!(vis.contains(&3));
}

#[test]
fn j7_navio_sai_do_porto_cruza_zonas_maritimas_e_bombardeia_costa() {
    let inc = Resources {
        money: 50,
        metal: 5,
        oil: 2,
    };
    let mut s = GameState {
        next_unit_id: 1,
        next_army_id: 1,
        next_missile_id: 1,
        ..GameState::default()
    };
    s.config.victory_control_percent = 100;

    // Grafo: Costa 1 (J1) <-> Mar 10 <-> Mar 11 <-> Costa 2 (J2) <-> Interior 3 (J2)
    let mut p1 = Province {
        id: 1,
        name: "Porto Sul".into(),
        owner: Some(1),
        terrain: Terrain::Plains,
        is_sea: false,
        neighbors: vec![Neighbor {
            id: 10,
            km: 200,
            sea: true,
        }],
        income: inc,
        buildings: BTreeMap::new(),
        morale: 100,
        occupation_ticks: 0,
        victory_points: 1,
        is_key_province: false,
    };
    p1.buildings.insert(
        BuildingKind::Barracks,
        BuildingInstance {
            kind: BuildingKind::Barracks,
            hp: 120,
            max_hp: 120,
        },
    );
    let mut p2 = Province {
        id: 2,
        name: "Costa Inimiga".into(),
        owner: Some(2),
        terrain: Terrain::Plains,
        is_sea: false,
        neighbors: vec![
            Neighbor {
                id: 11,
                km: 200,
                sea: true,
            },
            Neighbor {
                id: 3,
                km: 200,
                sea: false,
            },
        ],
        income: inc,
        buildings: BTreeMap::new(),
        morale: 100,
        occupation_ticks: 0,
        victory_points: 1,
        is_key_province: false,
    };
    p2.buildings.insert(
        BuildingKind::Barracks,
        BuildingInstance {
            kind: BuildingKind::Barracks,
            hp: 120,
            max_hp: 120,
        },
    );
    let p3 = Province {
        id: 3,
        name: "Interior".into(),
        owner: Some(2),
        terrain: Terrain::Plains,
        is_sea: false,
        neighbors: vec![Neighbor {
            id: 2,
            km: 200,
            sea: false,
        }],
        income: inc,
        buildings: BTreeMap::new(),
        morale: 100,
        occupation_ticks: 0,
        victory_points: 1,
        is_key_province: false,
    };
    let z10 = Province {
        id: 10,
        name: "Atlântico Z1".into(),
        owner: None,
        terrain: Terrain::Sea,
        is_sea: true,
        neighbors: vec![
            Neighbor {
                id: 1,
                km: 200,
                sea: true,
            },
            Neighbor {
                id: 11,
                km: 200,
                sea: true,
            },
        ],
        income: Resources::default(),
        buildings: BTreeMap::new(),
        morale: 100,
        occupation_ticks: 0,
        victory_points: 0,
        is_key_province: false,
    };
    let z11 = Province {
        id: 11,
        name: "Atlântico Z2".into(),
        owner: None,
        terrain: Terrain::Sea,
        is_sea: true,
        neighbors: vec![
            Neighbor {
                id: 10,
                km: 200,
                sea: true,
            },
            Neighbor {
                id: 2,
                km: 200,
                sea: true,
            },
        ],
        income: Resources::default(),
        buildings: BTreeMap::new(),
        morale: 100,
        occupation_ticks: 0,
        victory_points: 0,
        is_key_province: false,
    };
    for p in [p1, p2, p3, z10, z11] {
        s.provinces.insert(p.id, p);
    }
    for (pid, core) in [(1, 1), (2, 2)] {
        s.players.insert(
            pid,
            Player {
                id: pid,
                name: format!("J{pid}"),
                resources: Resources {
                    money: 3000,
                    metal: 500,
                    oil: 500_000,
                },
                fuel_ground: 360_000,
                fuel_aviation: 50_000,
                fuel_ground_credit_ml: 0,
                fuel_aviation_credit_ml: 0,
                ordnance: Default::default(),
                refining: RefiningSettings::default(),
                core_provinces: BTreeSet::from([core]),
                researched_techs: BTreeSet::new(),
                active_research: None,
                research_speed_pct: 100,
                recon_reveals: BTreeMap::new(),
                intel_reports: Vec::new(),
            },
        );
    }

    // Província interior (3) não pode construir Porto.
    assert_eq!(
        apply(
            &mut s,
            2,
            Command::Construct {
                province: 3,
                kind: BuildingKind::Port
            }
        ),
        Err(CommandError::CoastalRequired)
    );

    // Sem Porto, não produz Marinha; após construir Porto em 1, produz Marinha.
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Navy
            }
        ),
        Err(CommandError::BuildingRequired)
    );
    apply(
        &mut s,
        1,
        Command::Construct {
            province: 1,
            kind: BuildingKind::Port,
        },
    )
    .unwrap();
    let port_ticks = s.config.building(BuildingKind::Port).build_ticks;
    run(&mut s, port_ticks);
    apply(
        &mut s,
        1,
        Command::Produce {
            province: 1,
            kind: UnitKind::Navy,
        },
    )
    .unwrap();
    let navy_ticks = s.config.unit(UnitKind::Navy).build_ticks;
    run(&mut s, navy_ticks);
    let fleet = *s.armies.keys().next().unwrap();

    // Navio não pode navegar por terra (para província 2 sem porto aliado ou interior 3).
    assert_eq!(
        apply(&mut s, 1, Command::MoveArmy { army: fleet, to: 3 }),
        Err(CommandError::NoPath)
    );

    // Coloca guarnição inimiga em Costa 2.
    let enemy_u = Unit {
        id: 50,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 2_000,
        location: 2,
        movement: None,
        supplied: true,
    };
    s.spawn_army_for_unit(enemy_u);

    // Navio sai do Porto 1 e cruza as zonas marítimas 10 -> 11.
    apply(
        &mut s,
        1,
        Command::MoveArmy {
            army: fleet,
            to: 11,
        },
    )
    .unwrap();
    run(&mut s, 6);
    assert_eq!(s.armies[&fleet].location, 11);
    assert_eq!(
        s.provinces[&10].owner, None,
        "zona marítima nunca deve ser capturada"
    );
    assert_eq!(
        s.provinces[&11].owner, None,
        "zona marítima nunca deve ser capturada"
    );

    // Bombardeia a costa inimiga (província 2) a partir da zona marítima 11!
    let hp_before = s.units[&50].hp;
    let bldg_before = s.provinces[&2].buildings[&BuildingKind::Barracks].hp;
    // O navio pode ter disparado automaticamente ao se aproximar da costa.
    s.armies.get_mut(&fleet).unwrap().ranged_cooldown_ticks = 0;
    apply(
        &mut s,
        1,
        Command::NavalBombard {
            army: fleet,
            target: 2,
        },
    )
    .unwrap();
    tick(&mut s);
    if s.units[&50].hp == hp_before {
        resolve_next_ranged_impact(&mut s);
    }

    assert!(
        s.units[&50].hp < hp_before,
        "bombardeio naval deve danificar guarnição costeira"
    );
    assert_eq!(
        s.provinces[&2].buildings[&BuildingKind::Barracks].hp,
        bldg_before,
        "bombardeio naval não deve destruir construções costeiras"
    );
}

#[test]
fn j7_missao_aerea_alcance_ataque_recon_e_retorno_obrigatorio() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    s.config.air_mission_max_km = 900; // 1->2 (400km) e 1->3 (800km) dentro; 1->4 (1200km) fora!
    s.config
        .units
        .get_mut(&UnitKind::Aircraft)
        .unwrap()
        .flight_range_km = 900;
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 140,
            max_hp: 140,
        },
    );
    let air_army = s.spawn_army_for_unit(Unit {
        id: 1,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 120,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.next_unit_id = 2;

    // Alvo 4 está a 1200km > 900km -> OutOfRange!
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::LaunchAirMission {
                army: air_army,
                target: 4,
                mission: AirMissionKind::Recon,
            },
        ),
        Err(CommandError::OutOfRange)
    );

    // 1) Missão de Reconhecimento sobre província 3 (800km): revela 3 e 4 e retorna à base 1!
    assert!(!s.visible_provinces_for(1).contains(&4));
    apply(
        &mut s,
        1,
        Command::LaunchAirMission {
            army: air_army,
            target: 3,
            mission: AirMissionKind::Recon,
        },
    )
    .unwrap();
    assert_eq!(
        s.armies[&air_army]
            .movement
            .as_ref()
            .unwrap()
            .path
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![3],
        "a missão aérea deve voar diretamente ao alvo, sem nós terrestres intermediários"
    );
    // Voo direto de ida + retorno obrigatório também direto.
    run(&mut s, 5);
    assert_eq!(
        s.armies[&air_army].location, 1,
        "esquadrão aéreo deve retornar obrigatoriamente à base de origem"
    );
    assert!(s.armies[&air_army].air_mission.is_none());
    assert!(
        s.visible_provinces_for(1).contains(&4),
        "reconhecimento aéreo deve manter área alvo visível após retorno"
    );

    // 2) Missão de Ataque sobre inimigo em província 3: causa dano e retorna à base 1!
    s.spawn_army_for_unit(Unit {
        id: 2,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 3,
        movement: None,
        supplied: true,
    });
    apply(
        &mut s,
        1,
        Command::LaunchAirMission {
            army: air_army,
            target: 3,
            mission: AirMissionKind::Strike,
        },
    )
    .unwrap();
    run(&mut s, 5);
    assert!(
        s.units[&2].hp < 200,
        "ataque aéreo deve causar dano ao blindado inimigo"
    );
    assert_eq!(
        s.armies[&air_army].location, 1,
        "esquadrão deve retornar à base após ataque aéreo"
    );
}

#[test]
fn ataque_aereo_usa_posicao_real_do_alvo_em_movimento() {
    let mut s = GameState::demo();
    let aircraft_stats = s.config.units.get_mut(&UnitKind::Aircraft).unwrap();
    aircraft_stats.attack_range_km = 150;
    aircraft_stats.radar_range_km = 150;
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 100,
            max_hp: 100,
        },
    );
    let aircraft = s.spawn_army_for_unit(Unit {
        id: 8_080,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    let enemy = s.spawn_army_for_unit(Unit {
        id: 8_090,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });
    let enemy_move = Movement {
        path: VecDeque::from([1]),
        ticks_left: 100,
        ticks_total: 400,
        retreating: false,
        stop: None,
        direct_km: None,
    };
    s.armies.get_mut(&enemy).unwrap().movement = Some(enemy_move.clone());
    s.units.get_mut(&8_090).unwrap().movement = Some(enemy_move);

    assert_eq!(shortest_distance_km(&s.provinces, 1, 2), Some(400));
    apply(
        &mut s,
        1,
        Command::LaunchAirMission {
            army: aircraft,
            target: 2,
            mission: AirMissionKind::Strike,
        },
    )
    .expect("alvo a 100 km no trecho deve estar dentro do alcance de 150 km");
    assert!(s.armies[&aircraft].air_mission.is_some());
    assert!(s.armies[&aircraft].movement.is_some());
}

#[test]
fn voo_livre_usa_coordenadas_consume_combustivel_e_retorna() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    s.config.air_refuel_ticks = 3;
    s.config.air_centers = BTreeMap::from([(1, [0, 0]), (2, [2_000_000, 0])]);
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 140,
            max_hp: 140,
        },
    );
    let army = s.spawn_army_for_unit(Unit {
        id: 811,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 120,
        location: 1,
        movement: None,
        supplied: true,
    });
    let point = [2_000_000, 500_000];
    let mut timed = s.clone();
    timed.config.air_sortie_ticks = 1_200;
    timed.config.travel_time_scale = 600;
    let first = [200_000, 0];
    let second = [450_000, 100_000];
    apply(
        &mut timed,
        1,
        Command::FlyToPoint {
            army,
            point: first,
            patrol: true,
        },
    )
    .unwrap();
    let reserved = timed.players[&1].fuel_aviation;
    run(&mut timed, 2);
    let mut limited = timed.clone();
    limited
        .config
        .units
        .get_mut(&UnitKind::Aircraft)
        .unwrap()
        .flight_range_km = 40;
    assert_eq!(
        apply(
            &mut limited,
            1,
            Command::FlyToPoint {
                army,
                point: second,
                patrol: true
            }
        ),
        Err(CommandError::OutOfRange)
    );
    assert_eq!(
        limited.armies[&army].air_mission.as_ref().unwrap().point,
        Some(first)
    );
    apply(
        &mut timed,
        1,
        Command::FlyToPoint {
            army,
            point: second,
            patrol: true,
        },
    )
    .unwrap();
    let mission = timed.armies[&army].air_mission.as_ref().unwrap();
    assert_eq!(mission.point, Some(second));
    assert_ne!(mission.leg_origin, Some([0, 0]));
    assert_eq!(mission.sortie.as_ref().unwrap().ticks, 1_200);
    assert_eq!(timed.players[&1].fuel_aviation, reserved);
    apply(
        &mut timed,
        1,
        Command::SetAirPatrolRoute {
            army,
            points: vec![second, first],
        },
    )
    .unwrap();
    run(&mut timed, 160);
    assert_eq!(timed.armies[&army].repeat_air_patrol_point, Some(first));
    apply(&mut timed, 1, Command::CancelArmyMove { army }).unwrap();
    assert!(timed.armies[&army].air_mission.as_ref().unwrap().returning);
    assert!(timed.armies[&army].patrol_waypoints.is_empty());
    assert!(timed.armies[&army].repeat_air_patrol_point.is_none());

    let fuel = s.players[&1].fuel_aviation;
    apply(
        &mut s,
        1,
        Command::FlyToPoint {
            army,
            point,
            patrol: false,
        },
    )
    .unwrap();
    let flight = &s.armies[&army];
    assert_eq!(flight.air_mission.as_ref().unwrap().point, Some(point));
    let outbound = flight.movement.as_ref().unwrap().ticks_total;
    assert!(s.players[&1].fuel_aviation < fuel);
    run(&mut s, outbound as _);
    let returning = &s.armies[&army];
    assert!(returning.air_mission.as_ref().unwrap().returning);
    let duration = returning.movement.as_ref().unwrap().ticks_total;
    run(&mut s, duration as _);
    assert_eq!(s.armies[&army].location, 1);
    assert!(s.armies[&army].air_mission.is_none());
    assert_eq!(s.armies[&army].refuel_ticks_left, 3);
}

#[test]
fn ataque_aereo_reabastece_repete_e_parar_ordena_retorno() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    s.config.air_mission_max_km = 2_000;
    s.config.air_refuel_ticks = 2;
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 140,
            max_hp: 140,
        },
    );
    let air = s.spawn_army_for_unit(Unit {
        id: 811,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 120,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.spawn_army_for_unit(Unit {
        id: 812,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 2_000,
        location: 2,
        movement: None,
        supplied: true,
    });
    s.players
        .get_mut(&1)
        .unwrap()
        .recon_reveals
        .insert(2, 10_000);

    apply(
        &mut s,
        1,
        Command::LaunchAirMission {
            army: air,
            target: 2,
            mission: AirMissionKind::Strike,
        },
    )
    .unwrap();
    assert_eq!(s.armies[&air].repeat_air_strike_target, Some(2));

    for _ in 0..30 {
        tick(&mut s);
        if s.armies[&air].air_mission.is_none() && s.armies[&air].refuel_ticks_left > 0 {
            break;
        }
    }
    assert!(s.armies[&air].refuel_ticks_left > 0);
    for _ in 0..4 {
        tick(&mut s);
        if s.armies[&air].air_mission.is_some() {
            break;
        }
    }
    assert!(
        s.armies[&air].air_mission.is_some(),
        "deve decolar novamente depois de reabastecer"
    );

    apply(&mut s, 1, Command::CancelArmyMove { army: air }).unwrap();
    assert_eq!(s.armies[&air].repeat_air_strike_target, None);
    assert!(s.armies[&air]
        .air_mission
        .as_ref()
        .is_some_and(|mission| mission.returning));
    for _ in 0..10 {
        tick(&mut s);
        if s.armies[&air].air_mission.is_none() {
            break;
        }
    }
    assert_eq!(s.armies[&air].location, 1);
    assert!(s.armies[&air].air_mission.is_none());
}

#[test]
fn j8_ocupacao_moral_recuperacao_e_revolta() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    let a1 = s.spawn_army_for_unit(Unit {
        id: 1,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.next_unit_id = 2;

    // Conquista província neutra 2 -> entra em ocupação com moral reduzida.
    let travel_ticks = army_edge_ticks_for_player(&s, 1, 1, 2, &[UnitKind::Infantry]).unwrap();
    apply(&mut s, 1, Command::MoveArmy { army: a1, to: 2 }).unwrap();
    run(&mut s, travel_ticks);
    assert_eq!(s.provinces[&2].owner, Some(1));
    assert_eq!(s.provinces[&2].morale, s.config.conquest_initial_morale);
    assert_eq!(
        s.provinces[&2].occupation_ticks,
        s.config.occupation_duration_ticks
    );

    // Retira guarnição e derruba moral abaixo do limite -> revolta devolve a província a neutra!
    let return_ticks = army_edge_ticks_for_player(&s, 1, 2, 1, &[UnitKind::Infantry]).unwrap();
    apply(&mut s, 1, Command::MoveArmy { army: a1, to: 1 }).unwrap();
    run(&mut s, return_ticks);
    s.provinces.get_mut(&2).unwrap().morale = 10;
    tick(&mut s);
    assert_eq!(
        s.provinces[&2].owner, None,
        "província ocupada sem guarnição com moral crítica deve se revoltar"
    );
}

#[test]
fn j8_espionagem_inteligencia_e_sabotagem_deterministicas() {
    let mut s = GameState::demo().with_seed(123);
    s.config.spy_success_percent = 100; // garante sucesso determinístico no teste
    s.players.get_mut(&1).unwrap().resources = Resources {
        money: 2000,
        metal: 100,
        oil: 100,
    };

    assert!(!s.visible_provinces_for(1).contains(&4));
    apply(
        &mut s,
        1,
        Command::DeploySpy {
            target_province: 4,
            mission: SpyMission::Intel,
        },
    )
    .unwrap();
    assert!(
        s.visible_provinces_for(1).contains(&4),
        "espionagem de inteligência deve revelar a província inimiga"
    );
    assert!(!s.players[&1].intel_reports.is_empty());

    let morale_before = s.provinces[&4].morale;
    let bldg_hp_before = s.provinces[&4].buildings[&BuildingKind::Barracks].hp;
    apply(
        &mut s,
        1,
        Command::DeploySpy {
            target_province: 4,
            mission: SpyMission::Sabotage,
        },
    )
    .unwrap();
    assert!(s.provinces[&4].morale < morale_before);
    assert!(s.provinces[&4].buildings[&BuildingKind::Barracks].hp < bldg_hp_before);
}

#[test]
fn j8_missil_tatico_impacto_e_interceptacao_por_antiaerea() {
    let mut s = GameState::demo().with_seed(99);
    s.config.victory_control_percent = 100;
    s.players.get_mut(&1).unwrap().resources = Resources {
        money: 3000,
        metal: 500,
        oil: 500,
    };

    // Sem tecnologia tactical_missiles -> erro TechRequired.
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::LaunchTacticalMissile {
                from_province: 1,
                target_province: 4,
            },
        ),
        Err(CommandError::TechRequired)
    );

    // Desbloqueia tecnologia e lança míssil contra província 4 (sem Antiaérea).
    s.players
        .get_mut(&1)
        .unwrap()
        .researched_techs
        .insert("tactical_missiles".into());
    s.spawn_army_for_unit(Unit {
        id: 10,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 4,
        movement: None,
        supplied: true,
    });
    apply(
        &mut s,
        1,
        Command::LaunchTacticalMissile {
            from_province: 1,
            target_province: 4,
        },
    )
    .unwrap();
    assert_eq!(s.missiles.len(), 1);
    let flight_ticks = s.missiles[0].ticks_left;
    s.provinces.get_mut(&4).unwrap().buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: s.config.missile_building_damage,
            max_hp: 140,
        },
    );
    let bldg_before = s.provinces[&4].buildings[&BuildingKind::Barracks].hp;
    run(&mut s, flight_ticks);

    assert!(s.missiles.is_empty());
    assert!(!s.provinces[&4]
        .buildings
        .contains_key(&BuildingKind::Airbase));
    assert_eq!(s.units[&10].hp, 200 - s.config.missile_unit_damage);
    assert_eq!(
        s.provinces[&4].buildings[&BuildingKind::Barracks].hp,
        bldg_before - s.config.missile_building_damage
    );

    // Agora coloca 2 baterias Antiaéreas em 4 (interceptação alta) e dispara vários mísseis:
    // ao menos um deve ser interceptado deterministicamente!
    s.spawn_army_for_unit(Unit {
        id: 11,
        owner: 2,
        kind: UnitKind::AntiAir,
        hp: 110,
        location: 4,
        movement: None,
        supplied: true,
    });
    s.spawn_army_for_unit(Unit {
        id: 12,
        owner: 2,
        kind: UnitKind::AntiAir,
        hp: 110,
        location: 4,
        movement: None,
        supplied: true,
    });
    s.players.get_mut(&1).unwrap().intel_reports.clear();
    for _ in 0..3 {
        apply(
            &mut s,
            1,
            Command::LaunchTacticalMissile {
                from_province: 1,
                target_province: 4,
            },
        )
        .unwrap();
    }
    run(&mut s, flight_ticks);
    assert!(
        s.players[&1]
            .intel_reports
            .iter()
            .any(|r| r.category == "Míssil Interceptado"),
        "baterias Antiaéreas devem interceptar mísseis táticos inimigos"
    );
}

#[test]
fn e2_partida_so_de_bots_termina_por_condicao_de_vitoria() {
    // Cenário 3 nações em linha + 2 províncias neutras: todos controlados pelo bot determinístico.
    let inc = Resources {
        money: 120,
        metal: 35,
        oil: 20,
    };
    let nb = |id| Neighbor {
        id,
        km: 120,
        sea: false,
    };
    let world = World {
        provinces: vec![
            WorldProvince {
                id: 1,
                name: "Capital Norte".into(),
                iso: "N1".into(),
                country: "NOR".into(),
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors: vec![nb(2)],
                income: inc,
            },
            WorldProvince {
                id: 2,
                name: "Vale Central".into(),
                iso: "N2".into(),
                country: "NEU".into(),
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors: vec![nb(1), nb(3), nb(4)],
                income: inc,
            },
            WorldProvince {
                id: 3,
                name: "Capital Leste".into(),
                iso: "L1".into(),
                country: "LES".into(),
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors: vec![nb(2), nb(5)],
                income: inc,
            },
            WorldProvince {
                id: 4,
                name: "Capital Sul".into(),
                iso: "S1".into(),
                country: "SUL".into(),
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors: vec![nb(2), nb(5)],
                income: inc,
            },
            WorldProvince {
                id: 5,
                name: "Passagem Sul".into(),
                iso: "S2".into(),
                country: "NEU".into(),
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors: vec![nb(3), nb(4)],
                income: inc,
            },
        ],
    };
    let scenario = Scenario {
        victory_points_target: Some(12),
        key_provinces: vec!["N1".into(), "L1".into(), "S1".into()],
        players: vec![
            ScenarioPlayer {
                id: 1,
                name: "Norte".into(),
                provinces: vec!["NOR".into()],
                capital: None,
                starting_units: vec![UnitKind::Infantry, UnitKind::Infantry, UnitKind::Tank],
                starting_unit_models: Vec::new(),
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            },
            ScenarioPlayer {
                id: 2,
                name: "Leste".into(),
                provinces: vec!["LES".into()],
                capital: None,
                starting_units: vec![UnitKind::Infantry, UnitKind::Tank],
                starting_unit_models: Vec::new(),
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            },
            ScenarioPlayer {
                id: 3,
                name: "Sul".into(),
                provinces: vec!["SUL".into()],
                capital: None,
                starting_units: vec![UnitKind::Infantry],
                starting_unit_models: Vec::new(),
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            },
        ],
    };

    let mut s =
        GameState::from_data_with_config(&world, &scenario, crate::GameConfig::default()).unwrap();
    let mut applied_cmds = 0usize;
    let mut research_started = false;

    for _ in 0..1200 {
        if s.finished {
            break;
        }
        let pids: Vec<PlayerId> = s.players.keys().copied().collect();
        for pid in pids {
            if (s.tick + pid as u64).is_multiple_of(3) {
                let cmds = crate::bot::decide_bot_commands(&s, pid);
                for cmd in cmds {
                    if matches!(cmd, Command::StartResearch { .. }) {
                        research_started = true;
                    }
                    if apply(&mut s, pid, cmd).is_ok() {
                        applied_cmds += 1;
                    }
                }
            }
        }
        tick(&mut s);
    }

    assert!(
        s.finished && s.winner.is_some(),
        "partida só de bots deve terminar por condição de vitória (tick={}, vps={:?})",
        s.tick,
        s.players
            .keys()
            .map(|&p| (p, s.player_victory_points(p)))
            .collect::<Vec<_>>()
    );
    assert!(applied_cmds >= 10, "bots devem emitir ordens via apply()");
    assert!(research_started, "bots devem iniciar pesquisa tecnológica");
}

#[test]
fn e3_vitoria_por_pontos_de_vitoria_e_alerta_de_ataque() {
    let mut s = GameState::demo();
    // J1 começa com P1 (3 VP), J2 começa com P2 chave (5 VP) + P4 (1 VP) = 6 VP (< meta 8).
    s.provinces.get_mut(&1).unwrap().victory_points = 3;
    s.provinces.get_mut(&2).unwrap().victory_points = 5;
    s.provinces.get_mut(&2).unwrap().is_key_province = true;
    s.provinces.get_mut(&3).unwrap().victory_points = 1;
    s.provinces.get_mut(&4).unwrap().victory_points = 1;
    s.victory_points_target = Some(8);

    // Coloca unidade de J1 e J2 na província 2 (de J2) -> combate gera Alerta de Ataque!
    s.provinces.get_mut(&2).unwrap().owner = Some(2);
    s.spawn_army_for_unit(Unit {
        id: 1,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 250,
        location: 2,
        movement: None,
        supplied: true,
    });
    s.spawn_army_for_unit(Unit {
        id: 2,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 40,
        location: 2,
        movement: None,
        supplied: true,
    });

    tick(&mut s);
    assert!(
        s.players[&2]
            .intel_reports
            .iter()
            .any(|r| r.category == "Alerta de Ataque"),
        "dono da província sob ataque deve receber Alerta de Ataque"
    );

    run(&mut s, 6);
    assert_eq!(s.provinces[&2].owner, Some(1));
    assert_eq!(s.player_victory_points(1), 8); // P1 (3 VP) + P2 chave (5 VP)
    assert!(s.finished);
    assert_eq!(s.winner, Some(1));
}

#[test]
fn audit_combate_exercito_grande_vence_pequeno_sem_truncar() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    // 100 Infantarias de J1 contra 11 Infantarias de J2 na província 2.
    for i in 1..=100u64 {
        s.units.insert(
            i,
            Unit {
                id: i,
                owner: 1,
                kind: UnitKind::Infantry,
                hp: 100,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
    }
    for i in 101..=111u64 {
        s.units.insert(
            i,
            Unit {
                id: i,
                owner: 2,
                kind: UnitKind::Infantry,
                hp: 100,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
    }
    tick(&mut s);
    // Mesmo com penalidade de empilhamento (20% acima de 10 unidades), 100 Infantarias não truncam dano a 1 HP/tick.
    let p2_hp_after = s.units[&101].hp;
    assert!(
        p2_hp_after <= 90,
        "100 Infantarias não devem truncar dano contra 11 defensores (hp restante={p2_hp_after})"
    );
    run(&mut s, 12);
    let p2_alive = s.units.values().filter(|u| u.owner == 2).count();
    let p1_alive = s.units.values().filter(|u| u.owner == 1).count();
    assert_eq!(p2_alive, 0, "exército menor deve ser destruído");
    assert!(p1_alive >= 90, "exército 9x maior deve vencer com folga");
}

#[test]
fn audit_retreat_exige_combate_e_destino_aliado() {
    let mut s = GameState::demo();
    let aid = s.spawn_army_for_unit(Unit {
        id: 1,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    // Fora de combate, RetreatArmy é recusado (impede exploit de 2x velocidade).
    assert_eq!(
        apply(&mut s, 1, Command::RetreatArmy { army: aid, to: 2 }),
        Err(CommandError::InvalidTarget)
    );
    // Mesmo em combate, recuar para província neutra/inimiga (2) é recusado.
    s.spawn_army_for_unit(Unit {
        id: 2,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.armies.get_mut(&aid).unwrap().previous_location = Some(2);
    assert_eq!(
        apply(&mut s, 1, Command::RetreatArmy { army: aid, to: 2 }),
        Err(CommandError::DestinationHostile)
    );
}

#[test]
fn parada_na_estrada_nao_troca_dano_com_infantaria_no_centro() {
    let mut s = GameState::demo();
    for (id, owner) in [(901, 1), (902, 2)] {
        let army = s.spawn_army_for_unit(Unit {
            id,
            owner,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        if owner == 1 {
            let mut movement = Movement::new(VecDeque::from([2]), 100, false);
            movement.ticks_left = 60;
            movement.stop = Some(MovementStop {
                from: 1,
                to: 2,
                progress_per_mille: 700,
            });
            crate::commands::set_army_movement(&mut s, army, Some(movement));
        }
    }
    movement(&mut s);
    assert_eq!(s.units[&901].movement.as_ref().unwrap().ticks_left, 59);
    combat(&mut s);
    assert_eq!(s.units[&901].hp, 100);
    assert_eq!(s.units[&902].hp, 100);
}

#[test]
fn inimigos_em_sentidos_opostos_nao_se_atravessam() {
    let mut s = GameState::demo();
    let a1 = s.spawn_army_for_unit(Unit {
        id: 901,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    let a2 = s.spawn_army_for_unit(Unit {
        id: 902,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    let mut to_two = VecDeque::new();
    to_two.push_back(2);
    let mut to_one = VecDeque::new();
    to_one.push_back(1);
    s.armies.get_mut(&a1).unwrap().movement = Some(Movement::new(to_two, 1, false));
    s.armies.get_mut(&a2).unwrap().movement = Some(Movement::new(to_one, 1, false));

    tick(&mut s);

    assert_eq!(s.armies[&a1].location, s.armies[&a2].location);
    assert!(s.armies[&a1].movement.is_none());
    assert!(s.armies[&a2].movement.is_some());
    assert!(s.units[&901].hp < 100 || s.units[&902].hp < 100);
}

#[test]
fn terrestres_com_progressos_diferentes_se_encontram_na_estrada() {
    let mut s = GameState::demo();
    let a1 = s.spawn_army_for_unit(Unit {
        id: 903,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    let a2 = s.spawn_army_for_unit(Unit {
        id: 904,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    let mut to_two = VecDeque::from([2]);
    let mut to_one = VecDeque::from([1]);
    let mut m1 = Movement::new(std::mem::take(&mut to_two), 4, false);
    let mut m2 = Movement::new(std::mem::take(&mut to_one), 4, false);
    m1.ticks_left = 2;
    m2.ticks_left = 3;
    s.armies.get_mut(&a1).unwrap().movement = Some(m1);
    s.armies.get_mut(&a1).unwrap().paused = true;
    s.armies.get_mut(&a2).unwrap().movement = Some(m2);

    tick(&mut s);

    assert_eq!(s.armies[&a1].location, s.armies[&a2].location);
    assert!(s.armies[&a1].movement.is_none());
    assert!(s.armies[&a2].movement.is_some());
    assert!(s.units[&903].hp < 200 || s.units[&904].hp < 100);
}

#[test]
fn terrestre_mais_rapido_nao_ultrapassa_inimigo_na_mesma_estrada() {
    let mut s = GameState::demo();
    let rear = s.spawn_army_for_unit(Unit {
        id: 907,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    let front = s.spawn_army_for_unit(Unit {
        id: 908,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    let mut rear_move = Movement::new(VecDeque::from([2]), 4, false);
    let mut front_move = Movement::new(VecDeque::from([2]), 8, false);
    rear_move.ticks_left = 3; // 25%, avança para 50% neste tick.
    front_move.ticks_left = 5; // 37,5%, fica pausado aguardando emboscada.
    s.armies.get_mut(&rear).unwrap().movement = Some(rear_move);
    s.armies.get_mut(&front).unwrap().movement = Some(front_move);
    s.armies.get_mut(&front).unwrap().paused = true;

    tick(&mut s);

    assert_eq!(s.armies[&rear].location, s.armies[&front].location);
    assert!(s.armies[&rear].movement.is_none());
    assert!(s.armies[&front].movement.is_none());
}

#[test]
fn redirecionar_preserva_progresso_do_trecho_atual() {
    let mut s = GameState::demo();
    let army = s.spawn_army_for_unit(Unit {
        id: 905,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    apply(&mut s, 1, Command::MoveArmy { army, to: 4 }).unwrap();
    tick(&mut s);
    let before = s.armies[&army].movement.as_ref().unwrap().clone();

    apply(&mut s, 1, Command::MoveArmy { army, to: 3 }).unwrap();
    let after = s.armies[&army].movement.as_ref().unwrap();

    assert_eq!(after.ticks_left, before.ticks_left);
    assert_eq!(after.ticks_total, before.ticks_total);
    assert_eq!(after.path.iter().copied().collect::<Vec<_>>(), vec![2, 3]);
}

#[test]
fn atacar_no_meio_da_estrada_preserva_posicao_e_progresso() {
    let mut s = GameState::demo();
    let army = s.spawn_army_for_unit(Unit {
        id: 906,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    apply(&mut s, 1, Command::MoveArmy { army, to: 2 }).unwrap();
    tick(&mut s);
    apply(&mut s, 1, Command::CancelArmyMove { army }).unwrap();
    let before = s.armies[&army].movement.as_ref().unwrap().clone();

    apply(&mut s, 1, Command::AttackProvince { army, target: 2 }).unwrap();
    let after = s.armies[&army].movement.as_ref().unwrap();

    assert_eq!(s.armies[&army].location, 1);
    assert_eq!(after.ticks_left, before.ticks_left);
    assert_eq!(after.ticks_total, before.ticks_total);
    assert_eq!(after.path.iter().copied().collect::<Vec<_>>(), vec![2]);
    assert!(after.stop.is_none());
    assert!(!s.armies[&army].paused);
    assert_eq!(s.armies[&army].attack_target, Some(2));
}

#[test]
fn redirecionar_para_origem_inverte_no_ponto_atual() {
    let mut s = GameState::demo();
    let army = s.spawn_army_for_unit(Unit {
        id: 907,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    apply(&mut s, 1, Command::MoveArmy { army, to: 2 }).unwrap();
    tick(&mut s);
    let outbound = s.armies[&army].movement.as_ref().unwrap().clone();
    let elapsed = outbound.ticks_total - outbound.ticks_left;

    apply(&mut s, 1, Command::MoveArmy { army, to: 1 }).unwrap();
    let reversed = s.armies[&army].movement.as_ref().unwrap();
    assert_eq!(s.armies[&army].location, 2);
    assert_eq!(reversed.path.iter().copied().collect::<Vec<_>>(), vec![1]);
    assert_eq!(reversed.ticks_left, elapsed.max(1));
    assert_eq!(reversed.ticks_total, outbound.ticks_total);
}

#[test]
fn ponto_em_outra_estrada_usa_a_ponta_mais_proxima_do_trecho_atual() {
    let mut s = GameState::demo();
    let army = s.spawn_army_for_unit(Unit {
        id: 909,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    let mut movement = Movement::new(VecDeque::from([3]), 100, false);
    movement.ticks_left = 90;
    crate::commands::set_army_movement(&mut s, army, Some(movement));
    apply(
        &mut s,
        1,
        Command::MoveArmyToRoadPoint {
            army,
            from: 1,
            to: 2,
            progress_per_mille: 900,
        },
    )
    .unwrap();
    let army = &s.armies[&army];
    let movement = army.movement.as_ref().unwrap();
    assert_eq!(army.location, 3);
    assert_eq!(s.units[&909].location, 3);
    assert_eq!(movement.ticks_left, 10);
    assert_eq!(movement.path, VecDeque::from([2, 1]));
    assert_eq!(
        movement.stop,
        Some(MovementStop {
            from: 2,
            to: 1,
            progress_per_mille: 100
        })
    );
}

#[test]
fn recuar_para_ponto_ja_percorrido_inverte_e_agenda_parada() {
    let mut s = GameState::demo();
    let army = s.spawn_army_for_unit(Unit {
        id: 908,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    apply(&mut s, 1, Command::MoveArmy { army, to: 2 }).unwrap();
    tick(&mut s);
    let outbound = s.armies[&army].movement.as_ref().unwrap().clone();
    let current = ((u64::from(outbound.ticks_total - outbound.ticks_left) * 1000)
        / u64::from(outbound.ticks_total)) as u16;
    let behind = current / 2;

    apply(
        &mut s,
        1,
        Command::ReverseArmyToPoint {
            army,
            progress_per_mille: behind,
        },
    )
    .unwrap();
    let reversed = s.armies[&army].movement.as_ref().unwrap();
    assert_eq!(s.armies[&army].location, 2);
    assert_eq!(reversed.path.iter().copied().collect::<Vec<_>>(), vec![1]);
    assert_eq!(
        reversed.stop.as_ref().unwrap().progress_per_mille,
        1000 - behind
    );
    let original_owner = s.provinces[&2].owner;
    tick(&mut s);
    assert_eq!(s.provinces[&2].owner, original_owner);
}

#[test]
fn infantaria_conquista_provincias_atravessadas_e_danifica_construcoes() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    s.provinces.get_mut(&2).unwrap().buildings.insert(
        BuildingKind::Barracks,
        BuildingInstance {
            kind: BuildingKind::Barracks,
            hp: 100,
            max_hp: 100,
        },
    );
    let army = s.spawn_army_for_unit(Unit {
        id: 906,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    apply(&mut s, 1, Command::MoveArmy { army, to: 3 }).unwrap();
    let first_leg = s.armies[&army].movement.as_ref().unwrap().ticks_left;

    run(&mut s, first_leg);
    assert_eq!(s.provinces[&2].owner, Some(1));
    assert_eq!(s.provinces[&2].buildings[&BuildingKind::Barracks].hp, 75);
    assert!(s.armies[&army].movement.is_some());

    let second_leg = s.armies[&army].movement.as_ref().unwrap().ticks_left;
    run(&mut s, second_leg);
    assert_eq!(s.provinces[&3].owner, Some(1));
}

#[test]
fn combate_bloqueia_marcha_mas_permite_recuar_para_outra_provincia_propria() {
    let mut s = GameState::demo();
    let attacker = s.spawn_army_for_unit(Unit {
        id: 911,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });
    s.armies.get_mut(&attacker).unwrap().previous_location = Some(1);
    s.spawn_army_for_unit(Unit {
        id: 912,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });

    assert_eq!(
        apply(
            &mut s,
            1,
            Command::MoveArmy {
                army: attacker,
                to: 1
            }
        ),
        Err(CommandError::InvalidTarget)
    );
    let retreat = Command::RetreatArmy {
        army: attacker,
        to: 3,
    };
    assert_eq!(
        apply(&mut s, 1, retreat.clone()),
        Err(CommandError::DestinationHostile)
    );
    s.provinces.get_mut(&3).unwrap().owner = Some(1);
    assert_eq!(apply(&mut s, 1, retreat), Ok(()));
    assert_eq!(
        s.armies[&attacker].movement.as_ref().unwrap().path.front(),
        Some(&3)
    );
    assert!(s.armies[&attacker]
        .movement
        .as_ref()
        .is_some_and(|movement| movement.retreating));
}

#[test]
fn audit_producao_cancelada_ao_perder_provincia() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    apply(
        &mut s,
        1,
        Command::Produce {
            province: 1,
            kind: UnitKind::Infantry,
        },
    )
    .unwrap();
    assert_eq!(s.production.len(), 1);
    // J2 conquista província 1 antes da produção terminar.
    s.spawn_army_for_unit(Unit {
        id: 99,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    let build = s.config.unit(UnitKind::Infantry).build_ticks;
    run(&mut s, build + 1);
    assert_eq!(s.provinces[&1].owner, Some(2));
    assert!(
        !s.units.values().any(|u| u.owner == 1),
        "unidade de J1 não pode nascer em província conquistada por J2"
    );
}

#[test]
fn audit_aviacao_nao_conquista_e_respeita_missao() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 140,
            max_hp: 140,
        },
    );
    let air_army = s.spawn_army_for_unit(Unit {
        id: 1,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 120,
        location: 1,
        movement: None,
        supplied: true,
    });
    // MoveArmy para província sem Base Aérea aliada deve ser recusado.
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::MoveArmy {
                army: air_army,
                to: 2
            }
        ),
        Err(CommandError::BuildingRequired)
    );
    // Mesmo parada em província neutra (2), aeronave nunca conquista território.
    s.units.get_mut(&1).unwrap().location = 2;
    s.armies.get_mut(&air_army).unwrap().location = 2;
    tick(&mut s);
    assert_eq!(
        s.provinces[&2].owner, None,
        "aeronave nunca deve capturar província"
    );
    // Durante missão aérea ativa, parar cancela a ação e agenda retorno; fortificar continua bloqueado.
    s.units.get_mut(&1).unwrap().location = 1;
    s.armies.get_mut(&air_army).unwrap().location = 1;
    apply(
        &mut s,
        1,
        Command::LaunchAirMission {
            army: air_army,
            target: 2,
            mission: AirMissionKind::Recon,
        },
    )
    .unwrap();
    apply(&mut s, 1, Command::CancelArmyMove { army: air_army }).unwrap();
    let canceled = s.armies[&air_army].air_mission.as_ref().unwrap();
    assert_eq!(canceled.kind, AirMissionKind::Recon);
    assert!(canceled.returning);
    assert_eq!(canceled.patrol_fuel_ticks, 0);
    assert_eq!(
        apply(&mut s, 1, Command::FortifyArmy { army: air_army }),
        Err(CommandError::InvalidTarget)
    );
}

#[test]
fn somente_infantaria_conquista_territorio() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    let tank = s.spawn_army_for_unit(Unit {
        id: 801,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });

    tick(&mut s);
    assert_eq!(s.provinces[&2].owner, None);

    s.spawn_army_for_unit(Unit {
        id: 802,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    tick(&mut s);
    assert_eq!(s.provinces[&2].owner, Some(1));
    assert_eq!(s.armies[&tank].location, 2);
}

#[test]
fn audit_fow_oculta_origem_missil_e_bombard_target() {
    let mut s = GameState::demo();
    // Míssil de J2 lançado da província 4 (fora da visão de J1) rumo à província 2 (visível a J1).
    s.missiles.push(MissileFlight {
        launch_position: None,
        target_army: None,
        target_position: None,
        id: 1,
        owner: 2,
        from: 4,
        target: 2,
        ticks_left: 3,
        ticks_total: 3,
        hp: 50,
    });
    let view = s.visible_for(1);
    assert_eq!(view.missiles.len(), 1);
    assert_eq!(
        view.missiles[0].from, 2,
        "origem do míssil inimigo na névoa não deve vazar"
    );
}

#[test]
fn navio_nao_cruza_terra_entre_portos_vizinhos() {
    let mut s = GameState::default();
    let nb = |id, km, sea| Neighbor { id, km, sea };
    let port = || {
        BTreeMap::from([(
            BuildingKind::Port,
            BuildingInstance {
                kind: BuildingKind::Port,
                hp: 200,
                max_hp: 200,
            },
        )])
    };
    let mk = |id, is_sea, neighbors, buildings| Province {
        id,
        name: format!("P{id}"),
        owner: if is_sea { None } else { Some(1) },
        terrain: if is_sea {
            Terrain::Sea
        } else {
            Terrain::Plains
        },
        is_sea,
        neighbors,
        income: Resources::default(),
        buildings,
        morale: 100,
        occupation_ticks: 0,
        victory_points: if is_sea { 0 } else { 1 },
        is_key_province: false,
    };
    // Portos 1 e 2 vizinhos por terra (50 km) e ligados pelo mar 10 (2 x 400 km):
    // pela terra seria bem mais curto, mas navio só navega em ligações com mar.
    s.provinces.insert(
        1,
        mk(1, false, vec![nb(2, 50, false), nb(10, 400, true)], port()),
    );
    s.provinces.insert(
        2,
        mk(2, false, vec![nb(1, 50, false), nb(10, 400, true)], port()),
    );
    s.provinces.insert(
        10,
        mk(
            10,
            true,
            vec![nb(1, 400, true), nb(2, 400, true)],
            BTreeMap::new(),
        ),
    );
    let kinds = [UnitKind::Navy];
    assert_eq!(
        crate::commands::army_edge_ticks_for_player(&s, 1, 1, 2, &kinds),
        None,
        "ligação terra-terra não pode ser navegável"
    );
    let path =
        crate::commands::find_army_path_for_player(&s, 1, 1, 2, &kinds).expect("há rota pelo mar");
    assert_eq!(Vec::from(path), vec![10, 2]);
    let path = crate::commands::find_army_path(&s.provinces, 1, 2, &kinds, &s.config)
        .expect("há rota pelo mar");
    assert_eq!(Vec::from(path), vec![10, 2]);
}

#[test]
fn ligacao_marinha_de_terra_a_terra_nao_vira_estrada_para_o_bot() {
    let mut s = GameState::demo();
    let edge = s
        .provinces
        .get_mut(&2)
        .unwrap()
        .neighbors
        .iter_mut()
        .find(|edge| edge.id == 1)
        .unwrap();
    edge.sea = true;
    assert_eq!(s.edge_type(2, 1), None);
    let army = s.spawn_army_for_unit(Unit {
        id: 932,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    assert_eq!(
        apply(&mut s, 2, Command::MoveArmy { army, to: 1 }),
        Err(CommandError::NoPath)
    );
    let mut old_route = Movement::new(VecDeque::from([1]), 100, false);
    old_route.ticks_left = 25;
    crate::commands::set_army_movement(&mut s, army, Some(old_route));
    movement(&mut s);
    assert_eq!(s.armies[&army].location, 2);
    assert!(s.armies[&army].movement.is_none());
}

#[test]
fn tropa_embarcada_usa_defesa_do_transporte_e_nao_ataca() {
    let mut s = GameState::demo();
    let mut stats = s.config.unit(UnitKind::Navy).clone();
    stats.defense = 10_000;
    let ship_id = crate::config::GameConfig::default().transport_ship_id;
    s.config.unit_definitions.insert(
        ship_id.clone(),
        crate::config::UnitDefinition {
            id: ship_id,
            name: "RFA Lyme Bay".into(),
            kind: UnitKind::Navy,
            stats,
        },
    );
    let transport = s.spawn_army_for_unit(Unit {
        id: 930,
        owner: 1,
        kind: UnitKind::Artillery,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.spawn_army_for_unit(Unit {
        id: 931,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.armies.get_mut(&transport).unwrap().amphibious = AmphibiousState::TransportShip;
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::AttackProvince {
                army: transport,
                target: 2
            }
        ),
        Err(CommandError::InvalidTarget)
    );
    combat(&mut s);
    assert_eq!(s.units[&930].hp, 99);
    assert_eq!(s.units[&931].hp, 100);
    assert!(s.ranged_impacts.is_empty());
}

#[test]
fn con_navegacao_embarque_anfibio_e_preferencia_terrestre() {
    let mut s = GameState::default();
    s.config.victory_control_percent = 100;
    s.victory_points_target = Some(999);
    s.config.embark_ticks = 4;
    let nb = |id, km, sea| Neighbor { id, km, sea };
    let mk = |id, is_sea, owner, neighbors| Province {
        id,
        name: format!("P{id}"),
        owner,
        terrain: if is_sea {
            Terrain::Sea
        } else {
            Terrain::Plains
        },
        is_sea,
        neighbors,
        income: Resources::default(),
        buildings: BTreeMap::new(),
        morale: 100,
        occupation_ticks: 0,
        victory_points: if is_sea { 0 } else { 1 },
        is_key_province: false,
    };
    // Rota 1 -> 2 (terra, 300km) -> 3 (terra, 300km) vs. 1 -> 10 (mar, 100km) -> 3 (mar, 100km).
    // Pela distância pura o mar parece menor, mas com embark_ticks=4 em 1->10 e 10->3,
    // o Dijkstra deve preferir a rota terrestre 1 -> 2 -> 3!
    s.provinces.insert(
        1,
        mk(
            1,
            false,
            Some(1),
            vec![nb(2, 300, false), nb(10, 100, true)],
        ),
    );
    s.provinces.insert(
        2,
        mk(
            2,
            false,
            Some(1),
            vec![nb(1, 300, false), nb(3, 300, false)],
        ),
    );
    s.provinces.insert(
        3,
        mk(3, false, None, vec![nb(2, 300, false), nb(10, 100, true)]),
    );
    s.provinces.insert(
        10,
        mk(10, true, None, vec![nb(1, 100, true), nb(3, 100, true)]),
    );
    // A travessia costeira dispensa o porto de produção nos dois lados.
    assert_eq!(
        crate::commands::find_army_path_for_player(&s, 1, 1, 10, &[UnitKind::Infantry]),
        Some(VecDeque::from([10]))
    );
    assert!(
        crate::commands::army_edge_ticks_for_player(&s, 1, 10, 3, &[UnitKind::Infantry]).is_some()
    );
    s.players.insert(
        1,
        Player {
            id: 1,
            name: "J1".into(),
            resources: Resources {
                money: 1000,
                metal: 200,
                oil: 200_000,
            },
            fuel_ground: 144_000,
            fuel_aviation: 20_000,
            fuel_ground_credit_ml: 0,
            fuel_aviation_credit_ml: 0,
            ordnance: Default::default(),
            refining: RefiningSettings::default(),
            core_provinces: BTreeSet::from([1]),
            researched_techs: BTreeSet::new(),
            active_research: None,
            research_speed_pct: 100,
            recon_reveals: BTreeMap::new(),
            intel_reports: Vec::new(),
        },
    );
    s.next_unit_id = 1;
    s.next_army_id = 1;

    let land_army = s.spawn_army_for_unit(Unit {
        id: 1,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    let navy_army = s.spawn_army_for_unit(Unit {
        id: 2,
        owner: 1,
        kind: UnitKind::Navy,
        hp: 180,
        location: 10,
        movement: None,
        supplied: true,
    });

    // 1) Bloqueio naval em terra sem Porto.
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::MoveArmy {
                army: navy_army,
                to: 2
            }
        ),
        Err(CommandError::NoPath)
    );

    // 2) Dijkstra prefere rota terrestre (1 -> 2 -> 3) em vez de embarque caro (1 -> 10 -> 3).
    let path =
        crate::commands::find_army_path_for_player(&s, 1, 1, 3, &[UnitKind::Infantry]).unwrap();
    assert_eq!(path.into_iter().collect::<Vec<_>>(), vec![2, 3]);

    let mut shortcuts = s.clone();
    shortcuts.config.embark_ticks = 1;
    for province in shortcuts.provinces.values_mut() {
        for edge in &mut province.neighbors {
            if !edge.sea {
                edge.km = 450;
            }
        }
    }
    shortcuts.config.land_route_water_cost_pct = 100;
    let path =
        crate::commands::find_army_path_for_player(&shortcuts, 1, 1, 3, &[UnitKind::Infantry]);
    assert_eq!(path, Some(VecDeque::from([10, 3])));

    let mut coastal = s.clone();
    let mut march = Movement::new(VecDeque::from([2]), 100, false);
    march.ticks_left = 90;
    crate::commands::set_army_movement(&mut coastal, land_army, Some(march));
    apply(
        &mut coastal,
        1,
        Command::MoveArmy {
            army: land_army,
            to: 10,
        },
    )
    .unwrap();
    let route = coastal.armies[&land_army].movement.as_ref().unwrap();
    assert_eq!(route.path, VecDeque::from([1, 10]));
    assert_eq!(route.ticks_left, 10);
    shortcuts.config.land_route_water_cost_pct = 300;
    let path =
        crate::commands::find_army_path_for_player(&shortcuts, 1, 1, 3, &[UnitKind::Infantry]);
    assert_eq!(path, Some(VecDeque::from([2, 3])));
    shortcuts
        .provinces
        .get_mut(&1)
        .unwrap()
        .neighbors
        .retain(|edge| edge.sea);
    let path =
        crate::commands::find_army_path_for_player(&shortcuts, 1, 1, 3, &[UnitKind::Infantry]);
    assert_eq!(path, Some(VecDeque::from([10, 3])));

    shortcuts
        .provinces
        .get_mut(&1)
        .unwrap()
        .neighbors
        .push(nb(3, 1, true));
    assert!(crate::bot::decide_bot_commands(&shortcuts, 1)
        .iter()
        .any(|cmd| matches!(cmd, Command::MoveArmy { army, to: 10 } if *army == land_army)));

    // 3) Ciclo completo da FSM anfíbia: OnLand -> Embarking -> TransportShip -> Disembarking -> OnLand.
    apply(
        &mut s,
        1,
        Command::MoveArmyRoute {
            army: land_army,
            waypoints: vec![10, 3],
        },
    )
    .unwrap();
    assert_eq!(s.armies[&land_army].amphibious, AmphibiousState::OnLand);
    let ticks_before = s.armies[&land_army].movement.as_ref().unwrap().ticks_left;
    tick(&mut s);
    assert!(
        matches!(
            s.armies[&land_army].amphibious,
            AmphibiousState::Embarking {
                progress_ticks: 1,
                total_ticks: 4
            }
        ),
        "deve entrar em Embarking ao cruzar AmphibiousLink"
    );
    assert_eq!(s.armies[&land_army].location, 1, "imóvel durante Embarking");

    run(&mut s, 3);
    assert_eq!(
        s.armies[&land_army].movement.as_ref().unwrap().ticks_left,
        ticks_before
    );
    assert!(s.players[&1]
        .intel_reports
        .iter()
        .any(|report| report.category == "Embarque"));
    assert_eq!(
        s.armies[&land_army].amphibious,
        AmphibiousState::TransportShip,
        "após total_ticks de embarque deve virar TransportShip"
    );

    // Avança pelo mar até chegar à costa 3 e concluir Disembarking -> OnLand.
    let mut saw_disembark = false;
    for _ in 0..80 {
        tick(&mut s);
        if matches!(
            s.armies[&land_army].amphibious,
            AmphibiousState::Disembarking { .. }
        ) {
            saw_disembark = true;
        }
        if s.armies[&land_army].location == 3
            && s.armies[&land_army].amphibious == AmphibiousState::OnLand
        {
            break;
        }
    }
    assert!(saw_disembark, "deve passar por Disembarking ao tocar terra");
    assert_eq!(s.armies[&land_army].location, 3);
    assert_eq!(s.armies[&land_army].amphibious, AmphibiousState::OnLand);
}

#[test]
fn con_aviacao_raio_fallback_base_destruida_e_aa_passivo() {
    let mut s = GameState::demo();
    s.config.victory_control_percent = 100;
    s.config.air_mission_max_km = 900; // 1->2 (400km) OK, 1->4 (1200km) > combat_radius
    s.config
        .units
        .get_mut(&UnitKind::Aircraft)
        .unwrap()
        .flight_range_km = 900;
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 140,
            max_hp: 140,
        },
    );
    let air_army = s.spawn_army_for_unit(Unit {
        id: 1,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 120,
        location: 1,
        movement: None,
        supplied: true,
    });
    // Bateria Antiaérea inimiga em província 3 (adjacente à província 2 -> dentro do aa_radius!).
    let aa_army = s.spawn_army_for_unit(Unit {
        id: 2,
        owner: 2,
        kind: UnitKind::AntiAir,
        hp: 100,
        location: 3,
        movement: None,
        supplied: true,
    });

    // 1) Valida combat_radius: alvo 4 (1200km > 900km) -> OutOfRange.
    assert_eq!(
        apply(
            &mut s,
            1,
            Command::LaunchAirMission {
                army: air_army,
                target: 4,
                mission: AirMissionKind::Strike,
            }
        ),
        Err(CommandError::OutOfRange)
    );

    // 2) Lança missão sobre 2 (400km). Enquanto no ar em 2, a AA em 3 (aa_radius=1) dispara automaticamente!
    apply(
        &mut s,
        1,
        Command::LaunchAirMission {
            army: air_army,
            target: 2,
            mission: AirMissionKind::Recon,
        },
    )
    .unwrap();
    // Destrói a Base Aérea em 1 (HP cai abaixo de 40% -> inoperante) enquanto o avião está no ar!
    s.provinces
        .get_mut(&1)
        .unwrap()
        .buildings
        .get_mut(&BuildingKind::Airbase)
        .unwrap()
        .hp = 40; // 40/140 = 28% < 40% => inoperante!
    assert!(!s.provinces[&1].has_operational_building(BuildingKind::Airbase));

    tick(&mut s);
    // AA em 3 deve ter disparado (entrou em cooldown) e danificado o avião em 2!
    assert!(
        s.armies[&aa_army].aa_cooldown > 0,
        "bateria AA adjacente deve disparar automaticamente e entrar em cooldown"
    );
    // E como não existe outra Base Aérea operacional no ferry_radius, ao tentar retornar o esquadrão é destruído!
    assert!(
        !s.armies.contains_key(&air_army),
        "sem base alternativa operacional no ferry_radius, esquadrão deve cair/ser destruído"
    );
}

#[test]
fn con_combate_armor_class_stacking_radar_e_cura_em_base() {
    // 1) Penalidade de empilhamento acima de MAX_LAND_STACK (10):
    let cfg = crate::GameConfig::default();
    assert_eq!(cfg.stacking_efficiency_percent(10, false), 100);
    assert_eq!(cfg.stacking_efficiency_percent(12, false), 80);
    assert_eq!(cfg.stacking_efficiency_percent(30, false), 20);
    assert_eq!(cfg.stacking_efficiency_percent(6, true), 90);

    // 2) Matriz ArmorClass: Antiaérea tem bônus massivo contra Air/Missile, baixo contra Hard.
    let aa_st = cfg.unit(UnitKind::AntiAir);
    assert!(
        aa_st.bonus_against_armor(UnitKind::AntiAir, ArmorClass::Air)
            > aa_st.bonus_against_armor(UnitKind::AntiAir, ArmorClass::Hard) * 3
    );

    // 3) RadarContact: RadarStation detecta inimigo além do alcance visual como contato não identificado!
    let mut s = GameState::demo();
    // Quatro trechos de 100 km permanecem fora da visão direta, mas dentro
    // dos 450 km da estação de radar.
    for province in s.provinces.values_mut() {
        for neighbor in &mut province.neighbors {
            neighbor.km = 100;
        }
    }
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::RadarStation,
        BuildingInstance {
            kind: BuildingKind::RadarStation,
            hp: 100,
            max_hp: 100,
        },
    );
    // Adiciona província 5 ligada à 4 (distância 4 saltos de 1: fora da visão direta de profundidade 3, mas dentro do radar 4!).
    s.provinces.get_mut(&4).unwrap().neighbors.push(Neighbor {
        id: 5,
        km: 100,
        sea: false,
    });
    s.provinces.insert(
        5,
        Province {
            id: 5,
            name: "Extremo".into(),
            owner: Some(2),
            terrain: Terrain::Plains,
            is_sea: false,
            neighbors: vec![Neighbor {
                id: 4,
                km: 100,
                sea: false,
            }],
            income: Resources::default(),
            buildings: BTreeMap::new(),
            morale: 100,
            occupation_ticks: 0,
            victory_points: 1,
            is_key_province: false,
        },
    );
    s.spawn_army_for_unit(Unit {
        id: 9,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 5,
        movement: None,
        supplied: true,
    });
    let view = s.visible_for(1);
    assert!(
        !view.units.contains_key(&9),
        "estilo Conflict of Nations: RadarStation não revela composição exata fora da visão visual"
    );
    assert!(
        view.radar_contacts
            .iter()
            .any(|c| c.province == 5 && c.signature == DetectionSignature::GroundRadar),
        "RadarStation deve detectar unidade em P5 como contato não identificado GroundRadar"
    );

    // 4) Recuperação de HP em base operacional (núcleo suprido) no intervalo de economia.
    s.spawn_army_for_unit(Unit {
        id: 1,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 60,
        location: 1,
        movement: None,
        supplied: true,
    });
    run(&mut s, INCOME_INTERVAL as u32);
    assert!(
        s.units[&1].hp > 60,
        "unidade estacionada em base aliada suprida deve recuperar HP (hp={})",
        s.units[&1].hp
    );
}

#[test]
fn refino_proporcao_real_bloqueio_qav_sem_aviacao_e_otimizacao_pesquisa() {
    let mut s = GameState::demo();
    s.config.income_interval = 10;
    // Sem extração nas províncias: todo o refino vem exclusivamente do estoque de petróleo bruto.
    for p in s.provinces.values_mut() {
        p.income = Resources::default();
    }
    let lpb = i64::from(s.config.refining.liters_per_barrel);
    let batch_liters = lpb * i64::from(s.config.refining.barrels_per_cycle); // 50 bbl = 7_950 L
    {
        let pl = s.players.get_mut(&1).unwrap();
        pl.resources = Resources {
            money: 0,
            metal: 0,
            oil: lpb * 10 + batch_liters * 2, // 10 bbl reserva + 100 bbl no estoque
        };
        pl.fuel_ground = 0;
        pl.fuel_aviation = 0;
    }

    // 1) Sem aviação/Base Aérea, tentar habilitar QAV é ignorado (fica desabilitado).
    apply(
        &mut s,
        1,
        Command::SetRefining {
            auto_ground: true,
            auto_aviation: true,
            auto_byproducts: false,
            ground_rate_pct: Some(100),
            aviation_rate_pct: Some(100),
            byproducts_rate_pct: Some(0),
        },
    )
    .unwrap();
    assert!(!s.players[&1].refining.auto_aviation);

    // Roda 1 ciclo: consome 50 bbl (7_950 L) do estoque -> 72% Gasolina/Diesel, 0 QAV.
    let oil_before = s.players[&1].resources.oil;
    run(&mut s, 10);
    assert_eq!(oil_before - s.players[&1].resources.oil, batch_liters);
    assert_eq!(s.players[&1].fuel_ground, (batch_liters * 72) / 100);
    assert_eq!(s.players[&1].fuel_aviation, 0);

    // 2) Com Base Aérea + Factory + pesquisa de Destilação Aprimorada (+8% ground, +3% QAV),
    // o jogador habilita QAV e Outros derivados.
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 100,
            max_hp: 100,
        },
    );
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::Factory,
        BuildingInstance {
            kind: BuildingKind::Factory,
            hp: 100,
            max_hp: 100,
        },
    );
    s.config.techs.insert(
        "refining_distillation".into(),
        crate::config::TechDef {
            id: "refining_distillation".into(),
            name: "Destilação Aprimorada".into(),
            description: String::new(),
            cost: Resources::default(),
            research_ticks: 1,
            prerequisites: vec![],
            effects: vec![crate::config::TechEffect::RefiningEfficiency {
                ground_bonus_pct: 8,
                aviation_bonus_pct: 3,
                byproduct_bonus_pct: 0,
            }],
        },
    );
    s.players
        .get_mut(&1)
        .unwrap()
        .researched_techs
        .insert("refining_distillation".into());

    apply(
        &mut s,
        1,
        Command::SetRefining {
            auto_ground: true,
            auto_aviation: true,
            auto_byproducts: true,
            ground_rate_pct: Some(100),
            aviation_rate_pct: Some(100),
            byproducts_rate_pct: Some(100),
        },
    )
    .unwrap();
    assert!(s.players[&1].refining.auto_aviation);
    assert!(s.players[&1].refining.auto_byproducts);

    let fg_before = s.players[&1].fuel_ground;
    let money_before = s.players[&1].resources.money;
    let oil_mid = s.players[&1].resources.oil;
    run(&mut s, 10);
    // 50 bbl (7_950 L) do estoque -> 80% Gasolina/Diesel, 13% QAV, 18% Outros -> +$
    assert_eq!(oil_mid - s.players[&1].resources.oil, batch_liters);
    assert_eq!(
        s.players[&1].fuel_ground - fg_before,
        (batch_liters * 80) / 100
    );
    assert_eq!(s.players[&1].fuel_aviation, (batch_liters * 13) / 100);
    assert!(s.players[&1].resources.money > money_before);
}

#[test]
fn patrulha_agressiva_dispara_da_posicao_na_orbita() {
    let mut s = GameState::demo();
    s.config.air_centers.insert(1, [0, 0]);
    let stats = s.config.units.get_mut(&UnitKind::Aircraft).unwrap();
    stats.attack_range_km = 100;
    stats.radar_range_km = 80;
    let air = s.spawn_army_for_unit(Unit {
        id: 881,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 120,
        location: 1,
        movement: None,
        supplied: true,
    });
    let mission = AirMission {
        kind: AirMissionKind::Patrol,
        home_base: 1,
        target: 1,
        returning: false,
        point: Some([0, 0]),
        sortie: None,
        leg_origin: None,
        patrol_fuel_ticks: 20,
        intercept_cooldown_ticks: 0,
    };
    s.tick = air % 5;
    let from = crate::commands::air_current_point(&s, &s.armies[&air], &mission).unwrap();
    assert_ne!(from, [0, 0]);
    s.armies.get_mut(&air).unwrap().air_mission = Some(mission);
    let target = [from[0] + 50_000, from[1]];
    s.config.air_centers.insert(2, target);
    s.spawn_army_for_unit(Unit {
        id: 882,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    combat(&mut s);
    assert!(s.ranged_impacts.is_empty());
    s.config.aggressive_air_patrol = true;
    combat(&mut s);
    let salvo = s.ranged_impacts.first().unwrap();
    assert_eq!(
        salvo.visual.as_ref().unwrap().coordinates,
        Some([from, target])
    );
    assert_eq!(s.units[&882].hp, 100);
    assert!(s.armies[&air].ranged_cooldown_ticks > 0);
    s.tick = salvo.impact_tick;
    combat(&mut s);
    assert!(s.units[&882].hp < 100);
    let loss = 100 - s.units[&882].hp;
    assert!(s.players[&1]
        .intel_reports
        .iter()
        .any(|report| report.category == "Rajada aérea"
            && report.detail.contains(&format!("−{loss} HP"))));
}

#[test]
fn infantaria_muda_de_estrada_no_entroncamento_sem_conquista() {
    let mut s = GameState::demo();
    let template = s.provinces[&1].clone();
    for (id, neighbors) in [
        (101, vec![102]),
        (102, vec![101, 103, 104, 105]),
        (103, vec![102]),
        (104, vec![102]),
        (105, vec![102]),
    ] {
        s.provinces.insert(
            id,
            Province {
                id,
                owner: None,
                neighbors: neighbors
                    .into_iter()
                    .map(|id| Neighbor {
                        id,
                        km: 50,
                        sea: false,
                    })
                    .collect(),
                victory_points: 0,
                ..template.clone()
            },
        );
    }
    s.road_junctions.insert(102);
    s.players.get_mut(&1).unwrap().fuel_ground = 100_000;
    let army = s.spawn_army_for_unit(Unit {
        id: 990,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 101,
        movement: None,
        supplied: true,
    });
    apply(&mut s, 1, Command::MoveArmy { army, to: 103 }).unwrap();
    let mut march = s.armies[&army].movement.clone().unwrap();
    march.ticks_total = 20;
    march.ticks_left = 10;
    let elapsed = march.ticks_left;
    crate::commands::set_army_movement(&mut s, army, Some(march));
    apply(
        &mut s,
        1,
        Command::MoveArmyToRoadPoint {
            army,
            from: 102,
            to: 104,
            progress_per_mille: 500,
        },
    )
    .unwrap();
    let march = s.armies[&army].movement.as_ref().unwrap();
    assert_eq!(s.armies[&army].location, 101);
    assert_eq!(march.ticks_left, elapsed);
    assert_eq!(march.path, VecDeque::from([102, 104]));

    apply(&mut s, 1, Command::MoveArmy { army, to: 102 }).unwrap();
    let remaining = s.armies[&army].movement.as_ref().unwrap().ticks_left;
    for _ in 0..remaining {
        movement(&mut s);
    }
    assert_eq!(s.armies[&army].location, 102);
    super::conquest::capture(&mut s);
    assert_eq!(s.provinces[&102].owner, None);
}

#[test]
fn archer_ao_inverter_na_estrada_nao_entra_no_combate_da_provincia() {
    let mut state = GameState::demo();
    let archer = state.spawn_army_for_unit(Unit {
        id: 901,
        owner: 1,
        kind: UnitKind::Artillery,
        hp: 3,
        location: 1,
        movement: None,
        supplied: true,
    });
    state.spawn_army_for_unit(Unit {
        id: 902,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });
    let mut route = Movement::new(VecDeque::from([2]), 100, false);
    route.ticks_left = 60;
    route.stop = Some(MovementStop {
        from: 1,
        to: 2,
        progress_per_mille: 400,
    });
    crate::commands::set_army_movement(&mut state, archer, Some(route));
    state.armies.get_mut(&archer).unwrap().paused = true;

    apply(
        &mut state,
        1,
        Command::MoveArmy {
            army: archer,
            to: 1,
        },
    )
    .unwrap();
    tick(&mut state);

    assert_eq!(state.units.get(&901).map(|unit| unit.hp), Some(3));
    assert_eq!(state.units[&902].hp, 200);
    assert_eq!(
        state.armies[&archer].movement.as_ref().unwrap().ticks_left,
        39
    );
}

#[test]
fn consumo_fracionario_preserva_mililitros_entre_trechos() {
    let mut state = GameState::demo();
    state
        .config
        .units
        .get_mut(&UnitKind::Infantry)
        .unwrap()
        .fuel_milliliters_per_km = Some(250);
    state.players.get_mut(&1).unwrap().fuel_ground = 1;
    for (from, to) in [(1, 2), (2, 1)] {
        state
            .provinces
            .get_mut(&from)
            .unwrap()
            .neighbors
            .iter_mut()
            .find(|n| n.id == to)
            .unwrap()
            .km = 1;
    }
    let army = state.spawn_army_for_unit(Unit {
        id: 999,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    for (destination, credit) in [(2, 750), (1, 500), (2, 250), (1, 0)] {
        crate::commands::set_army_movement(
            &mut state,
            army,
            Some(Movement::new(VecDeque::from([destination]), 1, false)),
        );
        movement(&mut state);
        assert_eq!(state.armies[&army].location, destination);
        assert_eq!(state.players[&1].fuel_ground, 0);
        assert_eq!(state.players[&1].fuel_ground_credit_ml, credit);
    }
    crate::commands::set_army_movement(
        &mut state,
        army,
        Some(Movement::new(VecDeque::from([2]), 1, false)),
    );
    movement(&mut state);
    assert_eq!(state.armies[&army].location, 1);
}

#[test]
fn base_aerea_muda_de_dono_e_perde_um_quarto_da_vida_a_cada_conquista() {
    let mut state = GameState::demo();
    let province = state.provinces.get_mut(&2).unwrap();
    province.owner = Some(2);
    province.buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 140,
            max_hp: 140,
        },
    );
    for (owner, expected) in [(1, Some(105)), (2, Some(70)), (1, Some(35)), (2, None)] {
        state.units.insert(
            911,
            Unit {
                id: 911,
                owner,
                kind: UnitKind::Infantry,
                hp: 100,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
        capture(&mut state);
        assert_eq!(state.provinces[&2].owner, Some(owner));
        assert_eq!(
            state.provinces[&2]
                .buildings
                .get(&BuildingKind::Airbase)
                .map(|base| base.hp),
            expected
        );
        capture(&mut state);
        assert_eq!(
            state.provinces[&2]
                .buildings
                .get(&BuildingKind::Airbase)
                .map(|base| base.hp),
            expected
        );
    }
}

#[test]
fn tropa_terrestre_destroi_aeronave_pousada_sem_sofrer_contra_ataque() {
    let mut state = GameState::demo();
    state.provinces.get_mut(&4).unwrap().owner = Some(2);
    state.spawn_army_for_unit(Unit {
        id: 912,
        owner: 2,
        kind: UnitKind::Aircraft,
        hp: 1,
        location: 4,
        movement: None,
        supplied: true,
    });
    state.spawn_army_for_unit(Unit {
        id: 913,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 4,
        movement: None,
        supplied: true,
    });
    combat(&mut state);
    capture(&mut state);
    assert!(!state.units.contains_key(&912));
    assert_eq!(state.units[&913].hp, 100);
    assert_eq!(state.provinces[&4].owner, Some(1));
}

#[test]
fn fabrica_produz_bombas_e_misseis_so_apos_as_pesquisas() {
    let mut state = GameState::demo();
    state.config.ordnance = Some(crate::config::OrdnanceConfig {
        cycle_ticks: 10,
        bombs_per_cycle: 1,
        bomb_building_damage: 60,
        missiles_per_cycle: 2,
        stockpile_limit: 3,
        bomb_research: "bombas".into(),
        missile_research: "misseis".into(),
    });
    state.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::MunitionsPlant,
        BuildingInstance {
            kind: BuildingKind::MunitionsPlant,
            hp: 100,
            max_hp: 100,
        },
    );
    state.tick = 10;
    crate::engine::ordnance::production(&mut state);
    assert!(state.players[&1].ordnance.is_empty());

    let player = state.players.get_mut(&1).unwrap();
    player.researched_techs.insert("bombas".into());
    crate::engine::ordnance::production(&mut state);
    assert_eq!(state.players[&1].ordnance.bombs, 1);
    assert_eq!(state.players[&1].ordnance.missiles, 0);

    state
        .players
        .get_mut(&1)
        .unwrap()
        .researched_techs
        .insert("misseis".into());
    state.tick = 20;
    crate::engine::ordnance::production(&mut state);
    state.tick = 30;
    crate::engine::ordnance::production(&mut state);
    assert_eq!(state.players[&1].ordnance.bombs, 3);
    assert_eq!(state.players[&1].ordnance.missiles, 3);
}

#[test]
fn bombardeio_acerta_em_duas_provincias_no_raio_e_volta_para_base() {
    let mut state = GameState::demo();
    let root = state.provinces.get_mut(&1).unwrap();
    root.buildings.insert(
        BuildingKind::Airbase,
        BuildingInstance {
            kind: BuildingKind::Airbase,
            hp: 140,
            max_hp: 140,
        },
    );
    state.config.ordnance = Some(crate::config::OrdnanceConfig {
        cycle_ticks: 10,
        bombs_per_cycle: 1,
        bomb_building_damage: 60,
        missiles_per_cycle: 1,
        stockpile_limit: 10,
        bomb_research: "bombas".into(),
        missile_research: "misseis".into(),
    });
    state.config.air_centers = BTreeMap::from([
        (1, [0, 0]),
        (2, [990_000, 0]),
        (3, [1_010_000, 0]),
        (4, [1_500_000, 0]),
    ]);
    let army = state.spawn_army_for_unit(Unit {
        id: 991,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 120,
        location: 1,
        movement: None,
        supplied: true,
    });
    for (id, owner, location, kind) in [
        (992, 2, 2, UnitKind::Infantry),
        (993, 2, 3, UnitKind::Aircraft),
        (994, 2, 4, UnitKind::Infantry),
        (995, 1, 2, UnitKind::Infantry),
    ] {
        state.spawn_army_for_unit(Unit {
            id,
            owner,
            kind,
            hp: 100,
            location,
            movement: None,
            supplied: true,
        });
    }
    for (id, owner, hp) in [(2, 2, 100), (3, 1, 100), (4, 2, 100)] {
        let province = state.provinces.get_mut(&id).unwrap();
        province.owner = Some(owner);
        province.buildings.insert(
            BuildingKind::Factory,
            BuildingInstance {
                kind: BuildingKind::Factory,
                hp,
                max_hp: hp,
            },
        );
    }
    let order = Command::BombardPoint {
        army,
        point: [1_000_000, 0],
    };
    assert_eq!(
        apply(&mut state, 1, order.clone()),
        Err(CommandError::TechRequired)
    );
    state
        .players
        .get_mut(&1)
        .unwrap()
        .researched_techs
        .insert("bombas".into());
    assert_eq!(
        apply(&mut state, 1, order.clone()),
        Err(CommandError::BombardmentUnavailable)
    );
    state
        .config
        .units
        .get_mut(&UnitKind::Aircraft)
        .unwrap()
        .bombing_radius_km = Some(25);
    assert_eq!(
        apply(&mut state, 1, order.clone()),
        Err(CommandError::NotEnoughOrdnance)
    );
    state.players.get_mut(&1).unwrap().ordnance.bombs = 1;
    apply(&mut state, 1, order).unwrap();
    assert_eq!(state.players[&1].ordnance.bombs, 0);
    let outbound = state.armies[&army].movement.as_ref().unwrap().ticks_left;
    for _ in 0..outbound {
        movement(&mut state);
    }
    assert!(state.units[&992].hp < 100);
    assert!(state.units[&993].hp < 100);
    assert_eq!(state.units[&994].hp, 100);
    assert_eq!(state.units[&995].hp, 100);
    assert_eq!(state.provinces[&2].buildings[&BuildingKind::Factory].hp, 40);
    assert_eq!(
        state.provinces[&3].buildings[&BuildingKind::Factory].hp,
        100
    );
    assert_eq!(
        state.provinces[&4].buildings[&BuildingKind::Factory].hp,
        100
    );
    assert!(state.armies[&army].air_mission.as_ref().unwrap().returning);
    let returning = state.armies[&army].movement.as_ref().unwrap().ticks_left;
    for _ in 0..returning {
        movement(&mut state);
    }
    assert_eq!(state.armies[&army].location, 1);
    assert!(state.armies[&army].air_mission.is_none());
}

#[test]
fn editar_rota_preserva_destino_posicao_e_pausa() {
    let mut state = GameState::demo();
    let army = state.spawn_army_for_unit(Unit {
        id: 1,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    apply(
        &mut state,
        1,
        Command::MoveArmyRoute {
            army,
            waypoints: vec![2],
        },
    )
    .unwrap();
    state.armies.get_mut(&army).unwrap().paused = true;

    let edit = |expected_path, waypoints| Command::EditArmyRoute {
        army,
        from: 1,
        expected_path,
        waypoints,
    };
    let before = state.armies[&army].movement.clone().unwrap();
    assert!(apply(&mut state, 1, edit(vec![2], vec![3])).is_err());
    assert!(apply(&mut state, 1, edit(vec![2, 3], vec![3, 2])).is_err());
    assert_eq!(
        state.armies[&army].movement.as_ref().unwrap().path,
        before.path
    );

    apply(&mut state, 1, edit(vec![2], vec![3, 2])).unwrap();
    let edited = state.armies[&army].movement.as_ref().unwrap();
    assert_eq!(state.armies[&army].location, 1);
    assert_eq!(edited.ticks_left, before.ticks_left);
    assert_eq!(edited.ticks_total, before.ticks_total);
    assert_eq!(
        edited.path.iter().copied().collect::<Vec<_>>(),
        vec![2, 3, 2]
    );
    assert_eq!(state.units[&1].movement.as_ref().unwrap().path, edited.path);
    assert!(state.armies[&army].paused);
}

#[test]
fn missil_guiado_acerta_o_exercito_selecionado_apos_mudar_de_provincia() {
    let mut state = GameState::demo();
    state.config.air_centers = BTreeMap::from([(1, [0, 0]), (2, [100_000, 0]), (3, [200_000, 0])]);
    state.config.antiair_intercept_chance_percent = 0;
    state.config.missile_unit_damage = 20;
    state.config.missile_max_km = 100;
    state.config.missile_blast_radius_km = 0;
    state.provinces.get_mut(&3).unwrap().owner = Some(1);
    let make_unit = |id, location| Unit {
        id,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location,
        movement: None,
        supplied: true,
    };
    let target = state.spawn_army_for_unit(make_unit(905, 3));
    state.spawn_army_for_unit(make_unit(906, 2));
    state.missiles.push(MissileFlight {
        id: 1,
        owner: 1,
        from: 1,
        target: 2,
        target_army: Some(target),
        target_position: Some([100_000, 0]),
        launch_position: Some([0, 0]),
        ticks_left: 1,
        ticks_total: 1,
        hp: 100,
    });
    missiles(&mut state);
    assert_eq!(state.units[&905].hp, 80);
    assert_eq!(state.units[&906].hp, 100);
}

#[test]
fn missil_sem_contato_cai_na_ultima_posicao_e_so_atinge_inimigos_no_raio() {
    let mut state = GameState::demo();
    state.config.air_centers = BTreeMap::from([
        (1, [0, 0]),
        (2, [100_000, 0]),
        (3, [200_000, 0]),
        (4, [110_000, 0]),
    ]);
    state.config.missile_unit_damage = 20;
    state.config.missile_blast_radius_km = 2;
    state.config.missile_max_km = 100;
    let spawn = |state: &mut GameState, id, owner, location| {
        state.spawn_army_for_unit(Unit {
            id,
            owner,
            kind: UnitKind::Infantry,
            hp: 100,
            location,
            movement: None,
            supplied: true,
        })
    };
    let target = spawn(&mut state, 907, 2, 3);
    spawn(&mut state, 908, 2, 4);
    spawn(&mut state, 909, 1, 4);
    state.missiles.push(MissileFlight {
        id: 1,
        owner: 1,
        from: 1,
        target: 2,
        target_army: Some(target),
        target_position: Some([100_000, 0]),
        launch_position: Some([0, 0]),
        ticks_left: 2,
        ticks_total: 2,
        hp: 100,
    });
    for province in state.provinces.values_mut() {
        province.owner = Some(2);
        province.neighbors.clear();
    }
    assert!(!state.visible_for(1).armies.contains_key(&target));
    missiles(&mut state);
    assert_eq!(state.missiles[0].target_army, None);
    assert_eq!(state.missiles[0].target_position, Some([100_000, 0]));
    missiles(&mut state);
    assert_eq!(state.units[&907].hp, 100);
    assert_eq!(state.units[&908].hp, 80);
    assert_eq!(state.units[&909].hp, 100);
}
