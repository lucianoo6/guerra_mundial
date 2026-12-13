use super::*;
use game_core::{Neighbor, Resources, Terrain, UnitKind, WorldProvince};

#[test]
fn painel_atualiza_tropas_iniciais_nos_dois_cenarios() {
    let (world, mut scenario) = test_world();
    scenario.players[0].id = 9;
    scenario.players[0].starting_units = vec![UnitKind::Tank];
    let source = serde_json::json!({
        "players": [
            {"id":1,"name":"Brasil","provinces":["BRA"],"resource_multipliers":{"money_pct":119}},
            {"id":2,"name":"Argentina","provinces":["ARG"],"starting_units":["Tank"]}
        ]
    });
    let path = std::env::temp_dir().join(format!("starting-units-{}.json", random_token()));
    std::fs::write(&path, serde_json::to_vec(&source).unwrap()).unwrap();
    let mut config = GameConfig::default();
    config.unit_definitions.insert(
        "archer".into(),
        UnitDefinition {
            id: "archer".into(),
            name: "Archer".into(),
            kind: UnitKind::Artillery,
            stats: config.unit(UnitKind::Artillery).clone(),
        },
    );
    let manager = MatchManager::new(world, scenario, config, Duration::from_secs(1), None, None)
        .with_scenario("world_50", serde_json::from_value(source.clone()).unwrap());
    let update = StartingUnitsUpdate {
        starting_unit_models: vec!["archer".into(); 5],
    };
    manager
        .update_world_starting_units(1, update, &path)
        .unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        saved["players"][0]["resource_multipliers"],
        source["players"][0]["resource_multipliers"]
    );
    assert_eq!(saved["players"][1], source["players"][1]);
    let room = manager
        .create_match_full(None, None, None, Some("world_50"), false, false)
        .unwrap();
    let state = room.state.lock().unwrap();
    assert_eq!(
        state.units.values().filter(|unit| unit.owner == 1).count(),
        5
    );
    assert_eq!(
        state
            .unit_definitions
            .values()
            .filter(|id| *id == "archer")
            .count(),
        5
    );
    let regional = manager
        .create_match_full(None, None, None, Some("south_america"), false, false)
        .unwrap();
    {
        let state = regional.state.lock().unwrap();
        let units: Vec<_> = state
            .units
            .values()
            .filter(|unit| unit.owner == 9)
            .collect();
        assert_eq!(units.len(), 5);
        assert!(units
            .iter()
            .all(|unit| state.unit_definition_id(unit.id) == Some("archer")));
    }

    manager
        .update_world_starting_units(
            1,
            StartingUnitsUpdate {
                starting_unit_models: vec![],
            },
            &path,
        )
        .unwrap();
    let _ = std::fs::remove_file(path);
    let regional_new = manager
        .create_match_full(None, None, None, Some("south_america"), false, false)
        .unwrap();
    assert!(!regional_new
        .state
        .lock()
        .unwrap()
        .units
        .values()
        .any(|unit| unit.owner == 9));
    assert_eq!(
        regional
            .state
            .lock()
            .unwrap()
            .units
            .values()
            .filter(|unit| unit.owner == 9)
            .count(),
        5
    );
}

fn test_world() -> (World, Scenario) {
    let inc = Resources {
        money: 50,
        metal: 5,
        oil: 2,
    };
    let world = World {
        provinces: vec![
            WorldProvince {
                id: 1,
                name: "Brasil".into(),
                iso: "BRA".into(),
                country: "BRA".into(),
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors: vec![Neighbor {
                    id: 2,
                    km: 300,
                    sea: false,
                }],
                income: inc,
            },
            WorldProvince {
                id: 2,
                name: "Argentina".into(),
                iso: "ARG".into(),
                country: "ARG".into(),
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors: vec![Neighbor {
                    id: 1,
                    km: 300,
                    sea: false,
                }],
                income: inc,
            },
        ],
    };
    let scenario = Scenario {
        victory_points_target: None,
        key_provinces: vec![],
        players: vec![
            game_core::ScenarioPlayer {
                id: 1,
                name: "Jogador 1".into(),
                provinces: vec!["BRA".into()],
                capital: None,
                starting_units: vec![],
                starting_unit_models: Vec::new(),
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            },
            game_core::ScenarioPlayer {
                id: 2,
                name: "Jogador 2".into(),
                provinces: vec!["ARG".into()],
                capital: None,
                starting_units: vec![],
                starting_unit_models: Vec::new(),
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            },
        ],
    };
    (world, scenario)
}

#[test]
fn cliente_nao_consegue_dar_ordem_por_outro_jogador() {
    let (w, sc) = test_world();
    let mgr = MatchManager::new(
        w,
        sc,
        GameConfig::default(),
        Duration::from_secs(1),
        None,
        None,
    );
    let room = mgr
        .create_match(Some("sala-1".into()), Some("Teste".into()), false)
        .unwrap();

    let j1 = room.join(Some(1), None, None).unwrap();
    let j2 = room.join(Some(2), None, None).unwrap();
    assert_ne!(j1.token, j2.token);

    let malicious_json = r#"{"type":"Produce","player":2,"province":2,"kind":"Infantry"}"#;
    let cmd: Command = serde_json::from_str(malicious_json).unwrap();
    let res = room.apply_authenticated(&j1.token, cmd);
    assert_eq!(res, Err(Ok(CommandError::NotYourProvince)));

    let valid_cmd = Command::Produce {
        province: 1,
        kind: UnitKind::Infantry,
    };
    assert!(room.apply_authenticated(&j1.token, valid_cmd).is_ok());

    let bad = room.apply_authenticated(
        "token-falso",
        Command::Produce {
            province: 1,
            kind: UnitKind::Infantry,
        },
    );
    assert_eq!(bad, Err(Err("Unauthorized")));
}

#[test]
fn partidas_multiplas_tem_estados_isolados() {
    let (w, sc) = test_world();
    let mgr = MatchManager::new(
        w,
        sc,
        GameConfig::default(),
        Duration::from_secs(1),
        None,
        None,
    );
    let r1 = mgr.create_match(Some("a".into()), None, false).unwrap();
    let r2 = mgr.create_match(Some("b".into()), None, false).unwrap();

    let j1 = r1.join(Some(1), None, None).unwrap();
    r1.apply_authenticated(
        &j1.token,
        Command::Produce {
            province: 1,
            kind: UnitKind::Infantry,
        },
    )
    .unwrap();

    assert_eq!(r1.state.lock().unwrap().production.len(), 1);
    assert_eq!(r2.state.lock().unwrap().production.len(), 0);
    // Replay registra o comando aceito.
    let rep = r1.export_replay();
    assert_eq!(rep.commands.len(), 1);
    assert!(rep.expected_hash.is_some());
}

#[test]
fn presets_de_velocidade_validos_e_invalidos() {
    assert_eq!(tick_ms_for_speed(1), Ok(1000));
    assert_eq!(tick_ms_for_speed(2), Ok(500));
    assert_eq!(tick_ms_for_speed(5), Ok(200));
    assert_eq!(tick_ms_for_speed(10), Ok(100));
    assert_eq!(tick_ms_for_speed(100), Ok(10));
    assert_eq!(tick_ms_for_speed(1000), Ok(1));
    assert!(tick_ms_for_speed(3).is_err());
    assert_eq!(speed_for_tick_ms(1000), 1);
    assert_eq!(speed_for_tick_ms(200), 5);
    assert_eq!(speed_for_tick_ms(100), 10);
    assert_eq!(speed_for_tick_ms(10), 100);
    assert_eq!(speed_for_tick_ms(1), 1000);
}

fn speed_test_room(id: &str, tick_ms: u64) -> Arc<MatchRoom> {
    let (w, sc) = test_world();
    let state = GameState::from_data_with_config(&w, &sc, GameConfig::default()).unwrap();
    MatchRoom::from_record(MatchRecord {
        schema_version: CURRENT_SCHEMA_VERSION,
        id: id.into(),
        name: id.into(),
        tick_ms,
        elapsed_real_ms: 0,
        scenario: "south_america".into(),
        bot_players: BTreeSet::new(),
        state,
        tokens: BTreeMap::new(),
        replay_commands: Vec::new(),
        vp_history: VpHistory::default(),
    })
}

#[test]
fn historico_de_vp_amostra_por_intervalo_e_sobrevive_ao_registro() {
    let room = speed_test_room("vp", 1000);
    for _ in 0..25 {
        room.step_tick();
    }
    let resp = room.vp_history_response();
    let ticks: Vec<u64> = resp.samples.iter().map(|s| s.tick).collect();
    assert_eq!(ticks, vec![0, 10, 20]);
    assert_eq!(resp.tick, 25);
    assert!(!resp.players.is_empty());
    let total_now: u32 = resp
        .players
        .iter()
        .map(|p| room.state.lock().unwrap().player_victory_points(p.id))
        .sum();
    let total_last: u32 = resp.samples.last().unwrap().vp.values().sum();
    assert_eq!(
        total_last, total_now,
        "VP só muda com conquista; sem combate a soma se mantém"
    );
    for p in &resp.players {
        assert!(resp.samples[0].vp.contains_key(&p.id));
    }

    let restored = MatchRoom::from_record(room.to_record());
    assert_eq!(restored.vp_history_response().samples, resp.samples);
}

#[test]
fn comandante_solo_altera_velocidade_e_pausa() {
    let room = speed_test_room("solo", 1000);
    let j1 = room.join(Some(1), None, None).unwrap();
    let mut rx = room.tx.subscribe();

    let ev = room.set_speed(&j1.token, 5, false).unwrap();
    assert_eq!(ev.tick_ms, 200);
    assert_eq!(room.tick_ms(), 200);
    assert!(!room.is_paused());
    assert!(matches!(rx.try_recv(), Ok(MatchEvent::Speed(sp)) if sp.speed == 5 && !sp.paused));

    room.set_speed(&j1.token, 5, true).unwrap();
    let summary = room.summary();
    assert_eq!(summary.speed, 5);
    assert!(summary.paused);
    // A velocidade alterada é persistida no registro da partida.
    assert_eq!(room.to_record().tick_ms, 200);
}

#[test]
fn velocidade_rejeita_token_invalido_valor_invalido_e_partida_com_dois_humanos() {
    let room = speed_test_room("multi", 1000);
    let j1 = room.join(Some(1), None, None).unwrap();
    assert!(room.set_speed("token-falso", 2, false).is_err());
    assert!(room.set_speed(&j1.token, 3, false).is_err());

    room.join(Some(2), None, None).unwrap();
    let err = room.set_speed(&j1.token, 2, false).unwrap_err();
    assert!(err.contains("único comandante"), "{err}");
    assert_eq!(room.tick_ms(), 1000);
    assert!(!room.is_paused());
}

#[tokio::test]
async fn pausa_congela_ticks_e_retomar_volta_a_avancar() {
    let room = speed_test_room("pausa", 1000);
    let j1 = room.join(Some(1), None, None).unwrap();
    room.start_loop(None, None);
    // Troca para 10x (100 ms) já pausado: o loop deve acordar e não avançar.
    room.set_speed(&j1.token, 10, true).unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let frozen = room.state.lock().unwrap().tick;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(room.state.lock().unwrap().tick, frozen);

    room.set_speed(&j1.token, 10, false).unwrap();
    tokio::time::sleep(Duration::from_millis(450)).await;
    let resumed = room.state.lock().unwrap().tick;
    room.stop_loop();
    assert!(
        resumed >= frozen + 2,
        "esperava ticks após retomar: {frozen} -> {resumed}"
    );
}

#[tokio::test]
async fn mesma_partida_em_velocidades_diferentes_gera_mesmo_hash() {
    let (w, sc) = test_world();
    let seed = 0x5EED_CAFE_1234_5678;

    let make_room = |id: &str, tick_ms: u64| {
        let state = GameState::from_data_with_config(&w, &sc, GameConfig::default())
            .unwrap()
            .with_seed(seed);
        MatchRoom::from_record(MatchRecord {
            schema_version: CURRENT_SCHEMA_VERSION,
            id: id.into(),
            name: id.into(),
            tick_ms,
            elapsed_real_ms: 0,
            scenario: "south_america".into(),
            bot_players: BTreeSet::new(),
            state,
            tokens: BTreeMap::new(),
            replay_commands: Vec::new(),
            vp_history: VpHistory::default(),
        })
    };

    let slow = make_room("lenta", 40);
    let fast = make_room("rapida", 12);

    let j1_slow = slow.join(Some(1), None, None).unwrap();
    let j1_fast = fast.join(Some(1), None, None).unwrap();
    let j2_slow = slow.join(Some(2), None, None).unwrap();
    let j2_fast = fast.join(Some(2), None, None).unwrap();

    // Aplica exatamente a mesma sequência inicial de ordens antes de rodar os loops.
    for (room, t1, t2) in [(&slow, &j1_slow, &j2_slow), (&fast, &j1_fast, &j2_fast)] {
        room.apply_authenticated(
            &t1.token,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        )
        .unwrap();
        room.apply_authenticated(
            &t2.token,
            Command::Produce {
                province: 2,
                kind: UnitKind::Tank,
            },
        )
        .unwrap();
    }

    async fn run_to_tick(room: Arc<MatchRoom>, target: u64) -> (String, Duration) {
        let mut rx = room.tx.subscribe();
        let started = Instant::now();
        room.start_loop(None, None);
        let mut hash_at_target: Option<String> = None;
        loop {
            match rx.recv().await {
                Ok(MatchEvent::Tick) => {
                    let g = room.state.lock().unwrap();
                    if g.tick == target {
                        hash_at_target = Some(state_hash(&g));
                        break;
                    }
                    if g.tick > target {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let g = room.state.lock().unwrap();
                    if g.tick >= target {
                        break;
                    }
                }
                _ => break,
            }
        }
        let elapsed = started.elapsed();
        room.stop_loop();
        // Caso o scheduler tenha avançado além de `target`, valida também via replay exato no tick `target`.
        let hash = hash_at_target.unwrap_or_else(|| {
            let mut rep = room.export_replay();
            rep.final_tick = target;
            rep.expected_hash = None;
            let (w, sc) = test_world();
            let initial = GameState::from_data_with_config(&w, &sc, GameConfig::default()).unwrap();
            game_core::replay(&initial, &rep).unwrap().final_hash
        });
        (hash, elapsed)
    }

    let (h_fast, t_fast) = run_to_tick(Arc::clone(&fast), 15).await;
    let (h_slow, t_slow) = run_to_tick(Arc::clone(&slow), 15).await;

    assert_eq!(
        h_fast, h_slow,
        "o estado no tick 15 deve ser idêntico independente da velocidade de tick"
    );
    assert!(
        t_fast < t_slow,
        "partida rápida ({t_fast:?}) deve avançar mais rápido que a lenta ({t_slow:?})"
    );
}

#[test]
fn e2_jogador_assume_vaga_de_bot_e_ausencia_ativa_bot_temporario() {
    let (mut w, mut sc) = test_world();
    // Mantém as duas províncias distantes o suficiente para a partida de 2 províncias
    // não terminar por conquista antes de completar a janela de ausência (37 ticks).
    for p in &mut w.provinces {
        for n in &mut p.neighbors {
            n.km = 6_000;
        }
    }
    sc.players[0].starting_units = vec![UnitKind::Infantry];
    sc.players[1].starting_units = vec![UnitKind::Infantry];
    let mgr = MatchManager::new(
        w,
        sc,
        GameConfig::default(),
        Duration::from_secs(1),
        None,
        None,
    );
    // Cria sala 100% preenchida por bots.
    let room = mgr
        .create_match_full(Some("bots-1".into()), None, Some(1), None, true, false)
        .unwrap();
    room.set_bot_takeover_idle_ticks(10);
    assert!(room.bot_players.lock().unwrap().contains(&1));
    assert!(room.bot_players.lock().unwrap().contains(&2));

    // Roda alguns ticks para os bots já atuarem no início da partida.
    for _ in 0..10 {
        room.step_tick();
    }
    assert!(
        !room.replay_commands.lock().unwrap().is_empty(),
        "bots devem ter emitido ordens válidas registradas no replay"
    );

    // Humano entra no meio da partida e assume o slot do Bot 1!
    let joined = room.join(Some(1), Some("humano1".into()), None).unwrap();
    assert!(
        !room.bot_players.lock().unwrap().contains(&1),
        "slot 1 deve deixar de ser bot permanente ao ser assumido"
    );
    assert!(room.bot_players.lock().unwrap().contains(&2));

    // Conecta via WS -> permanece humano; desconecta e fica ausente 12 ticks -> auto-bot assume!
    room.on_ws_connect(1);
    for _ in 0..15 {
        room.step_tick();
    }
    assert!(!room.auto_bot_players.lock().unwrap().contains(&1));

    room.on_ws_disconnect(1);
    for _ in 0..12 {
        room.step_tick();
    }
    assert!(
        room.auto_bot_players.lock().unwrap().contains(&1),
        "após ausência, bot temporário deve assumir automaticamente o jogador 1"
    );

    // Humano reconecta -> controle volta instantaneamente para o humano!
    room.on_ws_connect(1);
    assert!(
        !room.auto_bot_players.lock().unwrap().contains(&1),
        "ao reconectar, auto-bot deve devolver controle imediatamente"
    );
    assert!(room.authenticate(&joined.token).is_some());
}

#[test]
fn ausencia_curta_e_partida_solo_nao_ativam_auto_bot() {
    let (w, sc) = test_world();
    let mgr = MatchManager::new(
        w,
        sc,
        GameConfig::default(),
        Duration::from_secs(1),
        None,
        None,
    );
    let room = mgr
        .create_match_full(Some("solo-away".into()), None, Some(1), None, true, false)
        .unwrap();
    let _p1 = room.join(Some(1), Some("solo".into()), None).unwrap();
    room.on_ws_connect(1);
    room.on_ws_disconnect(1);
    for _ in 0..200 {
        room.step_tick();
    }
    assert!(
        !room.auto_bot_players.lock().unwrap().contains(&1),
        "em partida solo, fechar o navegador não deve ativar auto-bot"
    );
}

#[test]
fn e1_teste_de_carga_50_nacoes_com_bots_dentro_do_orcamento() {
    let world: World =
        serde_json::from_str(include_str!("../../../data/world.json")).expect("world.json");
    let sc50: Scenario = serde_json::from_str(include_str!("../../../data/scenario_world.json"))
        .expect("scenario_world.json");
    let cfg: GameConfig =
        serde_json::from_str(include_str!("../../../data/config.json")).expect("config.json");
    let tree: game_core::TechTreeFile =
        serde_json::from_str(include_str!("../../../data/techs.json")).expect("techs.json");

    let mgr = MatchManager::new(
        world,
        sc50.clone(),
        crate::troops::with_troop_catalog(
            cfg.with_tech_tree(tree),
            concat!(env!("CARGO_MANIFEST_DIR"), "/../troops"),
        )
        .unwrap(),
        Duration::from_secs(1),
        None,
        None,
    )
    .with_scenario("world_50", sc50);

    let room = mgr
        .create_match_full(
            Some("load-50".into()),
            Some("Carga Mundial 50".into()),
            Some(1),
            Some("world_50"),
            true,
            false,
        )
        .unwrap();

    assert_eq!(room.state.lock().unwrap().players.len(), 50);
    assert_eq!(room.bot_players.lock().unwrap().len(), 50);

    const SAMPLE_TICKS: usize = 300;
    let mut tick_us: Vec<u128> = Vec::with_capacity(SAMPLE_TICKS);
    let mut delta_bytes: Vec<usize> = Vec::new();

    // Acompanha deltas reais para 5 jogadores distribuídos pelos continentes (1, 10, 20, 30, 45).
    let watched: [PlayerId; 5] = [1, 10, 20, 30, 45];
    let mut last_views: BTreeMap<PlayerId, game_core::PlayerView> = {
        let g = room.state.lock().unwrap();
        watched.iter().map(|&p| (p, g.visible_for(p))).collect()
    };
    let snapshot_bytes = serde_json::to_vec(&last_views[&1]).unwrap().len();

    for i in 0..SAMPLE_TICKS {
        let t0 = Instant::now();
        room.step_tick();
        tick_us.push(t0.elapsed().as_micros());

        if i % 10 == 0 {
            let g = room.state.lock().unwrap();
            for &p in &watched {
                let next = g.visible_for(p);
                let delta = game_core::StateDelta::diff(&last_views[&p], &next);
                delta_bytes.push(serde_json::to_vec(&delta).unwrap().len());
                last_views.insert(p, next);
            }
        }
    }

    let mut sorted = tick_us.clone();
    sorted.sort_unstable();
    let avg_ms = (tick_us.iter().sum::<u128>() as f64 / tick_us.len() as f64) / 1000.0;
    let p95_ms = sorted[(sorted.len() * 95) / 100] as f64 / 1000.0;
    let max_ms = *sorted.last().unwrap() as f64 / 1000.0;
    let avg_delta = delta_bytes.iter().sum::<usize>() / delta_bytes.len().max(1);
    let max_delta = delta_bytes.iter().copied().max().unwrap_or(0);
    let record_bytes = serde_json::to_vec(&room.to_record()).unwrap().len();
    let total_cmds = room.replay_commands.lock().unwrap().len();

    println!(
        "[E1 LOAD 50 NATIONS] ticks={SAMPLE_TICKS} bot_cmds={total_cmds} tick_ms(avg={avg_ms:.2}, p95={p95_ms:.2}, max={max_ms:.2}) snapshot_B={snapshot_bytes} delta_B(avg={avg_delta}, max={max_delta}) save_B={record_bytes}"
    );

    assert!(
        total_cmds >= 100,
        "50 bots devem gerar atividade significativa (obtido {total_cmds})"
    );
    // Mesmo em modo debug sem otimizações, a média deve ficar confortavelmente abaixo do orçamento de 1 tick (1000 ms) e abaixo de 150 ms.
    assert!(
        avg_ms < 150.0,
        "tick médio com 50 nações + bots excedeu orçamento: {avg_ms:.2} ms"
    );
}

#[test]
fn audit_double_option_json_roundtrip() {
    let mut s = GameState::demo();
    let v1 = s.visible_for(1);
    game_core::apply(
        &mut s,
        1,
        Command::StartResearch {
            tech_id: "field_logistics".into(),
        },
    )
    .unwrap();
    let v2 = s.visible_for(1);
    // Simula conclusão da pesquisa -> active_research muda de Some(...) para None.
    let rticks = s.config.tech("field_logistics").unwrap().research_ticks;
    for _ in 0..rticks {
        game_core::tick(&mut s);
    }
    let v3 = s.visible_for(1);

    let delta = game_core::StateDelta::diff(&v2, &v3);
    assert_eq!(delta.my_active_research, Some(None));
    let json = serde_json::to_string(&delta).unwrap();
    let decoded: game_core::StateDelta = serde_json::from_str(&json).unwrap();
    assert_eq!(
        decoded.my_active_research,
        Some(None),
        "Option<Option<T>> deve preservar Some(None) no round-trip JSON"
    );
    // Delta sem mudança deve omitir o campo -> None após desserialização.
    let delta_same = game_core::StateDelta::diff(&v1, &v1);
    let json_same = serde_json::to_string(&delta_same).unwrap();
    let decoded_same: game_core::StateDelta = serde_json::from_str(&json_same).unwrap();
    assert_eq!(decoded_same.my_active_research, None);
}

#[test]
fn audit_world_50_real_capitals() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let world: World =
        serde_json::from_str(&std::fs::read_to_string(root.join("data/world.json")).unwrap())
            .unwrap();
    let scenario: Scenario = serde_json::from_str(
        &std::fs::read_to_string(root.join("data/scenario_world.json")).unwrap(),
    )
    .unwrap();
    let config = crate::troops::with_troop_catalog(
        GameConfig::default(),
        concat!(env!("CARGO_MANIFEST_DIR"), "/../troops"),
    )
    .unwrap();
    let state = GameState::from_data_with_config(&world, &scenario, config).unwrap();
    let by_iso: std::collections::HashMap<&str, u32> = world
        .provinces
        .iter()
        .map(|p| (p.iso.as_str(), p.id))
        .collect();
    // Verifica capitais reais: Brasília (BR-DF), Washington (US-DC), Moscou (RU-MOS), Pequim (CN-BJ)
    for iso in ["BR-DF", "US-DC", "RU-MOS", "CN-BJ", "IN-DL", "AR-C"] {
        let pid = by_iso[iso];
        let p = &state.provinces[&pid];
        assert!(
            p.is_key_province && p.victory_points >= 5,
            "capital {iso} ({}) deve ser província-chave de 5 VP",
            p.name
        );
    }
}
