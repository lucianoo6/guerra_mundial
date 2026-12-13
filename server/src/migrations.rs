//! Versionamento e migração de snapshots salvos (A4).
//! Toda alteração incompatível em `MatchRecord` ou `GameState` deve incrementar
//! `CURRENT_SCHEMA_VERSION` e adicionar uma função `migrate_vN_to_vN1`.

use crate::matches::MatchRecord;
use serde_json::{Map, Value};

pub const CURRENT_SCHEMA_VERSION: u32 = 6;

/// Carrega e migra um snapshot JSON de qualquer versão suportada até `CURRENT_SCHEMA_VERSION`.
pub fn deserialize_and_migrate(raw: &str) -> Result<MatchRecord, String> {
    let mut val: Value =
        serde_json::from_str(raw).map_err(|e| format!("JSON de snapshot inválido: {e}"))?;
    let mut version = match val.get("schema_version") {
        None => 1u32,
        Some(v) => {
            let raw_v = v
                .as_u64()
                .ok_or_else(|| "schema_version inválido (não numérico)".to_string())?;
            let parsed = u32::try_from(raw_v)
                .map_err(|_| format!("versão de schema {raw_v} fora do intervalo suportado"))?;
            if parsed == 0 {
                return Err("versão de schema 0 inválida".to_string());
            }
            parsed
        }
    };

    if version > CURRENT_SCHEMA_VERSION {
        return Err(format!(
            "versão de schema {version} mais nova que a suportada ({CURRENT_SCHEMA_VERSION})"
        ));
    }

    while version < CURRENT_SCHEMA_VERSION {
        match version {
            1 => migrate_v1_to_v2(&mut val)?,
            2 => migrate_v2_to_v3(&mut val)?,
            3 => migrate_v3_to_v4(&mut val)?,
            4 => migrate_v4_to_v5(&mut val)?,
            5 => migrate_v5_to_v6(&mut val)?,
            other => {
                return Err(format!(
                    "migração ausente para versão de schema {other} -> {}",
                    other + 1
                ))
            }
        }
        version += 1;
    }

    let mut rec: MatchRecord = serde_json::from_value(val).map_err(|e| {
        format!("snapshot migrado não corresponde a MatchRecord v{CURRENT_SCHEMA_VERSION}: {e}")
    })?;
    rec.schema_version = CURRENT_SCHEMA_VERSION;
    Ok(rec)
}

/// Migração v1 -> v2:
/// - adiciona `schema_version = 2` e `replay_commands = []`
/// - garante `rng_seed`, `rng_state`, `terrain = "Plains"` em províncias legadas e `supplied = true` em unidades.
fn migrate_v1_to_v2(val: &mut Value) -> Result<(), String> {
    let obj = val
        .as_object_mut()
        .ok_or_else(|| "snapshot v1 deve ser um objeto JSON".to_string())?;
    obj.insert("schema_version".into(), Value::from(2));
    obj.entry("replay_commands")
        .or_insert_with(|| Value::Array(Vec::new()));

    if let Some(state) = obj.get_mut("state").and_then(Value::as_object_mut) {
        state.entry("rng_seed").or_insert_with(|| Value::from(1u64));
        state
            .entry("rng_state")
            .or_insert_with(|| Value::from(1u64));
        state
            .entry("finished")
            .or_insert_with(|| Value::from(false));
        state.entry("winner").or_insert(Value::Null);
        state
            .entry("alliances")
            .or_insert_with(|| Value::Array(Vec::new()));
        state
            .entry("alliance_proposals")
            .or_insert_with(|| Value::Array(Vec::new()));

        if let Some(provs) = state.get_mut("provinces").and_then(Value::as_object_mut) {
            for p in provs.values_mut() {
                if let Some(po) = p.as_object_mut() {
                    po.entry("terrain")
                        .or_insert_with(|| Value::String("Plains".into()));
                }
            }
        }
        if let Some(units) = state.get_mut("units").and_then(Value::as_object_mut) {
            for u in units.values_mut() {
                if let Some(uo) = u.as_object_mut() {
                    uo.entry("supplied").or_insert_with(|| Value::from(true));
                }
            }
        }
    }
    Ok(())
}

/// Migração v2 -> v3 (J1 + J2 + J3):
/// - adiciona `tick_ms = 1000` (velocidade 1x)
/// - preenche `ticks_total` nos movimentos em andamento
/// - cria um `Army` para cada unidade existente que ainda não pertence a um exército.
fn migrate_v2_to_v3(val: &mut Value) -> Result<(), String> {
    let obj = val
        .as_object_mut()
        .ok_or_else(|| "snapshot v2 deve ser um objeto JSON".to_string())?;
    obj.insert("schema_version".into(), Value::from(3));
    obj.entry("tick_ms").or_insert_with(|| Value::from(1000u64));

    if let Some(state) = obj.get_mut("state").and_then(Value::as_object_mut) {
        let mut armies_map = Map::new();
        let mut next_army_id = 1u64;

        if let Some(units) = state.get_mut("units").and_then(Value::as_object_mut) {
            for u in units.values_mut() {
                if let Some(uo) = u.as_object_mut() {
                    if let Some(mv) = uo.get_mut("movement").and_then(Value::as_object_mut) {
                        let tl = mv
                            .get("ticks_left")
                            .and_then(Value::as_u64)
                            .unwrap_or(1)
                            .max(1);
                        mv.entry("ticks_total").or_insert_with(|| Value::from(tl));
                    }
                    let uid = uo.get("id").and_then(Value::as_u64).unwrap_or(0);
                    let owner = uo.get("owner").and_then(Value::as_u64).unwrap_or(0);
                    let location = uo.get("location").and_then(Value::as_u64).unwrap_or(0);
                    let supplied = uo.get("supplied").and_then(Value::as_bool).unwrap_or(true);
                    let mv_clone = uo.get("movement").cloned().unwrap_or(Value::Null);
                    if uid > 0 {
                        let aid = next_army_id;
                        next_army_id += 1;
                        armies_map.insert(
                            aid.to_string(),
                            serde_json::json!({
                                "id": aid,
                                "owner": owner,
                                "location": location,
                                "units": [uid],
                                "movement": mv_clone,
                                "supplied": supplied,
                            }),
                        );
                    }
                }
            }
        }
        state
            .entry("armies")
            .or_insert_with(|| Value::Object(armies_map));
        state
            .entry("next_army_id")
            .or_insert_with(|| Value::from(next_army_id));
    }
    Ok(())
}

/// Migração v3 -> v4 (J4 + J5 + J6):
/// - adiciona `constructions = []` no estado
/// - inicializa `buildings` nas províncias (com Quartel e Fábrica nas províncias já controladas)
/// - adiciona `researched_techs` e `active_research` nos jogadores
/// - adiciona `stance`, `paused` e `attack_target` nos exércitos
/// - garante novas unidades/construções/tecnologias no `config` se o snapshot tiver `config` antigo.
fn migrate_v3_to_v4(val: &mut Value) -> Result<(), String> {
    let obj = val
        .as_object_mut()
        .ok_or_else(|| "snapshot v3 deve ser um objeto JSON".to_string())?;
    obj.insert("schema_version".into(), Value::from(4));

    if let Some(state) = obj.get_mut("state").and_then(Value::as_object_mut) {
        state
            .entry("constructions")
            .or_insert_with(|| Value::Array(Vec::new()));

        if let Some(provs) = state.get_mut("provinces").and_then(Value::as_object_mut) {
            for p in provs.values_mut() {
                if let Some(po) = p.as_object_mut() {
                    let has_owner = po.get("owner").is_some_and(|v| !v.is_null());
                    let b_entry = po
                        .entry("buildings")
                        .or_insert_with(|| Value::Object(Map::new()));
                    if has_owner {
                        if let Some(bm) = b_entry.as_object_mut() {
                            if bm.is_empty() {
                                bm.insert(
                                    "Barracks".into(),
                                    serde_json::json!({"kind": "Barracks", "hp": 120, "max_hp": 120}),
                                );
                                bm.insert(
                                    "Factory".into(),
                                    serde_json::json!({"kind": "Factory", "hp": 160, "max_hp": 160}),
                                );
                            }
                        }
                    }
                }
            }
        }

        if let Some(players) = state.get_mut("players").and_then(Value::as_object_mut) {
            for pl in players.values_mut() {
                if let Some(plo) = pl.as_object_mut() {
                    plo.entry("researched_techs")
                        .or_insert_with(|| Value::Array(Vec::new()));
                    plo.entry("active_research").or_insert(Value::Null);
                }
            }
        }

        if let Some(armies) = state.get_mut("armies").and_then(Value::as_object_mut) {
            for a in armies.values_mut() {
                if let Some(ao) = a.as_object_mut() {
                    ao.entry("stance")
                        .or_insert_with(|| Value::String("Normal".into()));
                    ao.entry("paused").or_insert_with(|| Value::from(false));
                    ao.entry("attack_target").or_insert(Value::Null);
                }
            }
        }

        // Mescla campos novos em `config` caso o snapshot legado já traga um `config` parcial.
        if let Some(cfg) = state.get_mut("config").and_then(Value::as_object_mut) {
            let def_val = serde_json::to_value(game_core::GameConfig::default())
                .map_err(|e| format!("serializar config padrão: {e}"))?;
            if let Some(def_obj) = def_val.as_object() {
                for key in [
                    "fortify_defense_bonus",
                    "assault_attack_percent",
                    "building_combat_damage",
                    "buildings",
                    "techs",
                ] {
                    if !cfg.contains_key(key) {
                        if let Some(v) = def_obj.get(key) {
                            cfg.insert(key.into(), v.clone());
                        }
                    }
                }
                if let (Some(units), Some(def_units)) = (
                    cfg.get_mut("units").and_then(Value::as_object_mut),
                    def_obj.get("units").and_then(Value::as_object),
                ) {
                    for (uk, uv) in def_units {
                        units.entry(uk.clone()).or_insert_with(|| uv.clone());
                    }
                }
            }
        }
    }
    Ok(())
}

/// Migração v4 -> v5 (J7 Aéreo/Naval + J8 Moral/Ocupação/Espionagem/Mísseis):
/// - adiciona `is_sea`, `morale = 100`, `occupation_ticks = 0` em províncias
/// - adiciona `recon_reveals` e `intel_reports` nos jogadores
/// - adiciona `missiles = []` e `next_missile_id = 1` no estado
/// - adiciona campos `home_base`, `air_mission`, `bombard_target` nos exércitos
/// - mescla novos parâmetros J7/J8 e tecnologia `tactical_missiles` no `config`.
fn migrate_v4_to_v5(val: &mut Value) -> Result<(), String> {
    let obj = val
        .as_object_mut()
        .ok_or_else(|| "snapshot v4 deve ser um objeto JSON".to_string())?;
    obj.insert("schema_version".into(), Value::from(5));

    if let Some(state) = obj.get_mut("state").and_then(Value::as_object_mut) {
        state
            .entry("missiles")
            .or_insert_with(|| Value::Array(Vec::new()));
        state
            .entry("next_missile_id")
            .or_insert_with(|| Value::from(1u64));

        if let Some(provs) = state.get_mut("provinces").and_then(Value::as_object_mut) {
            for p in provs.values_mut() {
                if let Some(po) = p.as_object_mut() {
                    po.entry("is_sea").or_insert_with(|| Value::from(false));
                    po.entry("morale").or_insert_with(|| Value::from(100u8));
                    po.entry("occupation_ticks")
                        .or_insert_with(|| Value::from(0u32));
                }
            }
        }

        if let Some(players) = state.get_mut("players").and_then(Value::as_object_mut) {
            for pl in players.values_mut() {
                if let Some(plo) = pl.as_object_mut() {
                    plo.entry("recon_reveals")
                        .or_insert_with(|| Value::Object(Map::new()));
                    plo.entry("intel_reports")
                        .or_insert_with(|| Value::Array(Vec::new()));
                }
            }
        }

        if let Some(armies) = state.get_mut("armies").and_then(Value::as_object_mut) {
            for a in armies.values_mut() {
                if let Some(ao) = a.as_object_mut() {
                    ao.entry("home_base").or_insert(Value::Null);
                    ao.entry("air_mission").or_insert(Value::Null);
                    ao.entry("bombard_target").or_insert(Value::Null);
                }
            }
        }

        if let Some(cfg) = state.get_mut("config").and_then(Value::as_object_mut) {
            let def_val = serde_json::to_value(game_core::GameConfig::default())
                .map_err(|e| format!("serializar config padrão: {e}"))?;
            if let Some(def_obj) = def_val.as_object() {
                for (k, v) in def_obj {
                    cfg.entry(k.clone()).or_insert_with(|| v.clone());
                }
                for map_key in ["units", "buildings", "techs", "terrains"] {
                    if let (Some(target), Some(def_map)) = (
                        cfg.get_mut(map_key).and_then(Value::as_object_mut),
                        def_obj.get(map_key).and_then(Value::as_object),
                    ) {
                        for (mk, mv) in def_map {
                            target.entry(mk.clone()).or_insert_with(|| mv.clone());
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// Migração v5 -> v6 (E1 50 Nações + E2 Bots + E3 Pontos de Vitória):
/// - adiciona `scenario = "south_america"` e `bot_players = []` no `MatchRecord`
/// - adiciona `victory_points_target = null` no estado
/// - inicializa `victory_points` (0 em zonas marítimas, 1 em províncias terrestres) e `is_key_province = false`
/// - garante `key_province_vp` no `config`.
fn migrate_v5_to_v6(val: &mut Value) -> Result<(), String> {
    let obj = val
        .as_object_mut()
        .ok_or_else(|| "snapshot v5 deve ser um objeto JSON".to_string())?;
    obj.insert("schema_version".into(), Value::from(6));
    obj.entry("scenario")
        .or_insert_with(|| Value::String("south_america".into()));
    obj.entry("bot_players")
        .or_insert_with(|| Value::Array(Vec::new()));

    if let Some(state) = obj.get_mut("state").and_then(Value::as_object_mut) {
        state.entry("victory_points_target").or_insert(Value::Null);
        if let Some(provs) = state.get_mut("provinces").and_then(Value::as_object_mut) {
            for p in provs.values_mut() {
                if let Some(po) = p.as_object_mut() {
                    let is_sea = po.get("is_sea").and_then(Value::as_bool).unwrap_or(false);
                    let default_vp = if is_sea { 0u32 } else { 1u32 };
                    po.entry("victory_points")
                        .or_insert_with(|| Value::from(default_vp));
                    po.entry("is_key_province")
                        .or_insert_with(|| Value::from(false));
                }
            }
        }
        if let Some(cfg) = state.get_mut("config").and_then(Value::as_object_mut) {
            cfg.entry("key_province_vp")
                .or_insert_with(|| Value::from(5u32));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::{tick, ArmyStance, BuildingKind, GameConfig, TechTreeFile, Terrain, UnitKind};

    #[test]
    fn carrega_e_migra_snapshot_legado_v1_do_repositorio() {
        let fixture = include_str!("../fixtures/match_v1.json");
        let mut rec = deserialize_and_migrate(fixture).unwrap();
        assert_eq!(rec.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(rec.tick_ms, 1000);
        assert_eq!(rec.id, "legacy-v1");
        assert_eq!(rec.state.tick, 15);
        assert_eq!(rec.state.provinces[&1].terrain, Terrain::Plains);
        assert!(rec.state.provinces[&1].has_operational_building(BuildingKind::Barracks));
        assert!(rec.state.units[&1].supplied);
        assert_eq!(rec.state.armies.len(), 1);
        assert!(rec.tokens.contains_key("tok-legado-1"));

        tick(&mut rec.state);
        assert_eq!(rec.state.tick, 16);
    }

    #[test]
    fn carrega_e_migra_snapshot_legado_v2_com_movimento_e_exercitos() {
        let fixture = include_str!("../fixtures/match_v2.json");
        let rec = deserialize_and_migrate(fixture).unwrap();
        assert_eq!(rec.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(rec.tick_ms, 1000);
        assert_eq!(rec.state.armies.len(), 1);
        let army = rec.state.armies.values().next().unwrap();
        assert_eq!(army.units, vec![1]);
        assert_eq!(army.stance, ArmyStance::Normal);
        assert!(!army.paused);
        let mv = army.movement.as_ref().unwrap();
        assert_eq!(mv.ticks_left, 3);
        assert_eq!(mv.ticks_total, 3);
    }

    #[test]
    fn carrega_e_migra_snapshot_legado_v3_para_v4() {
        let fixture = include_str!("../fixtures/match_v3.json");
        let mut rec = deserialize_and_migrate(fixture).unwrap();
        assert_eq!(rec.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(rec.tick_ms, 200);
        assert!(rec.state.provinces[&1].has_operational_building(BuildingKind::Barracks));
        assert!(rec.state.provinces[&1].has_operational_building(BuildingKind::Factory));
        assert!(rec.state.players[&1].researched_techs.is_empty());
        assert!(rec.state.constructions.is_empty());
        tick(&mut rec.state);
        assert_eq!(rec.state.tick, 31);
    }

    #[test]
    fn arquivos_data_config_e_techs_carregam_sem_erro() {
        let cfg: GameConfig = serde_json::from_str(include_str!("../../data/config.json"))
            .expect("data/config.json inválido");
        let tree: TechTreeFile = serde_json::from_str(include_str!("../../data/techs.json"))
            .expect("data/techs.json inválido");
        let merged = cfg.with_tech_tree(tree);
        assert!(merged.units.contains_key(&UnitKind::Mechanized));
        assert!(merged.units.contains_key(&UnitKind::AntiAir));
        assert!(merged.buildings.contains_key(&BuildingKind::Airbase));
        assert!(merged.buildings.contains_key(&BuildingKind::RadarStation));
        assert!(merged.techs.contains_key("mechanized_doctrine"));
        assert!(merged.techs.contains_key("air_defense_grid"));
        assert!(merged.techs.contains_key("tactical_missiles"));

        let world: game_core::World = serde_json::from_str(include_str!("../../data/world.json"))
            .expect("data/world.json inválido");
        let sea_count = world.provinces.iter().filter(|p| p.is_sea).count();
        assert!(
            sea_count >= 140,
            "esperado >= 140 zonas marítimas, obtido {sea_count}"
        );
    }

    #[test]
    fn e1_cenario_mundo_50_nacoes_carrega_com_exercitos_iniciais_e_vp() {
        let world: game_core::World = serde_json::from_str(include_str!("../../data/world.json"))
            .expect("data/world.json inválido");
        let sc: game_core::Scenario =
            serde_json::from_str(include_str!("../../data/scenario_world.json"))
                .expect("data/scenario_world.json inválido");
        assert_eq!(sc.players.len(), 50);
        let cfg: GameConfig = serde_json::from_str(include_str!("../../data/config.json"))
            .expect("data/config.json inválido");
        let tree: TechTreeFile = serde_json::from_str(include_str!("../../data/techs.json"))
            .expect("data/techs.json inválido");
        let state = game_core::GameState::from_data_with_config(
            &world,
            &sc,
            crate::troops::with_troop_catalog(
                cfg.with_tech_tree(tree),
                concat!(env!("CARGO_MANIFEST_DIR"), "/../troops"),
            )
            .unwrap(),
        )
        .expect("cenário mundial 50 nações deve inicializar sem erro");
        assert_eq!(state.players.len(), 50);
        for player in &sc.players {
            let domains: std::collections::BTreeSet<_> = player
                .starting_units
                .iter()
                .copied()
                .chain(
                    player
                        .starting_unit_models
                        .iter()
                        .map(|id| state.config.unit_definitions[id].kind),
                )
                .map(game_core::UnitKind::domain)
                .collect();
            assert_eq!(
                state
                    .armies
                    .values()
                    .filter(|army| army.owner == player.id)
                    .count(),
                domains.len()
            );
        }
        let expected_units: usize = sc
            .players
            .iter()
            .map(|p| p.starting_units.len() + p.starting_unit_models.len())
            .sum();
        assert!(
            expected_units >= 150,
            "cada nação inicia com ao menos 3 unidades"
        );
        assert_eq!(
            state.units.len(),
            expected_units,
            "unidades iniciais = tipos + modelos de tropa definidos no cenário"
        );
        assert_eq!(state.victory_points_target, Some(220));
        let key_count = state
            .provinces
            .values()
            .filter(|p| p.is_key_province)
            .count();
        assert!(
            key_count >= 50,
            "capitais devem ser províncias-chave de 5 VP"
        );
    }

    #[test]
    fn recusa_snapshot_de_versao_futura_desconhecida() {
        let raw =
            r#"{"schema_version": 99, "id": "futuro", "name": "X", "state": {}, "tokens": {}}"#;
        let err = deserialize_and_migrate(raw).unwrap_err();
        assert!(err.contains("99"));
    }
}
