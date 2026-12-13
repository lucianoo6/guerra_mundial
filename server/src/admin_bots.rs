use crate::{check_admin, scenario_lineups::country_code, AppState};
use axum::{
    extract::{DefaultBodyLimit, State},
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use game_core::{bot::BotPolicy, PlayerId, Scenario, World};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Mutex};

mod training;

static SAVE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Metrics {
    matches: u32,
    wins: u32,
    draws: u32,
    losses: u32,
    mean_vp_margin: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u32,
    name: String,
    weights: BotPolicy,
    validation: Metrics,
}

impl Profile {
    fn is_valid(&self) -> bool {
        let m = &self.validation;
        self.version == 1
            && !self.name.trim().is_empty()
            && self.name.chars().count() <= 80
            && !self.name.chars().any(char::is_control)
            && self.weights.is_valid()
            && m.matches > 0
            && m.matches == m.wins.saturating_add(m.draws).saturating_add(m.losses)
            && m.mean_vp_margin.is_finite()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    scenario: String,
    country: String,
    profile: Profile,
}

#[derive(Serialize)]
pub(crate) struct BossCountry {
    pub scenario: String,
    pub country: String,
    pub name: String,
}

#[derive(Deserialize)]
struct Update {
    #[serde(deserialize_with = "Deserialize::deserialize")]
    binding: Option<Binding>,
}

fn settings_path() -> PathBuf {
    std::env::var_os("BOSS_PROFILE_PATH").map_or_else(
        || PathBuf::from("data/boss-profile.local.json"),
        PathBuf::from,
    )
}

fn load() -> Result<Option<Binding>, String> {
    match fs::read(settings_path()) {
        Ok(raw) => serde_json::from_slice::<Option<Binding>>(&raw)
            .map_err(|err| format!("Perfil de chefe inválido: {err}"))
            .and_then(|binding| {
                if binding.as_ref().is_none_or(|b| b.profile.is_valid()) {
                    Ok(binding)
                } else {
                    Err("Perfil de chefe incompatível.".into())
                }
            }),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("Falha ao ler perfil: {err}")),
    }
}

fn save(binding: &Option<Binding>) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(binding).map_err(|err| err.to_string())?;
    let _lock = SAVE_LOCK.lock().map_err(|_| "Perfil indisponível.")?;
    let path = settings_path();
    let temp = path.with_extension("tmp");
    let result = fs::write(&temp, data).and_then(|()| fs::rename(&temp, &path));
    if let Err(err) = result {
        let _ = fs::remove_file(temp);
        return Err(format!("Falha ao salvar perfil: {err}"));
    }
    Ok(())
}

pub(crate) fn policies(
    key: &str,
    world: &World,
    scenario: &Scenario,
) -> Result<BTreeMap<PlayerId, BotPolicy>, String> {
    let Some(binding) = load()?.filter(|binding| binding.scenario == key) else {
        return Ok(BTreeMap::new());
    };
    Ok(scenario
        .players
        .iter()
        .find(|player| country_code(world, player) == Some(binding.country.as_str()))
        .map(|player| BTreeMap::from([(player.id, binding.profile.weights)]))
        .unwrap_or_default())
}

type ApiError = (StatusCode, Json<serde_json::Value>);

fn error(status: StatusCode, message: impl Into<String>) -> ApiError {
    (status, Json(serde_json::json!({"error": message.into()})))
}

fn require_admin(headers: &HeaderMap, state: &AppState) -> Result<(), ApiError> {
    if check_admin(headers, state.admin_token.as_ref()) {
        Ok(())
    } else {
        Err(error(
            StatusCode::UNAUTHORIZED,
            "Acesso administrativo negado.",
        ))
    }
}

async fn get_binding(
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, ApiError> {
    require_admin(&headers, &state)?;
    let countries = state
        .matches
        .boss_countries()
        .map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err))?;
    let binding = load().map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err))?;
    Ok(Json(
        serde_json::json!({"countries": countries, "binding": binding}),
    ))
}

async fn put_binding(
    headers: HeaderMap,
    State(state): State<AppState>,
    Json(update): Json<Update>,
) -> Result<impl IntoResponse, ApiError> {
    require_admin(&headers, &state)?;
    if let Some(binding) = &update.binding {
        let countries = state
            .matches
            .boss_countries()
            .map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err))?;
        if !binding.profile.is_valid()
            || !countries
                .iter()
                .any(|c| c.scenario == binding.scenario && c.country == binding.country)
        {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "Perfil, cenário ou país inválido.",
            ));
        }
    }
    save(&update.binding).map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err))?;
    Ok(Json(update.binding))
}

async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../client/bots-admin.js"),
    )
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/admin/bots", get(get_binding).put(put_binding))
        .merge(training::routes())
        .layer(DefaultBodyLimit::max(32 * 1024))
        .route("/bots-admin.js", get(script))
}
