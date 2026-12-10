use super::*;
use crate::matches::MatchManager;
use game_core::{
    tick, Command, GameConfig, Neighbor, Resources, Scenario, ScenarioPlayer, Terrain, UnitKind,
    World, WorldProvince,
};
use std::time::Duration;

fn sample_world() -> (World, Scenario) {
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
            ScenarioPlayer {
                id: 1,
                name: "J1".into(),
                provinces: vec!["BRA".into()],
                capital: None,
                starting_units: vec![],
                starting_unit_models: Vec::new(),
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            },
            ScenarioPlayer {
                id: 2,
                name: "J2".into(),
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

#[tokio::test]
async fn reiniciar_servidor_retoma_partida_do_mesmo_ponto() {
    let tmp_dir = std::env::temp_dir().join(format!(
        "guerra_mundial_test_{}",
        hex_encode(&random_bytes::<6>())
    ));
    let storage = FileStorage::new(&tmp_dir);
    storage.init().await.unwrap();

    let (w, sc) = sample_world();
    let mgr1 = MatchManager::new(
        w.clone(),
        sc.clone(),
        GameConfig::default(),
        Duration::from_secs(1),
        None,
        None,
    );
    let room = mgr1
        .create_match(Some("persist-1".into()), Some("Campanha".into()), false)
        .unwrap();
    let joined = room.join(Some(1), Some("comandante".into()), None).unwrap();
    room.apply_authenticated(
        &joined.token,
        Command::Produce {
            province: 1,
            kind: UnitKind::Infantry,
        },
    )
    .unwrap();
    {
        let mut g = room.state.lock().unwrap();
        for _ in 0..7 {
            tick(&mut g);
        }
    }
    storage.save_match(&room.to_record()).await.unwrap();
    drop(mgr1);

    // Simula reinício do servidor com um novo MatchManager carregando do Storage.
    let mgr2 = MatchManager::new(
        w,
        sc,
        GameConfig::default(),
        Duration::from_secs(1),
        None,
        None,
    );
    let loaded = storage.load_matches().await.unwrap();
    assert_eq!(loaded.len(), 1);
    for rec in loaded {
        mgr2.load_record(rec, false);
    }

    let resumed = mgr2.get("persist-1").unwrap();
    assert_eq!(resumed.state.lock().unwrap().tick, 7);
    assert_eq!(resumed.state.lock().unwrap().units.len(), 1);
    let sess = resumed.authenticate(&joined.token).unwrap();
    assert_eq!(sess.player_id, 1);
    assert_eq!(sess.account.as_deref(), Some("comandante"));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn parse_database_url_postgres() {
    let cfg = PgConfig::parse_url("postgres://admin:s3nh4@db.local:5433/guerra").unwrap();
    assert_eq!(cfg.user, "admin");
    assert_eq!(cfg.password, "s3nh4");
    assert_eq!(cfg.host, "db.local");
    assert_eq!(cfg.port, 5433);
    assert_eq!(cfg.database, "guerra");
}

#[tokio::test]
async fn protocolo_wire_postgres_handshake_e_select() {
    let (mut client, mut server) = tokio::io::duplex(4096);
    let cfg = PgConfig::parse_url("postgres://u:p@localhost:5432/db").unwrap();

    let server_task = tokio::spawn(async move {
        // Lê StartupMessage
        let mut len_buf = [0u8; 4];
        server.read_exact(&mut len_buf).await.unwrap();
        let len = u32::from_be_bytes(len_buf) as usize;
        let mut rest = vec![0u8; len - 4];
        server.read_exact(&mut rest).await.unwrap();
        // Responde AuthenticationOk + ReadyForQuery
        pg_write_msg(&mut server, b'R', &0u32.to_be_bytes())
            .await
            .unwrap();
        pg_write_msg(&mut server, b'Z', b"I").await.unwrap();

        // Lê SimpleQuery
        let (tag, _q) = pg_read_msg(&mut server).await.unwrap();
        assert_eq!(tag, b'Q');
        // Envia 1 DataRow com 1 coluna "ok_json" + ReadyForQuery
        let mut row = Vec::new();
        row.extend_from_slice(&1u16.to_be_bytes());
        let val = b"{\"tick\":42}";
        row.extend_from_slice(&(val.len() as i32).to_be_bytes());
        row.extend_from_slice(val);
        pg_write_msg(&mut server, b'D', &row).await.unwrap();
        pg_write_msg(&mut server, b'Z', b"I").await.unwrap();
    });

    pg_handshake(&mut client, &cfg).await.unwrap();
    let rows = pg_simple_query(&mut client, "SELECT state::text FROM matches;")
        .await
        .unwrap();
    server_task.await.unwrap();
    assert_eq!(rows, vec![vec![Some("{\"tick\":42}".to_string())]]);
}

#[tokio::test]
async fn e3_campanha_48_horas_sobrevive_a_reinicios_sem_perda() {
    // 48 horas simuladas a 1 tick/s = 172.800 ticks, com 3 reinícios completos do servidor.
    const HOURS_48_TICKS: u64 = 48 * 3600;
    const SEGMENT_TICKS: u64 = HOURS_48_TICKS / 3; // 57.600 ticks (16h) por segmento

    let tmp_dir = std::env::temp_dir().join(format!(
        "guerra_mundial_48h_{}",
        hex_encode(&random_bytes::<6>())
    ));
    let storage = FileStorage::new(&tmp_dir);
    storage.init().await.unwrap();

    let inc = Resources {
        money: 50,
        metal: 5,
        oil: 2,
    };
    // Mundo com 2 continentes (P1<->P2 e P3<->P4) para campanha longa de 48h com atividade real sem eliminação precoce.
    let w = World {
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
                name: "Uruguai".into(),
                iso: "URY".into(),
                country: "URY".into(),
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors: vec![Neighbor {
                    id: 1,
                    km: 300,
                    sea: false,
                }],
                income: inc,
            },
            WorldProvince {
                id: 3,
                name: "Argentina".into(),
                iso: "ARG".into(),
                country: "ARG".into(),
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors: vec![Neighbor {
                    id: 4,
                    km: 300,
                    sea: false,
                }],
                income: inc,
            },
            WorldProvince {
                id: 4,
                name: "Chile".into(),
                iso: "CHL".into(),
                country: "CHL".into(),
                terrain: Terrain::Mountain,
                is_sea: false,
                neighbors: vec![Neighbor {
                    id: 3,
                    km: 300,
                    sea: false,
                }],
                income: inc,
            },
        ],
    };
    let sc = Scenario {
        victory_points_target: Some(999),
        key_provinces: vec!["BRA".into(), "ARG".into()],
        players: vec![
            ScenarioPlayer {
                id: 1,
                name: "J1".into(),
                provinces: vec!["BRA".into()],
                capital: None,
                starting_units: vec![UnitKind::Infantry],
                starting_unit_models: Vec::new(),
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            },
            ScenarioPlayer {
                id: 2,
                name: "J2".into(),
                provinces: vec!["ARG".into()],
                capital: None,
                starting_units: vec![UnitKind::Infantry],
                starting_unit_models: Vec::new(),
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            },
        ],
    };

    let mgr = MatchManager::new(
        w.clone(),
        sc.clone(),
        GameConfig::default(),
        Duration::from_secs(1),
        None,
        None,
    );
    let room = mgr
        .create_match_full(
            Some("campanha-48h".into()),
            Some("Campanha 48 Horas".into()),
            Some(1),
            None,
            true,
            false,
        )
        .unwrap();
    // Jogador 1 humano entra; Jogador 2 permanece como Bot.
    let j1 = room.join(Some(1), Some("marechal".into()), None).unwrap();
    room.apply_authenticated(
        &j1.token,
        Command::Produce {
            province: 1,
            kind: UnitKind::Infantry,
        },
    )
    .unwrap();
    storage.save_match(&room.to_record()).await.unwrap();
    drop(mgr);

    let mut current_tick = 0u64;
    for restart_idx in 0..3 {
        // Reinicia o servidor (novo MatchManager) carregando exclusivamente do disco.
        let mgr_reloaded = MatchManager::new(
            w.clone(),
            sc.clone(),
            GameConfig::default(),
            Duration::from_secs(1),
            None,
            None,
        );
        let loaded = storage.load_matches().await.unwrap();
        assert_eq!(loaded.len(), 1);
        for rec in loaded {
            mgr_reloaded.load_record(rec, false);
        }
        let r = mgr_reloaded.get("campanha-48h").unwrap();
        assert_eq!(r.state.lock().unwrap().tick, current_tick);
        assert!(r.authenticate(&j1.token).is_some());
        assert!(r.bot_players.lock().unwrap().contains(&2));

        // Avança 16 horas simuladas (57.600 ticks), aplicando ordens ocasionais do bot.
        {
            let mut g = r.state.lock().unwrap();
            for step in 0..SEGMENT_TICKS {
                if step % 1800 == 0 {
                    let cmds = game_core::decide_bot_commands(&g, 2);
                    for cmd in cmds {
                        let _ = game_core::apply(&mut g, 2, cmd);
                    }
                }
                tick(&mut g);
            }
        }
        current_tick += SEGMENT_TICKS;
        let hash_before = game_core::state_hash(&r.state.lock().unwrap());
        storage.save_match(&r.to_record()).await.unwrap();
        drop(mgr_reloaded);

        // Recarrega imediatamente e confere integridade bit-a-bit via hash canônico.
        let check_loaded = storage.load_matches().await.unwrap();
        let hash_after = game_core::state_hash(&check_loaded[0].state);
        assert_eq!(
            hash_before,
            hash_after,
            "hash deve ser idêntico após reinício #{}",
            restart_idx + 1
        );
        assert_eq!(check_loaded[0].state.tick, current_tick);
    }

    assert_eq!(current_tick, HOURS_48_TICKS);
    let final_loaded = storage.load_matches().await.unwrap();
    assert_eq!(final_loaded[0].state.tick, 172_800);
    assert!(final_loaded[0].tokens.contains_key(&j1.token));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
