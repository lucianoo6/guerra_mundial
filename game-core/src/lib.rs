//! Motor de simulação do jogo. Sem rede, sem banco: só regras.
//! Usa BTreeMap/BTreeSet (e não HashMap) para a simulação ser determinística.

pub mod bot;
pub mod commands;
pub mod config;
pub mod engine;
pub mod model;
pub mod replay;
pub mod view;

pub use bot::decide_bot_commands;
pub use commands::{apply, Command, CommandError};
pub use config::{
    BuildingStats, GameConfig, TechDef, TechEffect, TechTreeFile, TerrainStats, UnitDefinition,
    UnitStats,
};
pub use engine::tick;
pub use model::*;
pub use replay::{replay, state_hash, MatchReplay, RecordedCommand, ReplayOutcome};
pub use view::{PlayerPublicInfo, PlayerView, ProvinceView, StateDelta};
