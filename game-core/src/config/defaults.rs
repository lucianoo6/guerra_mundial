//! Construções e tecnologias padrão, usadas quando `data/config.json` / `data/techs.json` não definem.

use super::*;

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

pub(super) fn default_conquest_initial_morale() -> u8 {
    45
}

pub(super) fn default_occupation_duration_ticks() -> u32 {
    20
}

pub(super) fn default_capture_damage_pct() -> u32 {
    25
}

pub(super) fn default_morale_recovery_per_interval() -> u8 {
    5
}

pub(super) fn default_missile_cost() -> Resources {
    Resources {
        money: 350,
        metal: 60,
        oil: 40,
    }
}

pub(super) fn default_missile_max_km() -> u32 {
    2200
}

pub(super) fn default_missile_speed_km_per_hour() -> u32 {
    700
}

pub(super) fn default_missile_unit_damage() -> i32 {
    45
}

pub(super) fn default_missile_building_damage() -> i32 {
    60
}

pub(super) fn default_missile_morale_drop() -> u8 {
    15
}
