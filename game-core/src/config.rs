use crate::model::{ArmorClass, BuildingKind, ProvinceId, Resources, Terrain, UnitKind};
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
        (
            Terrain::Sea,
            TerrainStats {
                move_cost_percent: 100,
                defense_bonus: 0,
            },
        ),
    ])
}

/// Estatísticas e balanceamento de uma construção de província (J5, orientado por dados).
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

/// Efeito aplicado ao concluir uma tecnologia (J6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum TechEffect {
    UnlockUnit {
        kind: UnitKind,
    },
    UnlockBuilding {
        kind: BuildingKind,
    },
    UnitAttackBonus {
        kind: UnitKind,
        percent: u32,
    },
    UnitDefenseBonus {
        kind: UnitKind,
        bonus: i32,
    },
    UnitSpeedBonus {
        kind: UnitKind,
        percent: u32,
    },
    UnitVisionBonus {
        kind: UnitKind,
        bonus: u8,
    },
    /// Otimização de refino de petróleo bruto (aumenta rendimento de Gasolina/Diesel, QAV e derivados).
    RefiningEfficiency {
        #[serde(default)]
        ground_bonus_pct: u32,
        #[serde(default)]
        aviation_bonus_pct: u32,
        #[serde(default)]
        byproduct_bonus_pct: u32,
    },
}

fn default_liters_per_barrel() -> u32 {
    159
}
fn default_ground_fuel_pct() -> u32 {
    72
}
fn default_aviation_fuel_pct() -> u32 {
    10
}
fn default_byproducts_pct() -> u32 {
    18
}
fn default_byproduct_money_per_liter_milli() -> u32 {
    500
}
fn default_max_fuel_yield_pct() -> u32 {
    95
}
fn default_barrels_per_cycle() -> u32 {
    50
}

/// Parâmetros configuráveis de refino de petróleo bruto em derivados (1 barril = 159 L).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefiningConfig {
    #[serde(default = "default_liters_per_barrel")]
    pub liters_per_barrel: u32,
    /// Capacidade máxima de refino direto do estoque de petróleo bruto por ciclo (em barris).
    #[serde(default = "default_barrels_per_cycle")]
    pub barrels_per_cycle: u32,
    /// Fração base de Gasolina/Diesel extraída por barril (%, padrão 72 = 45% gasolina + 27% diesel).
    #[serde(default = "default_ground_fuel_pct")]
    pub ground_fuel_pct: u32,
    /// Fração base de Querosene de Aviação (QAV) extraída por barril (%, padrão 10).
    #[serde(default = "default_aviation_fuel_pct")]
    pub aviation_fuel_pct: u32,
    /// Fração base de Outros derivados (GLP, asfalto, petroquímicos) aproveitáveis (%, padrão 18).
    #[serde(default = "default_byproducts_pct")]
    pub byproducts_pct: u32,
    /// Receita em dinheiro (milésimos de $ por litro) dos derivados petroquímicos quando habilitados.
    #[serde(default = "default_byproduct_money_per_liter_milli")]
    pub byproduct_money_per_liter_milli: u32,
    /// Teto físico de rendimento combinado de combustíveis com craqueamento (%, padrão 95).
    #[serde(default = "default_max_fuel_yield_pct")]
    pub max_fuel_yield_pct: u32,
}

impl Default for RefiningConfig {
    fn default() -> Self {
        Self {
            liters_per_barrel: default_liters_per_barrel(),
            barrels_per_cycle: default_barrels_per_cycle(),
            ground_fuel_pct: default_ground_fuel_pct(),
            aviation_fuel_pct: default_aviation_fuel_pct(),
            byproducts_pct: default_byproducts_pct(),
            byproduct_money_per_liter_milli: default_byproduct_money_per_liter_milli(),
            max_fuel_yield_pct: default_max_fuel_yield_pct(),
        }
    }
}

/// Definição de tecnologia na árvore de pesquisa (J6, orientada por dados em `data/techs.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechDef {
    pub id: String,
    pub name: String,
    pub description: String,
    pub cost: Resources,
    pub research_ticks: u32,
    #[serde(default)]
    pub prerequisites: Vec<String>,
    #[serde(default)]
    pub effects: Vec<TechEffect>,
}

/// Estrutura raiz do arquivo `data/techs.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TechTreeFile {
    pub techs: Vec<TechDef>,
}

fn default_fortify_defense_bonus() -> i32 {
    3
}

fn default_assault_attack_percent() -> u32 {
    110
}

fn default_building_combat_damage() -> i32 {
    15
}

fn default_air_mission_max_km() -> u32 {
    2500
}

fn default_radar_station_range_km() -> u32 {
    450
}

fn default_air_intercept_radius_km() -> u32 {
    300
}

fn default_air_intercept_cooldown_ticks() -> u32 {
    5
}

fn default_air_intercept_pursuit_km() -> u32 {
    600
}

fn default_air_recon_duration_ticks() -> u32 {
    15
}

fn default_naval_bombard_building_damage() -> i32 {
    10
}

fn default_conquest_initial_morale() -> u8 {
    45
}

fn default_occupation_duration_ticks() -> u32 {
    20
}

fn default_morale_recovery_per_interval() -> u8 {
    5
}

fn default_morale_combat_penalty() -> u8 {
    8
}

fn default_low_morale_uprising_threshold() -> u8 {
    20
}

fn default_spy_cost() -> Resources {
    Resources {
        money: 220,
        metal: 0,
        oil: 10,
    }
}

fn default_spy_success_percent() -> u32 {
    75
}

fn default_spy_intel_duration_ticks() -> u32 {
    25
}

fn default_spy_sabotage_damage() -> i32 {
    45
}

fn default_spy_morale_drop() -> u8 {
    12
}

fn default_missile_cost() -> Resources {
    Resources {
        money: 350,
        metal: 60,
        oil: 40,
    }
}

fn default_missile_max_km() -> u32 {
    2200
}

fn default_missile_speed_km_per_hour() -> u32 {
    700
}

fn default_missile_unit_damage() -> i32 {
    45
}

fn default_missile_building_damage() -> i32 {
    60
}

fn default_missile_morale_drop() -> u8 {
    15
}

fn default_antiair_intercept_chance_percent() -> u32 {
    45
}

fn default_key_province_vp() -> u32 {
    5
}

fn default_land_route_water_cost_pct() -> u32 {
    300
}

fn default_embark_ticks() -> u32 {
    1800
}

fn default_max_land_stack() -> usize {
    10
}

fn default_max_air_stack() -> usize {
    5
}

fn default_air_refuel_ticks() -> u32 {
    1
}

fn default_combat_recovery_delay_ticks() -> u32 {
    300
}

fn default_legacy_salvo_travel() -> bool {
    true
}

fn default_air_patrol_fuel_ticks() -> u32 {
    30
}

fn default_aa_cooldown_ticks() -> u32 {
    3
}

fn default_base_heal_per_interval() -> i32 {
    5
}

fn default_missile_hp() -> i32 {
    50
}

fn default_one_u32() -> u32 {
    1
}

pub fn default_buildings() -> BTreeMap<BuildingKind, BuildingStats> {
    BTreeMap::from([
        (
            BuildingKind::Barracks,
            BuildingStats {
                cost: Resources {
                    money: 180,
                    metal: 20,
                    oil: 0,
                },
                build_ticks: 6,
                max_hp: 120,
                defense_bonus: 0,
                income_bonus: Resources::default(),
                vision_bonus: 0,
                is_supply_hub: false,
                required_tech: None,
            },
        ),
        (
            BuildingKind::Factory,
            BuildingStats {
                cost: Resources {
                    money: 320,
                    metal: 50,
                    oil: 15,
                },
                build_ticks: 10,
                max_hp: 160,
                defense_bonus: 0,
                income_bonus: Resources::default(),
                vision_bonus: 0,
                is_supply_hub: false,
                required_tech: None,
            },
        ),
        (
            BuildingKind::Airbase,
            BuildingStats {
                cost: Resources {
                    money: 380,
                    metal: 60,
                    oil: 35,
                },
                build_ticks: 12,
                max_hp: 140,
                defense_bonus: 0,
                income_bonus: Resources::default(),
                vision_bonus: 1,
                is_supply_hub: false,
                required_tech: None,
            },
        ),
        (
            BuildingKind::Port,
            BuildingStats {
                cost: Resources {
                    money: 360,
                    metal: 65,
                    oil: 25,
                },
                build_ticks: 12,
                max_hp: 150,
                defense_bonus: 0,
                income_bonus: Resources {
                    money: 20,
                    metal: 0,
                    oil: 0,
                },
                vision_bonus: 1,
                is_supply_hub: false,
                required_tech: None,
            },
        ),
        (
            BuildingKind::SupplyDepot,
            BuildingStats {
                cost: Resources {
                    money: 260,
                    metal: 35,
                    oil: 20,
                },
                build_ticks: 8,
                max_hp: 110,
                defense_bonus: 0,
                income_bonus: Resources {
                    money: 25,
                    metal: 3,
                    oil: 2,
                },
                vision_bonus: 0,
                is_supply_hub: true,
                required_tech: None,
            },
        ),
        (
            BuildingKind::Fortification,
            BuildingStats {
                cost: Resources {
                    money: 240,
                    metal: 45,
                    oil: 5,
                },
                build_ticks: 8,
                max_hp: 200,
                defense_bonus: 5,
                income_bonus: Resources::default(),
                vision_bonus: 0,
                is_supply_hub: false,
                required_tech: None,
            },
        ),
        (
            BuildingKind::RadarStation,
            BuildingStats {
                cost: Resources {
                    money: 280,
                    metal: 40,
                    oil: 20,
                },
                build_ticks: 9,
                max_hp: 100,
                defense_bonus: 0,
                income_bonus: Resources::default(),
                vision_bonus: 2,
                is_supply_hub: false,
                required_tech: Some("radar_network".to_string()),
            },
        ),
    ])
}

pub fn default_techs() -> BTreeMap<String, TechDef> {
    let list = vec![
        TechDef {
            id: "field_logistics".into(),
            name: "Logística de Campanha".into(),
            description: "Otimiza comboios e rotas de suprimento, aumentando a velocidade de Infantaria e Artilharia em 15%.".into(),
            cost: Resources { money: 200, metal: 20, oil: 15 },
            research_ticks: 15,
            prerequisites: vec![],
            effects: vec![
                TechEffect::UnitSpeedBonus { kind: UnitKind::Infantry, percent: 15 },
                TechEffect::UnitSpeedBonus { kind: UnitKind::Artillery, percent: 15 },
            ],
        },
        TechDef {
            id: "mechanized_doctrine".into(),
            name: "Doutrina Mecanizada".into(),
            description: "Libera a unidade Brigada Mecanizada e aumenta a velocidade dos Blindados em 10%.".into(),
            cost: Resources { money: 320, metal: 45, oil: 30 },
            research_ticks: 20,
            prerequisites: vec!["field_logistics".into()],
            effects: vec![
                TechEffect::UnlockUnit { kind: UnitKind::Mechanized },
                TechEffect::UnitSpeedBonus { kind: UnitKind::Tank, percent: 10 },
            ],
        },
        TechDef {
            id: "composite_armor".into(),
            name: "Blindagem Composta".into(),
            description: "Reforça a proteção estrutural de Blindados e Brigadas Mecanizadas (+3 de defesa).".into(),
            cost: Resources { money: 300, metal: 55, oil: 20 },
            research_ticks: 18,
            prerequisites: vec![],
            effects: vec![
                TechEffect::UnitDefenseBonus { kind: UnitKind::Tank, bonus: 3 },
                TechEffect::UnitDefenseBonus { kind: UnitKind::Mechanized, bonus: 3 },
            ],
        },
        TechDef {
            id: "radar_network".into(),
            name: "Rede de Radar".into(),
            description: "Desbloqueia a construção Estação de Radar e amplia o alcance de visão da Aviação (+1).".into(),
            cost: Resources { money: 260, metal: 40, oil: 20 },
            research_ticks: 16,
            prerequisites: vec![],
            effects: vec![
                TechEffect::UnlockBuilding { kind: BuildingKind::RadarStation },
                TechEffect::UnitVisionBonus { kind: UnitKind::Aircraft, bonus: 1 },
            ],
        },
        TechDef {
            id: "air_defense_grid".into(),
            name: "Defesa Antiaérea Móvel".into(),
            description: "Libera a unidade Bateria Antiaérea, especializada em abater aviação inimiga.".into(),
            cost: Resources { money: 340, metal: 50, oil: 25 },
            research_ticks: 20,
            prerequisites: vec!["radar_network".into()],
            effects: vec![TechEffect::UnlockUnit { kind: UnitKind::AntiAir }],
        },
        TechDef {
            id: "precision_ballistics".into(),
            name: "Balística de Precisão".into(),
            description: "Sistemas de tiro guiado aumentam o ataque da Artilharia (+25%) e da Marinha (+15%).".into(),
            cost: Resources { money: 380, metal: 60, oil: 30 },
            research_ticks: 22,
            prerequisites: vec!["composite_armor".into()],
            effects: vec![
                TechEffect::UnitAttackBonus { kind: UnitKind::Artillery, percent: 25 },
                TechEffect::UnitAttackBonus { kind: UnitKind::Navy, percent: 15 },
            ],
        },
        TechDef {
            id: "tactical_missiles".into(),
            name: "Mísseis Táticos Guiados".into(),
            description: "Habilita o lançamento de mísseis convencionais de longo alcance a partir de Fábricas ou Bases Aéreas (interceptáveis por Antiaérea).".into(),
            cost: Resources { money: 420, metal: 80, oil: 40 },
            research_ticks: 24,
            prerequisites: vec!["precision_ballistics".into()],
            effects: vec![],
        },
    ];
    list.into_iter().map(|t| (t.id.clone(), t)).collect()
}

/// Estatísticas e balanceamento de um tipo de unidade (orientado por dados).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitStats {
    pub cost: Resources,
    pub upkeep: Resources,
    /// Consumo de combustível durante deslocamento, em litros por quilômetro.
    #[serde(default)]
    pub fuel_liters_per_km: u32,
    /// Alcance máximo de ataque à distância em quilômetros. Zero desativa.
    #[serde(default)]
    pub attack_range_km: u32,
    #[serde(default)]
    pub projectile_speed_km_per_hour: u32,
    #[serde(default)]
    pub salvo_interval_ticks: u32,
    /// Distância máxima de voo a partir da base, em quilômetros. Usado apenas por aeronaves.
    #[serde(default)]
    pub flight_range_km: u32,
    /// Identifica forças de superfície no alcance visual de voo baixo.
    #[serde(default)]
    pub low_flight: bool,
    /// Alcance de detecção da unidade em quilômetros.
    #[serde(default)]
    pub radar_range_km: u32,
    pub max_hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub build_ticks: u32,
    #[serde(alias = "speed_km_per_tick")]
    pub speed_km_per_hour: u32,
    /// Multiplicador de velocidade em travessia marítima (em %, ex.: 50 = metade, 150 = 1.5x).
    #[serde(default = "default_100")]
    pub sea_speed_percent: u32,
    /// Alcance de visão em saltos de província (para Fog of War).
    #[serde(default = "default_vision")]
    pub vision_range: u8,
    /// Construção exigida na província para produzir esta unidade (J5).
    #[serde(default)]
    pub required_building: Option<BuildingKind>,
    /// Tecnologia exigida para produzir esta unidade (J6).
    #[serde(default)]
    pub required_tech: Option<String>,
    /// Bônus de ataque contra cada tipo de unidade alvo (em %, padrão 100).
    #[serde(default)]
    pub bonus_vs: BTreeMap<UnitKind, u32>,
    /// Unidade furtiva (baixa assinatura radar: oculta a sensores inimigos até combater ou AA local).
    #[serde(default)]
    pub stealth: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitDefinition {
    pub id: String,
    pub name: String,
    pub kind: UnitKind,
    pub stats: UnitStats,
}

fn default_100() -> u32 {
    100
}

fn default_vision() -> u8 {
    1
}

impl UnitStats {
    pub fn projectile_speed(&self) -> u32 {
        if self.projectile_speed_km_per_hour == 0 {
            7200
        } else {
            self.projectile_speed_km_per_hour
        }
    }

    pub fn salvo_interval(&self, kind: UnitKind) -> u32 {
        if self.salvo_interval_ticks > 0 {
            self.salvo_interval_ticks
        } else if kind == UnitKind::Navy {
            200
        } else {
            150
        }
    }

    pub fn movement_fuel_liters_per_km(&self) -> u32 {
        if self.fuel_liters_per_km > 0 {
            self.fuel_liters_per_km
        } else {
            self.upkeep.oil.max(0) as u32
        }
    }

    pub fn effective_radar_range_km(&self) -> u32 {
        if self.radar_range_km > 0 {
            self.radar_range_km
        } else {
            u32::from(self.vision_range).saturating_mul(112)
        }
    }

    /// Ticks para percorrer `km` quilômetros considerando se a aresta é marítima.
    pub fn travel_ticks(&self, km: u32, sea: bool) -> u32 {
        self.travel_ticks_with_speed_bonus(km, sea, 0)
    }

    /// Ticks para percorrer `km` aplicando bônus percentual de velocidade de pesquisa e escala temporal.
    pub fn travel_ticks_with_speed_bonus(&self, km: u32, sea: bool, speed_bonus_pct: u32) -> u32 {
        self.travel_ticks_scaled(km, sea, speed_bonus_pct, 1)
    }

    pub fn travel_ticks_scaled(
        &self,
        km: u32,
        sea: bool,
        speed_bonus_pct: u32,
        time_scale: u32,
    ) -> u32 {
        let base_speed =
            (self.speed_km_per_hour.max(1) as u64 * (100 + speed_bonus_pct as u64) / 100).max(1);
        let eff_speed = if sea {
            (base_speed * self.sea_speed_percent.max(10) as u64 / 100).max(1)
        } else {
            base_speed
        };
        let scaled_km = (km as u64).saturating_mul(time_scale.max(1) as u64);
        scaled_km.div_ceil(eff_speed).clamp(1, u32::MAX as u64) as u32
    }

    pub fn bonus_against(&self, target: UnitKind) -> u32 {
        self.bonus_vs.get(&target).copied().unwrap_or(100)
    }

    /// Multiplicador (%) contra uma `ArmorClass` (integra `bonus_vs` com a matriz por classe de armadura).
    pub fn bonus_against_armor(&self, attacker: UnitKind, target_armor: ArmorClass) -> u32 {
        let base_class = match (attacker, target_armor) {
            (UnitKind::Infantry, ArmorClass::Soft) => 100,
            (UnitKind::Infantry, ArmorClass::Hard) => 60,
            (UnitKind::Infantry, ArmorClass::Air | ArmorClass::Helicopter) => 40,
            (UnitKind::Mechanized, ArmorClass::Soft) => 125,
            (UnitKind::Mechanized, ArmorClass::Hard) => 95,
            (UnitKind::Tank, ArmorClass::Soft) => 140,
            (UnitKind::Tank, ArmorClass::Hard) => 120,
            (UnitKind::Artillery, ArmorClass::Soft) => 130,
            (UnitKind::Artillery, ArmorClass::Hard) => 150,
            (UnitKind::AntiAir, ArmorClass::Air | ArmorClass::Helicopter | ArmorClass::Missile) => {
                260
            }
            (UnitKind::AntiAir, ArmorClass::Hard) => 55,
            (UnitKind::Aircraft, ArmorClass::Hard) => 145,
            (UnitKind::Aircraft, ArmorClass::Soft) => 130,
            (UnitKind::Aircraft, ArmorClass::Naval) => 120,
            (UnitKind::Navy, ArmorClass::Naval) => 125,
            (UnitKind::Navy, ArmorClass::Air | ArmorClass::Missile) => 150,
            (UnitKind::Navy, ArmorClass::Soft | ArmorClass::Hard) => 120,
            _ => 100,
        };
        // Mantém compatibilidade com overrides explícitos em `bonus_vs`.
        let representative = match target_armor {
            ArmorClass::Soft => Some(UnitKind::Infantry),
            ArmorClass::Hard => Some(UnitKind::Tank),
            ArmorClass::Air | ArmorClass::Helicopter => Some(UnitKind::Aircraft),
            ArmorClass::Naval | ArmorClass::Submarine => Some(UnitKind::Navy),
            ArmorClass::Missile => None,
        };
        if let Some(rk) = representative {
            if let Some(&explicit) = self.bonus_vs.get(&rk) {
                return explicit;
            }
        }
        base_class
    }
}

/// Configuração global de regras e balanceamento da partida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameConfig {
    #[serde(default = "default_starting_resources")]
    pub starting_resources: Resources,
    #[serde(default)]
    pub single_province_head_start_hours: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub air_centers: BTreeMap<ProvinceId, [i32; 2]>,
    pub income_interval: u64,
    /// Porcentagem de pontos de vitória (ou território) necessária quando não há meta fixa de VP.
    pub victory_control_percent: u32,
    /// Pontos de vitória atribuídos a províncias-chave / capitais (E3).
    #[serde(default = "default_key_province_vp")]
    pub key_province_vp: u32,
    /// Ataque efetivo (%) quando a unidade está sem suprimento.
    pub unsupplied_attack_percent: u32,
    /// Dano de atrito por intervalo de renda quando a unidade está sem suprimento.
    pub unsupplied_attrition: i32,
    #[serde(default = "default_combat_recovery_delay_ticks")]
    pub combat_recovery_delay_ticks: u32,
    #[serde(default = "default_legacy_salvo_travel")]
    pub legacy_salvo_travel: bool,
    /// Bônus de defesa quando um exército está fortificado/defendendo (J4).
    #[serde(default = "default_fortify_defense_bonus")]
    pub fortify_defense_bonus: i32,
    /// Multiplicador de ataque (%) quando um exército executa ordem explícita de assalto (J4).
    #[serde(default = "default_assault_attack_percent")]
    pub assault_attack_percent: u32,
    /// Dano sofrido pelas construções de uma província a cada tick de combate (J5).
    #[serde(default = "default_building_combat_damage")]
    pub building_combat_damage: i32,
    /// Alcance operacional máximo (km) de missões aéreas a partir da base (J7).
    #[serde(default = "default_air_mission_max_km")]
    pub air_mission_max_km: u32,
    #[serde(default = "default_radar_station_range_km")]
    pub radar_station_range_km: u32,
    /// Raio (km) em que caças em patrulha interceptam aeronaves hostis (0 desliga).
    #[serde(default = "default_air_intercept_radius_km")]
    pub air_intercept_radius_km: u32,
    /// Ticks entre duas interceptações da mesma patrulha.
    #[serde(default = "default_air_intercept_cooldown_ticks")]
    pub air_intercept_cooldown_ticks: u32,
    /// Distância máxima (km) em que um interceptador persegue um contato aéreo (0 desliga).
    #[serde(default = "default_air_intercept_pursuit_km")]
    pub air_intercept_pursuit_km: u32,
    /// Duração (ticks) da revelação de reconhecimento aéreo sobre a província alvo (J7).
    #[serde(default = "default_air_recon_duration_ticks")]
    pub air_recon_duration_ticks: u32,
    /// Dano por tick às construções costeiras sob bombardeio naval (J7).
    #[serde(default = "default_naval_bombard_building_damage")]
    pub naval_bombard_building_damage: i32,
    /// Moral inicial de uma província recém-conquistada (J8).
    #[serde(default = "default_conquest_initial_morale")]
    pub conquest_initial_morale: u8,
    /// Duração da ocupação em ticks após conquista (J8).
    #[serde(default = "default_occupation_duration_ticks")]
    pub occupation_duration_ticks: u32,
    /// Recuperação de moral por intervalo de renda em províncias pacíficas (J8).
    #[serde(default = "default_morale_recovery_per_interval")]
    pub morale_recovery_per_interval: u8,
    /// Queda de moral sofrida em província sob combate/bombardeio (J8).
    #[serde(default = "default_morale_combat_penalty")]
    pub morale_combat_penalty: u8,
    /// Abaixo deste limite de moral, províncias ocupadas sem guarnição podem se rebelar (J8).
    #[serde(default = "default_low_morale_uprising_threshold")]
    pub low_morale_uprising_threshold: u8,
    /// Custo de uma missão de espionagem (J8).
    #[serde(default = "default_spy_cost")]
    pub spy_cost: Resources,
    /// Chance base (%) de sucesso de espionagem (J8).
    #[serde(default = "default_spy_success_percent")]
    pub spy_success_percent: u32,
    /// Duração (ticks) da revelação de inteligência por espionagem (J8).
    #[serde(default = "default_spy_intel_duration_ticks")]
    pub spy_intel_duration_ticks: u32,
    /// Dano de sabotagem a uma construção inimiga (J8).
    #[serde(default = "default_spy_sabotage_damage")]
    pub spy_sabotage_damage: i32,
    /// Queda de moral causada por sabotagem bem-sucedida (J8).
    #[serde(default = "default_spy_morale_drop")]
    pub spy_morale_drop: u8,
    /// Custo de lançamento de um míssil tático convencional (J8).
    #[serde(default = "default_missile_cost")]
    pub missile_cost: Resources,
    /// Alcance máximo (km) de mísseis táticos convencionais (J8).
    #[serde(default = "default_missile_max_km")]
    pub missile_max_km: u32,
    /// Velocidade (km/tick) do míssil tático em voo (J8).
    #[serde(default = "default_missile_speed_km_per_hour")]
    #[serde(alias = "missile_speed_km_per_tick")]
    pub missile_speed_km_per_hour: u32,
    /// Dano do míssil tático em unidades hostis no alvo (J8).
    #[serde(default = "default_missile_unit_damage")]
    pub missile_unit_damage: i32,
    /// Dano do míssil tático em construções no alvo (J8).
    #[serde(default = "default_missile_building_damage")]
    pub missile_building_damage: i32,
    /// Queda de moral causada pelo impacto do míssil tático (J8).
    #[serde(default = "default_missile_morale_drop")]
    pub missile_morale_drop: u8,
    /// Chance (%) de interceptação por unidade Antiaérea no alvo (J8).
    #[serde(default = "default_antiair_intercept_chance_percent")]
    pub antiair_intercept_chance_percent: u32,
    /// Duração base (ticks) de embarque/desembarque anfíbio (reduzida em 50% com Porto operacional).
    #[serde(default = "default_embark_ticks")]
    pub embark_ticks: u32,
    /// Peso dos trechos com água na escolha de rotas terrestres. Não altera o tempo de marcha.
    #[serde(default = "default_land_route_water_cost_pct")]
    pub land_route_water_cost_pct: u32,
    /// Limite de unidades terrestres por pilha antes da penalidade de empilhamento.
    #[serde(default = "default_max_land_stack")]
    pub max_land_stack: usize,
    /// Limite de unidades aéreas por pilha antes da penalidade de empilhamento.
    #[serde(default = "default_max_air_stack")]
    pub max_air_stack: usize,
    /// Duração (ticks) do reabastecimento obrigatório em base aérea após missão.
    #[serde(default = "default_air_refuel_ticks")]
    pub air_refuel_ticks: u32,
    /// Duração padrão (ticks) de combustível em patrulha aérea.
    #[serde(default = "default_air_patrol_fuel_ticks")]
    pub air_patrol_fuel_ticks: u32,
    #[serde(default)]
    pub air_sortie_ticks: u32,
    #[serde(default)]
    pub aggressive_air_patrol: bool,
    /// Cooldown (ticks) do disparo automático passivo de baterias Antiaéreas (AA).
    #[serde(default = "default_aa_cooldown_ticks")]
    pub aa_cooldown_ticks: u32,
    /// HP recuperado por intervalo de suprimento quando estacionado em base compatível.
    #[serde(default = "default_base_heal_per_interval")]
    pub base_heal_per_interval: i32,
    /// HP inicial de um míssil tático em voo (interceptável por dano AA).
    #[serde(default = "default_missile_hp")]
    pub missile_hp: i32,
    /// Fator de escala temporal de deslocamento (1 = padrão rápido; 3600 = ritmo Conflict of Nations em km/h a 1x).
    #[serde(default = "default_one_u32")]
    pub travel_time_scale: u32,
    /// Configuração do sistema de refino de petróleo bruto em Gasolina/Diesel, QAV e derivados.
    #[serde(default)]
    pub refining: RefiningConfig,
    pub units: BTreeMap<UnitKind, UnitStats>,
    #[serde(default)]
    pub unit_definitions: BTreeMap<String, UnitDefinition>,
    #[serde(default = "default_terrains")]
    pub terrains: BTreeMap<Terrain, TerrainStats>,
    #[serde(default = "default_buildings")]
    pub buildings: BTreeMap<BuildingKind, BuildingStats>,
    #[serde(default = "default_techs")]
    pub techs: BTreeMap<String, TechDef>,
}

impl GameConfig {
    pub const TRANSPORT_SHIP_ID: &'static str = "rfa-lyme-bay";

    pub fn transport_ship_stats(&self) -> &UnitStats {
        self.definition_stats(Some(Self::TRANSPORT_SHIP_ID), UnitKind::Navy)
    }
    pub fn unit(&self, kind: UnitKind) -> &UnitStats {
        self.units
            .get(&kind)
            .expect("configuração deve conter todos os tipos de unidade")
    }

    pub fn unit_definition(&self, id: &str) -> Option<&UnitDefinition> {
        self.unit_definitions.get(id)
    }

    pub fn definition_stats(&self, id: Option<&str>, fallback: UnitKind) -> &UnitStats {
        id.and_then(|value| self.unit_definition(value))
            .filter(|definition| definition.kind == fallback)
            .map(|definition| &definition.stats)
            .unwrap_or_else(|| self.unit(fallback))
    }

    pub fn building(&self, kind: BuildingKind) -> &BuildingStats {
        self.buildings
            .get(&kind)
            .expect("configuração deve conter todos os tipos de construção")
    }

    pub fn tech(&self, id: &str) -> Option<&TechDef> {
        self.techs.get(id)
    }

    /// Carrega a árvore de tecnologias de um `TechTreeFile` para dentro da configuração.
    pub fn with_tech_tree(mut self, tree: TechTreeFile) -> Self {
        self.techs = tree.techs.into_iter().map(|t| (t.id.clone(), t)).collect();
        self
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

    /// Modificador de ataque (%) e bônus de defesa específico por classe de unidade e terreno.
    /// Ex.: Blindados sofrem penalidade em Montanha/Floresta/Selva; Infantaria ganha defesa extra.
    pub fn terrain_combat_modifiers(&self, terrain: Terrain, kind: UnitKind) -> (i64, i32) {
        let base_def = self.terrain(terrain).defense_bonus;
        match (terrain, kind) {
            (Terrain::Mountain, UnitKind::Tank | UnitKind::Mechanized) => (65, base_def / 2),
            (Terrain::Forest | Terrain::Jungle, UnitKind::Tank) => (75, base_def / 2),
            (Terrain::Mountain | Terrain::Forest | Terrain::Jungle, UnitKind::Infantry) => {
                (100, base_def + 2)
            }
            _ => (100, base_def),
        }
    }

    /// Eficiência de combate (%) por empilhamento (`stacking`):
    /// acima de `max_land_stack` (10) ou `max_air_stack` (5), perde 10% por unidade extra (mín. 20%).
    pub fn stacking_efficiency_percent(&self, count: usize, is_air: bool) -> i64 {
        let limit = if is_air {
            self.max_air_stack.max(1)
        } else {
            self.max_land_stack.max(1)
        };
        if count <= limit {
            100
        } else {
            let over = (count - limit) as i64;
            (100 - over * 10).max(20)
        }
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
                    oil: 1,
                },
                fuel_liters_per_km: 1,
                attack_range_km: 0,
                projectile_speed_km_per_hour: 0,
                salvo_interval_ticks: 0,
                flight_range_km: 0,
                radar_range_km: 112,
                stealth: false,
                low_flight: false,
                max_hp: 100,
                attack: 10,
                defense: 3,
                build_ticks: 5,
                speed_km_per_hour: 100,
                sea_speed_percent: 50,
                vision_range: 1,
                required_building: Some(BuildingKind::Barracks),
                required_tech: None,
                bonus_vs: BTreeMap::from([(UnitKind::Artillery, 130), (UnitKind::AntiAir, 125)]),
            },
        );

        units.insert(
            UnitKind::Mechanized,
            UnitStats {
                cost: Resources {
                    money: 210,
                    metal: 30,
                    oil: 15,
                },
                upkeep: Resources {
                    money: 10,
                    metal: 1,
                    oil: 2,
                },
                fuel_liters_per_km: 4,
                attack_range_km: 0,
                projectile_speed_km_per_hour: 0,
                salvo_interval_ticks: 0,
                flight_range_km: 0,
                radar_range_km: 112,
                stealth: false,
                low_flight: false,
                max_hp: 150,
                attack: 20,
                defense: 6,
                build_ticks: 7,
                speed_km_per_hour: 180,
                sea_speed_percent: 50,
                vision_range: 1,
                required_building: Some(BuildingKind::Factory),
                required_tech: Some("mechanized_doctrine".into()),
                bonus_vs: BTreeMap::from([
                    (UnitKind::Infantry, 135),
                    (UnitKind::Artillery, 130),
                    (UnitKind::AntiAir, 125),
                ]),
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
                fuel_liters_per_km: 7,
                attack_range_km: 0,
                projectile_speed_km_per_hour: 0,
                salvo_interval_ticks: 0,
                flight_range_km: 0,
                radar_range_km: 112,
                stealth: false,
                low_flight: false,
                max_hp: 200,
                attack: 28,
                defense: 8,
                build_ticks: 10,
                speed_km_per_hour: 200,
                sea_speed_percent: 50,
                vision_range: 1,
                required_building: Some(BuildingKind::Factory),
                required_tech: None,
                bonus_vs: BTreeMap::from([
                    (UnitKind::Infantry, 150),
                    (UnitKind::Artillery, 120),
                    (UnitKind::AntiAir, 140),
                ]),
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
                fuel_liters_per_km: 4,
                attack_range_km: 250,
                projectile_speed_km_per_hour: 0,
                salvo_interval_ticks: 0,
                flight_range_km: 0,
                radar_range_km: 250,
                stealth: false,
                low_flight: false,
                max_hp: 90,
                attack: 32,
                defense: 2,
                build_ticks: 8,
                speed_km_per_hour: 90,
                sea_speed_percent: 45,
                vision_range: 1,
                required_building: Some(BuildingKind::Factory),
                required_tech: None,
                bonus_vs: BTreeMap::from([
                    (UnitKind::Tank, 160),
                    (UnitKind::Infantry, 130),
                    (UnitKind::Mechanized, 135),
                ]),
            },
        );

        units.insert(
            UnitKind::AntiAir,
            UnitStats {
                cost: Resources {
                    money: 230,
                    metal: 35,
                    oil: 15,
                },
                upkeep: Resources {
                    money: 10,
                    metal: 1,
                    oil: 2,
                },
                fuel_liters_per_km: 4,
                attack_range_km: 0,
                projectile_speed_km_per_hour: 0,
                salvo_interval_ticks: 0,
                flight_range_km: 0,
                radar_range_km: 224,
                stealth: false,
                low_flight: false,
                max_hp: 110,
                attack: 22,
                defense: 5,
                build_ticks: 8,
                speed_km_per_hour: 140,
                sea_speed_percent: 50,
                vision_range: 2,
                required_building: Some(BuildingKind::Factory),
                required_tech: Some("air_defense_grid".into()),
                bonus_vs: BTreeMap::from([(UnitKind::Aircraft, 220)]),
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
                fuel_liters_per_km: 5,
                attack_range_km: 900,
                projectile_speed_km_per_hour: 0,
                salvo_interval_ticks: 0,
                flight_range_km: default_air_mission_max_km(),
                radar_range_km: 900,
                stealth: false,
                low_flight: false,
                max_hp: 120,
                attack: 34,
                defense: 4,
                build_ticks: 12,
                speed_km_per_hour: 450,
                sea_speed_percent: 100,
                vision_range: 2,
                required_building: Some(BuildingKind::Airbase),
                required_tech: None,
                bonus_vs: BTreeMap::from([
                    (UnitKind::Tank, 150),
                    (UnitKind::Artillery, 170),
                    (UnitKind::Mechanized, 140),
                ]),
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
                fuel_liters_per_km: 40,
                attack_range_km: 450,
                projectile_speed_km_per_hour: 0,
                salvo_interval_ticks: 0,
                flight_range_km: 0,
                radar_range_km: 450,
                stealth: false,
                low_flight: false,
                max_hp: 260,
                attack: 30,
                defense: 10,
                build_ticks: 14,
                speed_km_per_hour: 180,
                sea_speed_percent: 160,
                vision_range: 2,
                required_building: Some(BuildingKind::Port),
                required_tech: None,
                bonus_vs: BTreeMap::from([
                    (UnitKind::Aircraft, 150),
                    (UnitKind::Infantry, 125),
                    (UnitKind::Tank, 120),
                ]),
            },
        );

        Self {
            starting_resources: default_starting_resources(),
            single_province_head_start_hours: 0,
            air_centers: BTreeMap::new(),
            income_interval: 10,
            victory_control_percent: 60,
            key_province_vp: default_key_province_vp(),
            unsupplied_attack_percent: 50,
            unsupplied_attrition: 1,
            combat_recovery_delay_ticks: default_combat_recovery_delay_ticks(),
            legacy_salvo_travel: default_legacy_salvo_travel(),
            fortify_defense_bonus: default_fortify_defense_bonus(),
            assault_attack_percent: default_assault_attack_percent(),
            building_combat_damage: default_building_combat_damage(),
            air_mission_max_km: default_air_mission_max_km(),
            radar_station_range_km: default_radar_station_range_km(),
            air_intercept_radius_km: default_air_intercept_radius_km(),
            air_intercept_cooldown_ticks: default_air_intercept_cooldown_ticks(),
            air_intercept_pursuit_km: default_air_intercept_pursuit_km(),
            air_recon_duration_ticks: default_air_recon_duration_ticks(),
            naval_bombard_building_damage: default_naval_bombard_building_damage(),
            conquest_initial_morale: default_conquest_initial_morale(),
            occupation_duration_ticks: default_occupation_duration_ticks(),
            morale_recovery_per_interval: default_morale_recovery_per_interval(),
            morale_combat_penalty: default_morale_combat_penalty(),
            low_morale_uprising_threshold: default_low_morale_uprising_threshold(),
            spy_cost: default_spy_cost(),
            spy_success_percent: default_spy_success_percent(),
            spy_intel_duration_ticks: default_spy_intel_duration_ticks(),
            spy_sabotage_damage: default_spy_sabotage_damage(),
            spy_morale_drop: default_spy_morale_drop(),
            missile_cost: default_missile_cost(),
            missile_max_km: default_missile_max_km(),
            missile_speed_km_per_hour: default_missile_speed_km_per_hour(),
            missile_unit_damage: default_missile_unit_damage(),
            missile_building_damage: default_missile_building_damage(),
            missile_morale_drop: default_missile_morale_drop(),
            antiair_intercept_chance_percent: default_antiair_intercept_chance_percent(),
            embark_ticks: default_embark_ticks(),
            land_route_water_cost_pct: default_land_route_water_cost_pct(),
            max_land_stack: default_max_land_stack(),
            max_air_stack: default_max_air_stack(),
            air_refuel_ticks: default_air_refuel_ticks(),
            air_patrol_fuel_ticks: default_air_patrol_fuel_ticks(),
            air_sortie_ticks: 0,
            aggressive_air_patrol: false,
            aa_cooldown_ticks: default_aa_cooldown_ticks(),
            base_heal_per_interval: default_base_heal_per_interval(),
            missile_hp: default_missile_hp(),
            travel_time_scale: default_one_u32(),
            refining: RefiningConfig::default(),
            units,
            unit_definitions: BTreeMap::new(),
            terrains: default_terrains(),
            buildings: default_buildings(),
            techs: default_techs(),
        }
    }
}

fn default_starting_resources() -> Resources {
    Resources {
        money: 1_000,
        metal: 100,
        oil: 100_000,
    }
}
