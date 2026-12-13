use super::Resources;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildingStats {
    pub cost: Resources,
    pub build_ticks: u32,
    pub max_hp: i32,
    #[serde(default)]
    pub defense_bonus: i32,
    #[serde(default)]
    pub income_bonus: Resources,
    #[serde(default)]
    pub vision_bonus: u8,
    #[serde(default)]
    pub is_supply_hub: bool,
    #[serde(default)]
    pub required_tech: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrdnanceConfig {
    pub cycle_ticks: u64,
    pub bombs_per_cycle: u32,
    #[serde(default = "default_bomb_building_damage")]
    pub bomb_building_damage: i32,
    pub missiles_per_cycle: u32,
    pub stockpile_limit: u32,
    pub bomb_research: String,
    pub missile_research: String,
}

fn default_bomb_building_damage() -> i32 {
    60
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrdnanceStock {
    pub bombs: u32,
    pub missiles: u32,
}

impl OrdnanceStock {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
