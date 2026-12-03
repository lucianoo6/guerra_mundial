use crate::model::{Resources, Terrain, UnitKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Modificadores táticos de um bioma/terreno.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerrainStats {
    /// Custo de movimento terrestre em % (100 = normal, 160 = 60% mais lento). Aviação ignora.
    pub move_cost_percent: u32,
    /// Bônus de defesa somado às unidades em combate na província.
    pub defense_bonus: i32,
}

fn default_terrains() -> BTreeMap<Terrain, TerrainStats> {
    BTreeMap::from([
        (
            Terrain::Plains,
            TerrainStats {
                move_cost_percent: 100,
                defense_bonus: 0,
            },
        ),
        (
            Terrain::Forest,
            TerrainStats {
                move_cost_percent: 125,
                defense_bonus: 2,
            },
        ),
        (
            Terrain::Jungle,
            TerrainStats {
                move_cost_percent: 140,
                defense_bonus: 3,
            },
        ),
        (
            Terrain::Desert,
            TerrainStats {
                move_cost_percent: 120,
                defense_bonus: 0,
            },
        ),
        (
            Terrain::Mountain,
            TerrainStats {
                move_cost_percent: 160,
                defense_bonus: 4,
            },
        ),
        (
            Terrain::Tundra,
            TerrainStats {
                move_cost_percent: 135,
                defense_bonus: 1,
            },
        ),
    ])
}

/// Estatísticas e balanceamento de um tipo de unidade (orientado por dados).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitStats {
    pub cost: Resources,
    pub upkeep: Resources,
    pub max_hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub build_ticks: u32,
    pub speed_km_per_tick: u32,
    /// Multiplicador de velocidade em travessia marítima (em %, ex.: 50 = metade, 150 = 1.5x).
    #[serde(default = "default_100")]
    pub sea_speed_percent: u32,
    /// Alcance de visão em saltos de província (para Fog of War).
    #[serde(default = "default_vision")]
    pub vision_range: u8,
    /// Bônus de ataque contra cada tipo de unidade alvo (em %, padrão 100).
    #[serde(default)]
    pub bonus_vs: BTreeMap<UnitKind, u32>,
}

fn default_100() -> u32 {
    100
}

fn default_vision() -> u8 {
    1
}

impl UnitStats {
    /// Ticks para percorrer `km` quilômetros considerando se a aresta é marítima.
    pub fn travel_ticks(&self, km: u32, sea: bool) -> u32 {
        let base_speed = self.speed_km_per_tick.max(1);
        let eff_speed = if sea {
            (base_speed * self.sea_speed_percent.max(10) / 100).max(1)
        } else {
            base_speed
        };
        km.div_ceil(eff_speed).max(1)
    }

    pub fn bonus_against(&self, target: UnitKind) -> u32 {
        self.bonus_vs.get(&target).copied().unwrap_or(100)
    }
}

/// Configuração global de regras e balanceamento da partida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameConfig {
    pub income_interval: u64,
    /// Porcentagem de províncias do mapa necessária para vitória por dominação.
    pub victory_control_percent: u32,
    /// Ataque efetivo (%) quando a unidade está sem suprimento.
    pub unsupplied_attack_percent: u32,
    /// Dano de atrito por intervalo de renda quando a unidade está sem suprimento.
    pub unsupplied_attrition: i32,
    pub units: BTreeMap<UnitKind, UnitStats>,
    #[serde(default = "default_terrains")]
    pub terrains: BTreeMap<Terrain, TerrainStats>,
}

impl GameConfig {
    pub fn unit(&self, kind: UnitKind) -> &UnitStats {
        self.units
            .get(&kind)
            .expect("configuração deve conter todos os tipos de unidade")
    }

    pub fn terrain(&self, terrain: Terrain) -> TerrainStats {
        self.terrains
            .get(&terrain)
            .copied()
            .unwrap_or(TerrainStats {
                move_cost_percent: 100,
                defense_bonus: 0,
            })
    }
}

impl Default for GameConfig {
    fn default() -> Self {
        let mut units = BTreeMap::new();

        units.insert(
            UnitKind::Infantry,
            UnitStats {
                cost: Resources {
                    money: 100,
                    metal: 10,
                    oil: 0,
                },
                upkeep: Resources {
                    money: 5,
                    metal: 0,
                    oil: 0,
                },
                max_hp: 100,
                attack: 10,
                defense: 3,
                build_ticks: 5,
                speed_km_per_tick: 100,
                sea_speed_percent: 50,
                vision_range: 1,
                bonus_vs: BTreeMap::from([(UnitKind::Artillery, 130)]),
            },
        );

        units.insert(
            UnitKind::Tank,
            UnitStats {
                cost: Resources {
                    money: 300,
                    metal: 50,
                    oil: 30,
                },
                upkeep: Resources {
                    money: 15,
                    metal: 2,
                    oil: 3,
                },
                max_hp: 200,
                attack: 28,
                defense: 8,
                build_ticks: 10,
                speed_km_per_tick: 200,
                sea_speed_percent: 50,
                vision_range: 1,
                bonus_vs: BTreeMap::from([(UnitKind::Infantry, 150), (UnitKind::Artillery, 120)]),
            },
        );

        units.insert(
            UnitKind::Artillery,
            UnitStats {
                cost: Resources {
                    money: 240,
                    metal: 40,
                    oil: 15,
                },
                upkeep: Resources {
                    money: 12,
                    metal: 2,
                    oil: 1,
                },
                max_hp: 90,
                attack: 32,
                defense: 2,
                build_ticks: 8,
                speed_km_per_tick: 90,
                sea_speed_percent: 45,
                vision_range: 1,
                bonus_vs: BTreeMap::from([(UnitKind::Tank, 160), (UnitKind::Infantry, 130)]),
            },
        );

        units.insert(
            UnitKind::Aircraft,
            UnitStats {
                cost: Resources {
                    money: 400,
                    metal: 60,
                    oil: 60,
                },
                upkeep: Resources {
                    money: 20,
                    metal: 2,
                    oil: 6,
                },
                max_hp: 120,
                attack: 34,
                defense: 4,
                build_ticks: 12,
                speed_km_per_tick: 450,
                sea_speed_percent: 100,
                vision_range: 2,
                bonus_vs: BTreeMap::from([(UnitKind::Tank, 150), (UnitKind::Artillery, 170)]),
            },
        );

        units.insert(
            UnitKind::Navy,
            UnitStats {
                cost: Resources {
                    money: 450,
                    metal: 80,
                    oil: 50,
                },
                upkeep: Resources {
                    money: 22,
                    metal: 3,
                    oil: 5,
                },
                max_hp: 260,
                attack: 30,
                defense: 10,
                build_ticks: 14,
                speed_km_per_tick: 180,
                sea_speed_percent: 160,
                vision_range: 2,
                bonus_vs: BTreeMap::from([
                    (UnitKind::Aircraft, 150),
                    (UnitKind::Infantry, 125),
                    (UnitKind::Tank, 120),
                ]),
            },
        );

        Self {
            income_interval: 10,
            victory_control_percent: 60,
            unsupplied_attack_percent: 50,
            unsupplied_attrition: 5,
            units,
            terrains: default_terrains(),
        }
    }
}
