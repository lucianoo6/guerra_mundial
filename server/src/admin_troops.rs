//! Administração do catálogo de tropas e dos atributos de unidade (`/api/admin/troops*`, `/api/admin/units*`).

use super::*;

pub(crate) async fn admin_create_troop(
    headers: HeaderMap,
    State(s): State<AppState>,
    Json(req): Json<CreateTroop>,
) -> impl IntoResponse {
    if !check_admin(&headers, s.admin_token.as_ref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Acesso administrativo negado" })),
        )
            .into_response();
    }
    match s.troops.create(req) {
        Ok(troop) => {
            if let Some(kind) = troops::category_kind(&troop.category) {
                s.matches.upsert_unit_model(
                    troop.id.clone(),
                    troop.name.clone(),
                    kind,
                    troop.stats.clone(),
                );
            }
            tracing::info!(troop_id = %troop.id, "tropa visual registrada");
            (StatusCode::CREATED, Json(serde_json::json!(troop))).into_response()
        }
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": error })),
        )
            .into_response(),
    }
}

pub(crate) async fn admin_update_troop(
    headers: HeaderMap,
    Path(id): Path<String>,
    State(s): State<AppState>,
    Json(req): Json<UpdateTroop>,
) -> impl IntoResponse {
    if !check_admin(&headers, s.admin_token.as_ref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Acesso administrativo negado" })),
        )
            .into_response();
    }
    match s.troops.update(&id, req) {
        Ok(troop) => {
            if let Some(kind) = troops::category_kind(&troop.category) {
                s.matches.upsert_unit_model(
                    troop.id.clone(),
                    troop.name.clone(),
                    kind,
                    troop.stats.clone(),
                );
            }
            tracing::info!(troop_id = %troop.id, "tropa visual atualizada");
            (StatusCode::OK, Json(serde_json::json!(troop))).into_response()
        }
        Err(error) if error == "tropa não encontrada" => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": error })),
        )
            .into_response(),
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": error })),
        )
            .into_response(),
    }
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
pub(crate) enum TroopStatsUpdate {
    Special(troops::SpecialStats),
    Unit(Box<UnitStats>),
}

pub(crate) async fn admin_update_troop_stats(
    headers: HeaderMap,
    Path(id): Path<String>,
    State(s): State<AppState>,
    Json(update): Json<TroopStatsUpdate>,
) -> impl IntoResponse {
    if !check_admin(&headers, s.admin_token.as_ref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({"error":"Acesso administrativo negado"})),
        )
            .into_response();
    }
    let stats = match update {
        TroopStatsUpdate::Unit(stats) => *stats,
        TroopStatsUpdate::Special(stats) => {
            return match s.troops.update_special_stats(&id, stats) {
                Ok(troop) => {
                    s.matches.upsert_missile_stats(&id, stats);
                    (StatusCode::OK, Json(serde_json::json!(troop))).into_response()
                }
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({"error":error})),
                )
                    .into_response(),
            };
        }
    };
    if let Err(error) = validate_unit_stats(&stats) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error":error})),
        )
            .into_response();
    }
    match s.troops.update_stats(&id, stats) {
        Ok(troop) => {
            let Some(kind) = troops::category_kind(&troop.category) else {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({"error":"Categoria de tropa inválida"})),
                )
                    .into_response();
            };
            let saved_stats = troop.stats.clone().expect("estatísticas recém-salvas");
            s.matches.upsert_unit_definition(UnitDefinition {
                id: troop.id.clone(),
                name: troop.name.clone(),
                kind,
                stats: saved_stats,
            });
            (StatusCode::OK, Json(serde_json::json!(troop))).into_response()
        }
        Err(error) if error == "tropa não encontrada" => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error":error})),
        )
            .into_response(),
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error":error})),
        )
            .into_response(),
    }
}

pub(crate) const UNIT_KINDS: [&str; 7] = [
    "Infantry",
    "Mechanized",
    "Tank",
    "Artillery",
    "AntiAir",
    "Aircraft",
    "Navy",
];

pub(crate) fn validate_unit_stats(stats: &UnitStats) -> Result<(), String> {
    let resources = [&stats.cost, &stats.upkeep];
    if resources
        .iter()
        .any(|r| r.money < 0 || r.metal < 0 || r.oil < 0)
    {
        return Err("Custos e manutenção não podem ser negativos".into());
    }
    if stats.max_hp <= 0 || stats.max_hp > 100_000 {
        return Err("Vida máxima deve ficar entre 1 e 100000".into());
    }
    if !(0..=100_000).contains(&stats.attack) || !(0..=100_000).contains(&stats.defense) {
        return Err("Ataque e defesa devem ficar entre 0 e 100000".into());
    }
    if stats.build_ticks == 0 || stats.speed_km_per_hour == 0 {
        return Err("Tempo de produção e velocidade devem ser maiores que zero".into());
    }
    if stats.sea_speed_percent == 0 || stats.sea_speed_percent > 1_000 {
        return Err("Velocidade marítima deve ficar entre 1% e 1000%".into());
    }
    if stats.attack_range_km > 100_000
        || stats.radar_range_km > 100_000
        || stats.flight_range_km > 100_000
    {
        return Err("Alcances devem ficar entre 0 e 100000 km".into());
    }
    if stats.bonus_vs.values().any(|value| *value > 1_000) {
        return Err("Bônus contra unidades não pode ultrapassar 1000%".into());
    }
    Ok(())
}

pub(crate) async fn admin_get_unit_config(
    headers: HeaderMap,
    State(s): State<AppState>,
) -> impl IntoResponse {
    if !check_admin(&headers, s.admin_token.as_ref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({"error":"Acesso administrativo negado"})),
        )
            .into_response();
    }
    match std::fs::read_to_string("data/config.json")
        .map_err(|e| e.to_string())
        .and_then(|text| {
            serde_json::from_str::<serde_json::Value>(&text).map_err(|e| e.to_string())
        }) {
        Ok(config) => (
            StatusCode::OK,
            Json({
                let techs = std::fs::read_to_string("data/techs.json")
                    .ok()
                    .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                    .and_then(|value| value.get("techs").cloned())
                    .unwrap_or_default();
                serde_json::json!({
                    "units": config.get("units").cloned().unwrap_or_default(),
                    "techs": techs,
                    "applies_to": "new_matches"
                })
            }),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error":error})),
        )
            .into_response(),
    }
}

pub(crate) async fn admin_update_unit_config(
    headers: HeaderMap,
    Path(kind): Path<String>,
    State(s): State<AppState>,
    Json(mut stats): Json<UnitStats>,
) -> impl IntoResponse {
    if !check_admin(&headers, s.admin_token.as_ref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({"error":"Acesso administrativo negado"})),
        )
            .into_response();
    }
    if !UNIT_KINDS.contains(&kind.as_str()) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error":"Tipo de tropa inválido"})),
        )
            .into_response();
    }
    if kind != "Aircraft" {
        stats.flight_range_km = 0;
        stats.low_flight = false;
    }
    if let Err(error) = validate_unit_stats(&stats) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error":error})),
        )
            .into_response();
    }
    let _guard = s.unit_config_lock.lock().unwrap();
    let result = (|| -> Result<GameConfig, String> {
        let text = std::fs::read_to_string("data/config.json").map_err(|e| e.to_string())?;
        let mut raw: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let units = raw
            .get_mut("units")
            .and_then(|v| v.as_object_mut())
            .ok_or_else(|| "Campo units ausente em data/config.json".to_string())?;
        units.insert(
            kind.clone(),
            serde_json::to_value(&stats).map_err(|e| e.to_string())?,
        );
        let validated: GameConfig =
            serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
        let pretty = serde_json::to_string_pretty(&raw).map_err(|e| e.to_string())? + "\n";
        std::fs::write("data/config.json", pretty).map_err(|e| e.to_string())?;
        Ok(validated)
    })();
    match result {
        Ok(config) => {
            let config = match std::fs::read_to_string("data/techs.json") {
                Ok(text) => match serde_json::from_str::<TechTreeFile>(&text) {
                    Ok(tree) => config.with_tech_tree(tree),
                    Err(error) => {
                        return (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            Json(serde_json::json!({"error":error.to_string()})),
                        )
                            .into_response()
                    }
                },
                Err(_) => config,
            };
            let mut config = config;
            config.unit_definitions = s.troops.definitions(&config);
            s.matches.replace_config(config);
            tracing::info!(unit_kind = %kind, "configuração de tropa atualizada");
            (
                StatusCode::OK,
                Json(serde_json::json!({"kind":kind,"stats":stats,"applies_to":"new_matches"})),
            )
                .into_response()
        }
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error":error})),
        )
            .into_response(),
    }
}
