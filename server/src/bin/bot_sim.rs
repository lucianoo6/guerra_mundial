//! Simulação offline de dois bots no Teatro Sul-Americano.
#[path = "../map_geometry.rs"]
mod map_geometry;
#[path = "../scenario_lineups.rs"]
mod scenario_lineups;
#[path = "bot_sim/strategy.rs"]
mod strategy;
use server::troops;
use strategy::Strategy;

use game_core::{
    apply,
    bot::{active_bot, BotPolicy},
    decide_bot_commands, tick, GameConfig, GameState, Scenario, TechTreeFile, World,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read},
    process::ExitCode,
    time::Instant,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    weights: BotPolicy,
    #[serde(default)]
    opponent_weights: Option<BotPolicy>,
    side: u8,
    seed: u64,
    max_ticks: u64,
}

#[derive(Serialize)]
struct ResultMetrics {
    ticks: u64,
    elapsed_real_ms: u64,
    outcome: i8,
    vp_margin: i64,
    hp_margin: i64,
    victory_points: u32,
    opponent_victory_points: u32,
    accepted: u64,
    rejected: u64,
    units_left: usize,
    opponent_units_left: usize,
    side: u8,
    finished: bool,
    strategy: Strategy,
}

fn read<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    serde_json::from_slice(&fs::read(path).map_err(|err| format!("{path}: {err}"))?)
        .map_err(|err| format!("{path}: {err}"))
}

fn state() -> Result<GameState, String> {
    let world: World = read("data/world.json")?;
    let regional: Scenario = read("data/scenario.json")?;
    let global: Scenario = read("data/scenario_world.json")?;
    let mut config = read::<GameConfig>("data/config.json")?
        .with_tech_tree(read::<TechTreeFile>("data/techs.json")?);
    config = troops::with_troop_catalog(config, "troops")?;
    let geo = read("data/world.geojson")?;
    config.air_centers = map_geometry::air_centers(&geo);
    config.road_territories = map_geometry::road_territories(&world, &geo).into();
    let scenario = scenario_lineups::apply_lineups(&world, &regional, &global);
    GameState::from_data_with_config(&world, &scenario, config)
}

fn play(initial: &GameState, run: Run) -> Result<ResultMetrics, String> {
    let players: Vec<_> = initial.players.keys().copied().collect();
    let [first, second] = players.as_slice() else {
        return Err("O treino exige um cenário com dois países.".into());
    };
    if !run.weights.is_valid()
        || run
            .opponent_weights
            .is_some_and(|weights| !weights.is_valid())
        || run.side > 1
        || run.max_ticks == 0
    {
        return Err("Ensaio inválido.".into());
    }
    let (boss, other) = if run.side == 0 {
        (*first, *second)
    } else {
        (*second, *first)
    };
    let start = Instant::now();
    let mut game = initial.clone().with_seed(run.seed);
    game.config.boss_policies.insert(boss, run.weights);
    if let Some(weights) = run.opponent_weights {
        game.config.boss_policies.insert(other, weights);
    }
    let (mut accepted, mut rejected) = (0, 0);
    let mut strategy = Strategy::default();
    strategy.track_supply(&game, boss);
    while !game.finished && game.tick < run.max_ticks {
        let next_unit = game.next_unit_id;
        tick(&mut game);
        strategy.track_supply(&game, boss);
        strategy.record_births(&game, boss, next_unit);
        let Some(player) = active_bot(game.tick, &players).filter(|_| !game.finished) else {
            continue;
        };
        for order in decide_bot_commands(&game, player) {
            if player != boss {
                let _ = apply(&mut game, player, order);
                continue;
            }
            let label = Strategy::describe(&game, &order);
            match apply(&mut game, player, order) {
                Ok(()) => {
                    accepted += 1;
                    strategy.record_order(&game, label);
                }
                Err(error) => {
                    rejected += 1;
                    strategy.record_rejection(label.0, error);
                }
            }
        }
    }
    let victory_points = game.player_victory_points(boss);
    let opponent_victory_points = game.player_victory_points(other);
    let vp_margin = i64::from(victory_points) - i64::from(opponent_victory_points);
    let outcome = game.winner.map_or(vp_margin.signum() as i8, |winner| {
        if winner == boss {
            1
        } else {
            -1
        }
    });
    let hp_margin = game
        .units
        .values()
        .map(|unit| {
            let hp = i64::from(unit.hp.max(0));
            if unit.owner == boss {
                hp
            } else {
                -hp
            }
        })
        .sum();
    strategy.finish_aviation(&game, boss);
    Ok(ResultMetrics {
        ticks: game.tick,
        elapsed_real_ms: start.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
        outcome,
        vp_margin,
        hp_margin,
        victory_points,
        opponent_victory_points,
        accepted,
        rejected,
        side: run.side,
        finished: game.finished,
        strategy,
        units_left: game
            .units
            .values()
            .filter(|unit| unit.owner == boss)
            .count(),
        opponent_units_left: game
            .units
            .values()
            .filter(|unit| unit.owner == other)
            .count(),
    })
}

fn run() -> Result<(), String> {
    let mut input = String::new();
    io::stdin()
        .read_to_string(&mut input)
        .map_err(|err| err.to_string())?;
    let runs: Vec<Run> = serde_json::from_str(&input).map_err(|err| err.to_string())?;
    let initial = state()?;
    let results = runs
        .into_iter()
        .map(|run| play(&initial, run))
        .collect::<Result<Vec<_>, _>>()?;
    println!(
        "{}",
        serde_json::to_string(&results).map_err(|err| err.to_string())?
    );
    Ok(())
}

fn main() -> ExitCode {
    if let Err(err) = run() {
        eprintln!("{err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
