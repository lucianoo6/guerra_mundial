//! Utilitário de linha de comando para reproduzir uma partida gravada (`MatchReplay`)
//! e verificar o hash canônico do estado final (A2).
//!
//! Uso:
//!   cargo run -p server --bin replay -- --replay caminho/replay.json \
//!     [--world data/world.json] [--scenario data/scenario.json] [--config data/config.json]

use game_core::{replay, GameConfig, GameState, MatchReplay, Scenario, TechTreeFile, World};
use std::env;
use std::process::ExitCode;

fn read_json<T: serde::de::DeserializeOwned>(path: &str) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("erro lendo {path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("JSON inválido em {path}: {e}"))
}

fn main() -> ExitCode {
    let mut world_path = "data/world.json".to_string();
    let mut scenario_path = "data/scenario.json".to_string();
    let mut config_path = "data/config.json".to_string();
    let mut techs_path = "data/techs.json".to_string();
    let mut replay_path: Option<String> = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--world" => world_path = args.next().unwrap_or(world_path),
            "--scenario" => scenario_path = args.next().unwrap_or(scenario_path),
            "--config" => config_path = args.next().unwrap_or(config_path),
            "--techs" => techs_path = args.next().unwrap_or(techs_path),
            "--replay" => replay_path = args.next(),
            _ => {
                eprintln!("Argumento desconhecido: {arg}");
                return ExitCode::FAILURE;
            }
        }
    }

    let Some(replay_path) = replay_path else {
        eprintln!(
            "Uso: replay --replay <arquivo.json> [--world data/world.json] [--scenario data/scenario.json] [--config data/config.json]"
        );
        return ExitCode::FAILURE;
    };

    let world: World = match read_json(&world_path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let scenario: Scenario = match read_json(&scenario_path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let mut config: GameConfig = read_json(&config_path).unwrap_or_default();
    if let Ok(tree) = read_json::<TechTreeFile>(&techs_path) {
        config = config.with_tech_tree(tree);
    }
    let log: MatchReplay = match read_json(&replay_path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };

    let initial = match GameState::from_data_with_config(&world, &scenario, config) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Erro inicializando cenário: {e}");
            return ExitCode::FAILURE;
        }
    };

    match replay(&initial, &log) {
        Ok(out) => {
            println!("tick_final: {}", out.final_state.tick);
            println!("comandos_aplicados: {}", out.commands_applied);
            println!("hash_final: {}", out.final_hash);
            if let Some(matched) = out.matches_expected {
                if matched {
                    println!("verificacao_hash: OK");
                    ExitCode::SUCCESS
                } else {
                    eprintln!(
                        "verificacao_hash: DIVERGENTE (esperado {:?})",
                        log.expected_hash
                    );
                    ExitCode::FAILURE
                }
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            eprintln!("Falha no replay: {e}");
            ExitCode::FAILURE
        }
    }
}
