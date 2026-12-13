use super::*;
use crate::commands::{apply, Command};
use crate::engine::tick;

#[test]
fn fog_of_war_oculta_unidades_recursos_e_producao_inimiga() {
    let mut s = GameState::demo();
    apply(
        &mut s,
        2,
        Command::Produce {
            province: 4,
            kind: UnitKind::Infantry,
        },
    )
    .unwrap();

    let v1 = s.visible_for(1);
    assert!(v1.provinces[&1].visible);
    assert!(v1.provinces[&2].visible);
    assert!(!v1.provinces[&3].visible);
    assert!(!v1.provinces[&4].visible);
    assert!(v1.players[&1].resources.is_some());
    assert!(v1.players[&2].resources.is_none());
    assert!(v1.production.is_empty());

    let build = s.config.unit(UnitKind::Infantry).build_ticks;
    for _ in 0..build {
        tick(&mut s);
    }
    let v1_after = s.visible_for(1);
    assert!(!v1_after.units.contains_key(&1));

    s.units.insert(
        99,
        Unit {
            id: 99,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 120,
            location: 2,
            movement: None,
            supplied: true,
        },
    );
    let v1_recon = s.visible_for(1);
    assert!(v1_recon.provinces[&4].visible);
    assert!(!v1_recon.units.contains_key(&1));
}

#[test]
fn unidade_inimiga_aparece_dentro_do_alcance_visual_amigo() {
    let mut s = GameState::demo();
    for province in s.provinces.values_mut() {
        for neighbor in &mut province.neighbors {
            if matches!((province.id, neighbor.id), (2, 3) | (3, 2)) {
                neighbor.km = 200;
            }
        }
    }
    let friendly = s.spawn_army_for_unit(Unit {
        id: 101,
        owner: 1,
        kind: UnitKind::AntiAir,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    let enemy = s.spawn_army_for_unit(Unit {
        id: 102,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 3,
        movement: None,
        supplied: true,
    });

    let view = s.visible_for(1);
    assert!(view.armies.contains_key(&friendly));
    assert!(view.armies.contains_key(&enemy));
    assert!(view.units.contains_key(&102));
}

#[test]
fn infantaria_nao_revela_inimigo_alem_do_seu_alcance_em_km() {
    let mut s = GameState::demo();
    s.spawn_army_for_unit(Unit {
        id: 103,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    let distant_enemy = s.spawn_army_for_unit(Unit {
        id: 104,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 3,
        movement: None,
        supplied: true,
    });

    assert!(!s.visible_for(1).armies.contains_key(&distant_enemy));
}

#[test]
fn invasor_so_revela_defensor_quando_entra_no_raio_visual() {
    let mut s = GameState::demo();
    for province in s.provinces.values_mut() {
        for neighbor in &mut province.neighbors {
            if matches!((province.id, neighbor.id), (1, 2) | (2, 1)) {
                neighbor.km = 400;
            }
        }
    }
    let friendly = s.spawn_army_for_unit(Unit {
        id: 105,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    let enemy = s.spawn_army_for_unit(Unit {
        id: 106,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });
    let far = Movement::new(VecDeque::from([2]), 400, false);
    s.armies.get_mut(&friendly).unwrap().movement = Some(far.clone());
    s.units.get_mut(&105).unwrap().movement = Some(far);
    assert!(!s.visible_for(1).armies.contains_key(&enemy));

    s.armies
        .get_mut(&friendly)
        .unwrap()
        .movement
        .as_mut()
        .unwrap()
        .ticks_left = 100;
    s.units
        .get_mut(&105)
        .unwrap()
        .movement
        .as_mut()
        .unwrap()
        .ticks_left = 100;
    assert!(s.visible_for(1).armies.contains_key(&enemy));
}

#[test]
fn fog_nao_revela_rotas_inimigas_fora_da_visao() {
    let mut s = GameState::demo();
    // Unidade inimiga fora de visão (província 4) marchando para 2.
    let hidden_army = s.spawn_army_for_unit(Unit {
        id: 10,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 4,
        movement: None,
        supplied: true,
    });
    apply(
        &mut s,
        2,
        Command::MoveArmy {
            army: hidden_army,
            to: 2,
        },
    )
    .unwrap();

    // Unidade inimiga numa província alcançada pela visão direta da tropa de J1.
    let border_army = s.spawn_army_for_unit(Unit {
        id: 11,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    apply(
        &mut s,
        2,
        Command::MoveArmy {
            army: border_army,
            to: 4,
        },
    )
    .unwrap();

    // Unidade própria de J1 marchando para 4 mantém a rota completa.
    let own_army = s.spawn_army_for_unit(Unit {
        id: 12,
        owner: 1,
        kind: UnitKind::Tank,
        hp: 200,
        location: 1,
        movement: None,
        supplied: true,
    });
    apply(
        &mut s,
        1,
        Command::MoveArmy {
            army: own_army,
            to: 4,
        },
    )
    .unwrap();

    let v1 = s.visible_for(1);
    // Unidade/exército fora da visão nem existe no PlayerView de J1.
    assert!(!v1.units.contains_key(&10));
    assert!(!v1.armies.contains_key(&hidden_army));

    // A província pode ser conhecida sem que a tropa distante seja identificada.
    assert!(!v1.armies.contains_key(&border_army));

    // Exército próprio de J1 recebe rota completa [2, 3, 4] e ticks_total.
    let own_mv = v1.armies[&own_army].movement.as_ref().unwrap();
    assert_eq!(
        own_mv.path.iter().copied().collect::<Vec<_>>(),
        vec![2, 3, 4]
    );
    assert!(own_mv.ticks_total >= 1);
}

#[test]
fn inimigo_so_aparece_ao_entrar_em_territorio_amigo() {
    let mut s = GameState::demo();
    let enemy = s.spawn_army_for_unit(Unit {
        id: 20,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });

    assert!(!s.visible_for(1).armies.contains_key(&enemy));

    s.armies.get_mut(&enemy).unwrap().location = 1;
    s.units.get_mut(&20).unwrap().location = 1;

    assert!(s.visible_for(1).armies.contains_key(&enemy));
    assert!(s.visible_for(1).units.contains_key(&20));
}

#[test]
fn radar_de_aeronave_em_voo_acompanha_posicao_no_trecho() {
    let mut s = GameState::demo();
    let stats = s.config.units.get_mut(&UnitKind::Aircraft).unwrap();
    stats.radar_range_km = 150;
    stats.vision_range = 0;
    let aircraft = s.spawn_army_for_unit(Unit {
        id: 10_010,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    let movement = Movement {
        path: VecDeque::from([2]),
        ticks_left: 25,
        ticks_total: 100,
        retreating: false,
        stop: None,
        direct_km: None,
    };
    s.armies.get_mut(&aircraft).unwrap().movement = Some(movement.clone());
    s.units.get_mut(&10_010).unwrap().movement = Some(movement);

    let covered = s.radar_provinces_for(1);
    assert!(covered.contains(&2));
    assert!(!covered.contains(&3));
}

fn aircraft_flying_from_1_to_2(s: &mut GameState, radar_km: u32) {
    let stats = s.config.units.get_mut(&UnitKind::Aircraft).unwrap();
    stats.radar_range_km = radar_km;
    stats.vision_range = 0;
    let aircraft = s.spawn_army_for_unit(Unit {
        id: 10_020,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });
    // 75% do trecho de 400 km: a aeronave está a 100 km da província 2.
    let movement = Movement {
        path: VecDeque::from([2]),
        ticks_left: 25,
        ticks_total: 100,
        retreating: false,
        stop: None,
        direct_km: None,
    };
    s.armies.get_mut(&aircraft).unwrap().movement = Some(movement.clone());
    s.units.get_mut(&10_020).unwrap().movement = Some(movement);
}

#[test]
fn bonus_de_tecnologia_amplia_cobertura_de_radar_da_aeronave() {
    let mut s = GameState::demo();
    aircraft_flying_from_1_to_2(&mut s, 450);
    let air = DetectionSignature::AirRadar;
    assert!(!s.radar_provinces_for_signature(1, air).contains(&3));

    s.players
        .get_mut(&1)
        .unwrap()
        .researched_techs
        .insert("radar_network".into());

    // 450 + 112 (Rede de Radar) - 100 até a província 2 = 462 km >= 400 até a 3.
    assert!(s.radar_provinces_for_signature(1, air).contains(&3));
}

#[test]
fn visao_envia_cobertura_real_de_radar_por_dominio() {
    let mut s = GameState::demo();
    s.spawn_army_for_unit(Unit {
        id: 10_030,
        owner: 1,
        kind: UnitKind::AntiAir,
        hp: 100,
        location: 1,
        movement: None,
        supplied: true,
    });

    let view = s.visible_for(1);

    // Antiaérea só cobre o domínio aéreo, e só até seus 224 km.
    assert_eq!(view.provinces[&1].radar, RADAR_COVERAGE_AIR);
    assert_eq!(view.provinces[&2].radar, 0);

    aircraft_flying_from_1_to_2(&mut s, 450);
    let view = s.visible_for(1);
    assert_eq!(
        view.provinces[&2].radar,
        RADAR_COVERAGE_GROUND | RADAR_COVERAGE_NAVAL | RADAR_COVERAGE_AIR
    );
    assert_eq!(view.provinces[&3].radar, 0);
}

#[test]
fn invasor_aparece_ao_cruzar_fronteira_antes_do_ponto_de_conquista() {
    let mut s = GameState::demo();
    s.config.road_territories = std::sync::Arc::new(BTreeMap::from([(
        (2, 1),
        vec![(0, 500_000, 2), (500_000, 1_000_000, 1)],
    )]));
    let enemy = s.spawn_army_for_unit(Unit {
        id: 21,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });
    let mut path = VecDeque::new();
    path.push_back(1);
    let before_border = Movement::new(path, 10, false);
    s.armies.get_mut(&enemy).unwrap().movement = Some(before_border.clone());
    s.units.get_mut(&21).unwrap().movement = Some(before_border);

    assert!(!s.visible_for(1).armies.contains_key(&enemy));

    s.armies
        .get_mut(&enemy)
        .unwrap()
        .movement
        .as_mut()
        .unwrap()
        .ticks_left = 5;
    s.units
        .get_mut(&21)
        .unwrap()
        .movement
        .as_mut()
        .unwrap()
        .ticks_left = 5;

    let after_crossing = s.visible_for(1);
    assert!(after_crossing.armies.contains_key(&enemy));
    assert!(after_crossing.units.contains_key(&21));
    assert_eq!(after_crossing.armies[&enemy].location, 2);
}

#[test]
fn inimigo_em_combate_aparece_mesmo_fora_do_territorio_amigo() {
    let mut s = GameState::demo();
    let friendly = s.spawn_army_for_unit(Unit {
        id: 31,
        owner: 1,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });
    let enemy = s.spawn_army_for_unit(Unit {
        id: 32,
        owner: 2,
        kind: UnitKind::Infantry,
        hp: 100,
        location: 2,
        movement: None,
        supplied: true,
    });

    let view = s.visible_for(1);
    assert!(view.armies.contains_key(&friendly));
    assert!(view.armies.contains_key(&enemy));
    assert!(view.units.contains_key(&31));
    assert!(view.units.contains_key(&32));
}

#[test]
fn aliancas_compartilham_visao_impedem_combate_e_podem_ser_rompidas() {
    let mut s = GameState::demo();
    s.units.insert(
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

    apply(&mut s, 1, Command::ProposeAlliance { target: 2 }).unwrap();
    apply(&mut s, 2, Command::AcceptAlliance { from: 1 }).unwrap();
    assert!(s.are_allied(1, 2));

    assert!(s.visible_for(1).provinces[&4].visible);

    tick(&mut s);
    assert_eq!(s.units[&1].hp, 100);
    assert_eq!(s.units[&2].hp, 100);

    apply(&mut s, 1, Command::BreakAlliance { target: 2 }).unwrap();
    assert!(!s.are_allied(1, 2));
    tick(&mut s);
    assert!(s.units[&1].hp < 100);
    assert!(s.units[&2].hp < 100);
}

#[test]
fn delta_reconstroi_visao_identica_ao_snapshot() {
    let mut s = GameState::demo();
    let mut reconstructed = s.visible_for(1);

    apply(
        &mut s,
        1,
        Command::Produce {
            province: 1,
            kind: UnitKind::Tank,
        },
    )
    .unwrap();
    for _ in 0..12 {
        tick(&mut s);
        let actual = s.visible_for(1);
        let delta = StateDelta::diff(&reconstructed, &actual);
        reconstructed.apply_delta(&delta);
        assert_eq!(reconstructed, actual);
    }
}

#[test]
fn unidade_furtiva_oculta_no_radar_e_visao_ate_aa_local() {
    let mut s = GameState::demo();
    let mut stealth_stats = s.config.unit(UnitKind::Aircraft).clone();
    stealth_stats.stealth = true;
    s.config.unit_definitions.insert(
        "b2".into(),
        crate::config::UnitDefinition {
            id: "b2".into(),
            name: "B-2 Spirit".into(),
            kind: UnitKind::Aircraft,
            stats: stealth_stats,
        },
    );
    // RadarStation na província 1 do jogador 1.
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::RadarStation,
        BuildingInstance {
            kind: BuildingKind::RadarStation,
            hp: 100,
            max_hp: 100,
        },
    );
    // B-2 do jogador 2 em voo sobre a província 1 do jogador 1.
    let mv = Movement {
        path: VecDeque::from([2]),
        ticks_left: 5,
        ticks_total: 10,
        retreating: false,
        stop: None,
        direct_km: None,
    };
    s.units.insert(
        99,
        Unit {
            id: 99,
            owner: 2,
            kind: UnitKind::Aircraft,
            hp: 180,
            location: 1,
            movement: Some(mv.clone()),
            supplied: true,
        },
    );
    s.unit_definitions.insert(99, "b2".into());
    s.armies.insert(
        99,
        Army {
            id: 99,
            owner: 2,
            location: 1,
            units: vec![99],
            movement: Some(mv),
            paused: false,
            stance: ArmyStance::Normal,
            attack_target: None,
            air_mission: None,
            home_base: Some(4),
            repeat_air_strike_target: None,
            repeat_air_patrol_point: None,
            patrol_waypoints: Default::default(),
            refuel_ticks_left: 0,
            aa_cooldown: 0,
            ranged_cooldown_ticks: 0,
            bombard_target: None,
            previous_location: None,
            supplied: true,
            amphibious: Default::default(),
            embark_canceling: false,
            keep_separate: false,
        },
    );

    // Jogador 1 não vê o B-2 nem no mapa nem em radar_contacts.
    let v1 = s.visible_for(1);
    assert!(!v1.units.contains_key(&99));
    assert!(!v1.armies.contains_key(&99));
    assert!(v1.radar_contacts.is_empty());

    // Jogador 2 (dono) sempre vê seu próprio B-2.
    let v2 = s.visible_for(2);
    assert!(v2.units.contains_key(&99));
    assert!(v2.armies.contains_key(&99));

    // AntiAir do jogador 1 na mesma província 1 detecta a curtíssima distância.
    s.units.insert(
        100,
        Unit {
            id: 100,
            owner: 1,
            kind: UnitKind::AntiAir,
            hp: 110,
            location: 1,
            movement: None,
            supplied: true,
        },
    );
    let v1_aa = s.visible_for(1);
    assert!(v1_aa.units.contains_key(&99));
    assert!(v1_aa.armies.contains_key(&99));
}

#[test]
fn radar_station_detecta_blip_anonimo_sem_revelar_composicao_estilo_con() {
    let mut s = GameState::demo();
    // RadarStation na província 1 do jogador 1 (alcance padrão 450 km).
    s.provinces.get_mut(&1).unwrap().buildings.insert(
        BuildingKind::RadarStation,
        BuildingInstance {
            kind: BuildingKind::RadarStation,
            hp: 100,
            max_hp: 100,
        },
    );
    // Tanque inimigo na província 2 (300 km de distância: dentro do radar 450 km, fora da visão direta).
    let enemy = s.spawn_army_for_unit(Unit {
        id: 77,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });

    let v1 = s.visible_for(1);
    // Estilo Conflict of Nations: NÃO revela composição/HP do exército, apenas blip anônimo Ground!
    assert!(!v1.armies.contains_key(&enemy));
    assert!(!v1.units.contains_key(&77));
    assert!(v1.radar_contacts.contains(&RadarContact {
        province: 2,
        signature: DetectionSignature::GroundRadar,
        air_only: false,
        next_province: None,
        progress_milli: None,
    }));
}

#[test]
fn aeronave_em_voo_mostra_blip_no_radar_e_so_identifica_na_visao_curta() {
    let mut s = GameState::demo();
    // Aeronave do jogador 1 em patrulha na província 1 (visão visual 224 km, radar 900 km).
    let air_id = s.spawn_army_for_unit(Unit {
        id: 88,
        owner: 1,
        kind: UnitKind::Aircraft,
        hp: 120,
        location: 1,
        movement: None,
        supplied: true,
    });
    s.armies.get_mut(&air_id).unwrap().air_mission = Some(AirMission {
        kind: AirMissionKind::Patrol,
        target: 1,
        home_base: 1,
        returning: false,
        point: None,
        sortie: None,
        leg_origin: None,
        patrol_fuel_ticks: 20,
        intercept_cooldown_ticks: 0,
    });
    // Tanque inimigo na província 2 (300 km: fora da visão visual de 224 km, dentro do radar aéreo de 900 km).
    let enemy = s.spawn_army_for_unit(Unit {
        id: 89,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });

    let v1 = s.visible_for(1);
    assert!(!v1.armies.contains_key(&enemy));
    assert!(!v1.units.contains_key(&89));
    assert!(v1.radar_contacts.contains(&RadarContact {
        province: 2,
        signature: DetectionSignature::GroundRadar,
        air_only: false,
        next_province: None,
        progress_milli: None,
    }));

    s.config.air_centers = BTreeMap::from([(1, [0, 0]), (2, [1_000_000, 0])]);
    let view = s.visible_for(1);
    assert!(!view.units.contains_key(&89));
    assert!(!view.armies.contains_key(&enemy));
    assert!(view
        .radar_contacts
        .iter()
        .any(|contact| contact.air_only && contact.province == 2));

    // Uma patrulha que tem a província como localização não está em combate terrestre.
    s.units.get_mut(&88).unwrap().location = 2;
    s.armies.get_mut(&air_id).unwrap().location = 2;
    let view = s.visible_for(1);
    assert!(!view.units.contains_key(&89));
    assert!(!view.armies.contains_key(&enemy));
    assert!(view.radar_contacts.iter().any(|contact| contact.air_only));

    s.config.air_centers.insert(2, [20_000_000, 0]);
    let view = s.visible_for(1);
    assert!(!view.units.contains_key(&89));
    assert!(view.radar_contacts.is_empty());

    s.config.air_centers.insert(2, [1_000_000, 0]);
    s.config
        .units
        .get_mut(&UnitKind::Aircraft)
        .unwrap()
        .low_flight = true;
    let view = s.visible_for(1);
    assert!(view.units.contains_key(&89));
    assert!(view.armies.contains_key(&enemy));
}

#[test]
fn invasor_revelado_apenas_quando_cruza_fronteira_marcada_na_rota() {
    let mut state = GameState::demo();
    state.provinces.get_mut(&1).unwrap().owner = Some(1);
    state.provinces.get_mut(&2).unwrap().owner = Some(2);
    state.config.road_territories = std::sync::Arc::new(BTreeMap::from([(
        (2, 1),
        vec![(0, 750_000, 2), (750_000, 1_000_000, 1)],
    )]));
    let army = state.spawn_army_for_unit(Unit {
        id: 995,
        owner: 2,
        kind: UnitKind::Tank,
        hp: 200,
        location: 2,
        movement: None,
        supplied: true,
    });
    for (ticks_left, visible) in [(40, false), (26, false), (25, true), (20, true)] {
        let mut movement = Movement::new(VecDeque::from([1]), 100, false);
        movement.ticks_left = ticks_left;
        crate::commands::set_army_movement(&mut state, army, Some(movement));
        let view = state.visible_for(1);
        assert_eq!(view.units.contains_key(&995), visible);
        assert_eq!(view.armies.contains_key(&army), visible);
    }
}
