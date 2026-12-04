//! Versionamento e migração de snapshots salvos (A4).
//! Toda alteração incompatível em `MatchRecord` ou `GameState` deve incrementar
//! `CURRENT_SCHEMA_VERSION` e adicionar uma função `migrate_vN_to_vN1`.

use crate::matches::MatchRecord;
use serde_json::{Map, Value};

pub const CURRENT_SCHEMA_VERSION: u32 = 3;

/// Carrega e migra um snapshot JSON de qualquer versão suportada até `CURRENT_SCHEMA_VERSION`.
pub fn deserialize_and_migrate(raw: &str) -> Result<MatchRecord, String> {
    let mut val: Value =
        serde_json::from_str(raw).map_err(|e| format!("JSON de snapshot inválido: {e}"))?;
    let mut version = val
        .get("schema_version")
        .and_then(Value::as_u64)
        .map(|v| v as u32)
        .unwrap_or(1);

    if version > CURRENT_SCHEMA_VERSION {
        return Err(format!(
            "versão de schema {version} mais nova que a suportada ({CURRENT_SCHEMA_VERSION})"
        ));
    }

    while version < CURRENT_SCHEMA_VERSION {
        match version {
            1 => migrate_v1_to_v2(&mut val)?,
            2 => migrate_v2_to_v3(&mut val)?,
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

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::{tick, Terrain};

    #[test]
    fn carrega_e_migra_snapshot_legado_v1_do_repositorio() {
        let fixture = include_str!("../fixtures/match_v1.json");
        let mut rec = deserialize_and_migrate(fixture).unwrap();
        assert_eq!(rec.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(rec.tick_ms, 1000);
        assert_eq!(rec.id, "legacy-v1");
        assert_eq!(rec.state.tick, 15);
        assert_eq!(rec.state.provinces[&1].terrain, Terrain::Plains);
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
        let mv = army.movement.as_ref().unwrap();
        assert_eq!(mv.ticks_left, 3);
        assert_eq!(mv.ticks_total, 3);
    }

    #[test]
    fn recusa_snapshot_de_versao_futura_desconhecida() {
        let raw =
            r#"{"schema_version": 99, "id": "futuro", "name": "X", "state": {}, "tokens": {}}"#;
        let err = deserialize_and_migrate(raw).unwrap_err();
        assert!(err.contains("99"));
    }
}
