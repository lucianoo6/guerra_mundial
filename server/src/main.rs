mod accounts;
mod client_page;
mod crypto;
mod matches;
mod metrics;
mod migrations;
mod props;
mod ratelimit;
mod storage;
mod troops;
mod vp_history;

use accounts::AccountStore;
use axum::{
    body::Bytes,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        DefaultBodyLimit, Path, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse},
    routing::{get, post, put},
    Json, Router,
};
use game_core::{
    Command, GameConfig, PlayerId, Scenario, StateDelta, TechTreeFile, UnitDefinition, UnitStats,
    World,
};
use matches::{MatchEvent, MatchManager, MatchRoom, PlayerSession};
use metrics::Metrics;
use ratelimit::RateLimiter;
use serde::Deserialize;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use storage::{FileStorage, PostgresStorage, Storage};
use tokio::sync::{broadcast, watch};
use troops::{CreateTroop, ImageVariant, TroopStore, UpdateTroop};

const MAX_WS_PAYLOAD_BYTES: usize = 4096;
const MAX_HTTP_BODY_BYTES: usize = 64 * 1024;
const MAX_TROOP_UPLOAD_BYTES: usize = 48 * 1024 * 1024;

#[derive(Clone)]
struct AppState {
    matches: Arc<MatchManager>,
    storage: Arc<dyn Storage>,
    accounts: Arc<AccountStore>,
    metrics: Arc<Metrics>,
    admin_token: Option<Arc<String>>,
    geojson: Bytes,
    countries_geojson: Bytes,
    /// Traçados marítimos (`tools/sea_routes.py`); `{}` quando o arquivo não existe.
    sea_routes: Bytes,
    world_graph: Bytes,
    troops: Arc<TroopStore>,
    unit_config_lock: Arc<Mutex<()>>,
    auth_limiter: Arc<Mutex<RateLimiter>>,
    match_create_limiter: Arc<Mutex<RateLimiter>>,
    shutdown_rx: watch::Receiver<bool>,
}

struct ConnectionGuard(Arc<Metrics>);

impl ConnectionGuard {
    fn new(m: Arc<Metrics>) -> Self {
        m.inc_connected();
        Self(m)
    }
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.0.dec_connected();
    }
}

struct WsPresenceGuard {
    room: Arc<MatchRoom>,
    player_id: PlayerId,
}

impl WsPresenceGuard {
    fn new(room: Arc<MatchRoom>, player_id: PlayerId) -> Self {
        room.on_ws_connect(player_id);
        Self { room, player_id }
    }
}

impl Drop for WsPresenceGuard {
    fn drop(&mut self) {
        self.room.on_ws_disconnect(self.player_id);
    }
}

fn read_text(path: &str) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|_| panic!("não achei {path}. Rode primeiro: python3 tools/build_world.py"))
}

fn read_json<T: serde::de::DeserializeOwned>(path: &str) -> T {
    serde_json::from_str(&read_text(path)).unwrap_or_else(|e| panic!("{path} inválido: {e}"))
}

fn load_config(config_path: &str, techs_path: &str) -> GameConfig {
    let cfg = match std::fs::read_to_string(config_path) {
        Ok(text) => {
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("{config_path} inválido: {e}"))
        }
        Err(_) => GameConfig::default(),
    };
    match std::fs::read_to_string(techs_path) {
        Ok(text) => {
            let tree: TechTreeFile = serde_json::from_str(&text)
                .unwrap_or_else(|e| panic!("{techs_path} inválido: {e}"));
            cfg.with_tech_tree(tree)
        }
        Err(_) => cfg,
    }
}

async fn flush_all(
    matches: &MatchManager,
    accounts: &AccountStore,
    storage: &dyn Storage,
    metrics: &Metrics,
) {
    for rec in matches.all_records() {
        match storage.save_match(&rec).await {
            Ok(bytes) => metrics.record_snapshot_bytes(bytes),
            Err(e) => tracing::error!(match_id = %rec.id, error = %e, "erro ao salvar snapshot"),
        }
    }
    if let Ok(json) = accounts.to_json() {
        if let Err(e) = storage.save_accounts_json(&json).await {
            tracing::error!(error = %e, "erro ao salvar contas");
        }
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("sinal de desligamento recebido; salvando partidas antes de encerrar");
}

#[tokio::main]
async fn main() {
    metrics::init_logging();

    let saves_dir = std::env::var("SAVES_DIR").unwrap_or_else(|_| "data/saves".to_string());
    let storage: Arc<dyn Storage> = match std::env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => {
            Arc::new(PostgresStorage::from_url(&url).expect("DATABASE_URL inválido"))
        }
        _ => Arc::new(FileStorage::new(saves_dir)),
    };
    storage
        .init()
        .await
        .expect("falha ao inicializar persistência");

    let metrics_collector = Arc::new(Metrics::new());

    let accounts = match storage.load_accounts_json().await {
        Ok(Some(json)) => Arc::new(AccountStore::from_json(&json).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "falha ao carregar contas; iniciando vazio");
            AccountStore::new()
        })),
        _ => Arc::new(AccountStore::new()),
    };

    let world: World = read_json("data/world.json");
    let expected_provinces = world.provinces.len();
    let sea_zones: std::collections::BTreeSet<_> = world
        .provinces
        .iter()
        .filter(|province| province.is_sea)
        .map(|province| province.id)
        .collect();
    let world_graph_map: std::collections::BTreeMap<u32, Vec<u32>> = world
        .provinces
        .iter()
        .map(|p| {
            (
                p.id,
                p.neighbors
                    .iter()
                    .filter(|neighbor| {
                        !neighbor.uses_sea_without_zone(p.is_sea, sea_zones.contains(&neighbor.id))
                    })
                    .map(|n| n.id)
                    .collect(),
            )
        })
        .collect();
    let world_graph = Bytes::from(
        serde_json::to_vec(&world_graph_map).expect("falha ao serializar grafo do mundo"),
    );
    let scenario: Scenario = read_json("data/scenario.json");
    let troops_dir = std::env::var("TROOPS_DIR").unwrap_or_else(|_| "troops".to_string());
    let troops = Arc::new(TroopStore::load(troops_dir).expect("falha ao carregar tropas"));
    let mut config: GameConfig = load_config("data/config.json", "data/techs.json");
    config.unit_definitions = troops.definitions(&config);
    let world_geojson = read_text("data/world.geojson");
    let geo: serde_json::Value = serde_json::from_str(&world_geojson).expect("GeoJSON inválido");
    if let Some(features) = geo["features"].as_array() {
        config.air_centers = features
            .iter()
            .filter_map(|feature| {
                let p = &feature["properties"];
                Some((
                    u32::try_from(p["id"].as_u64()?).ok()?,
                    [
                        (p["cx"].as_f64()? * 1_000_000.0).round() as i32,
                        (p["cy"].as_f64()? * 1_000_000.0).round() as i32,
                    ],
                ))
            })
            .collect();
    }
    let current_unit_definitions = config.unit_definitions.clone();
    let current_air_refuel_ticks = config.air_refuel_ticks;
    let mut mgr_builder = MatchManager::new(
        world,
        scenario,
        config,
        Duration::from_secs(1),
        Some(Arc::clone(&accounts)),
        Some(Arc::clone(&metrics_collector)),
    );
    if let Ok(raw_world_sc) = std::fs::read_to_string("data/scenario_world.json") {
        match serde_json::from_str::<Scenario>(&raw_world_sc) {
            Ok(sc50) => {
                tracing::info!(
                    nations = sc50.players.len(),
                    "cenário mundial carregado (world_50)"
                );
                mgr_builder = mgr_builder.with_scenario("world_50", sc50);
            }
            Err(e) => {
                tracing::warn!(error = %e, "falha ao interpretar data/scenario_world.json");
            }
        }
    }
    let manager = Arc::new(mgr_builder);

    match storage.load_matches().await {
        Ok(saved) => {
            let mut restored = 0usize;
            for mut rec in saved {
                if rec.state.provinces.len() != expected_provinces {
                    tracing::warn!(
                        match_id = %rec.id,
                        saved_provinces = rec.state.provinces.len(),
                        expected_provinces = expected_provinces,
                        "snapshot ignorado por pertencer a outro mapa"
                    );
                    continue;
                }
                // Modelos do painel são dados de configuração, não progresso da
                // campanha. Atualiza saves existentes para que ajustes de
                // velocidade e balanceamento também alcancem partidas restauradas.
                rec.state.config.unit_definitions = current_unit_definitions.clone();
                rec.state.config.air_refuel_ticks = current_air_refuel_ticks;
                manager.load_record(rec, true);
                restored += 1;
            }
            if restored > 0 {
                tracing::info!(
                    count = restored,
                    backend = storage.backend_name(),
                    "partidas restauradas com sucesso"
                );
            } else {
                tracing::info!(
                    backend = storage.backend_name(),
                    "nenhuma partida restaurada; aguardando criação pelo lobby"
                );
            }
        }
        Err(e) => panic!("falha ao carregar partidas salvas: {e}"),
    }

    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    // Snapshot periódico a cada 5 segundos (partidas + contas/ranking), encerrado no shutdown.
    let flush_handle = {
        let mgr = Arc::clone(&manager);
        let st = Arc::clone(&storage);
        let acc = Arc::clone(&accounts);
        let met = Arc::clone(&metrics_collector);
        let mut srx = shutdown_rx.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval_at(
                tokio::time::Instant::now() + Duration::from_secs(5),
                Duration::from_secs(5),
            );
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    _ = interval.tick() => {
                        flush_all(&mgr, &acc, st.as_ref(), &met).await;
                    }
                    _ = srx.changed() => {
                        if *srx.borrow() {
                            break;
                        }
                    }
                }
            }
        })
    };

    let admin_token = std::env::var("ADMIN_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| s.len() >= 16)
        .map(Arc::new);
    if admin_token.is_none() {
        tracing::warn!("ADMIN_TOKEN ausente; painel administrativo local sem autenticação");
    }
    let countries_geojson = std::fs::read_to_string("data/countries.geojson")
        .unwrap_or_else(|_| r#"{"type":"FeatureCollection","features":[]}"#.to_string());
    let sea_routes = std::fs::read_to_string("data/sea-routes.json").unwrap_or_else(|_| {
        tracing::warn!("data/sea-routes.json ausente; navios usarão linhas retas");
        "{}".to_string()
    });

    let state = AppState {
        matches: Arc::clone(&manager),
        storage: Arc::clone(&storage),
        accounts: Arc::clone(&accounts),
        metrics: Arc::clone(&metrics_collector),
        admin_token,
        geojson: Bytes::from(world_geojson),
        countries_geojson: Bytes::from(countries_geojson),
        sea_routes: Bytes::from(sea_routes),
        world_graph,
        troops,
        unit_config_lock: Arc::new(Mutex::new(())),
        auth_limiter: Arc::new(Mutex::new(RateLimiter::new(15.0, 2.0))),
        match_create_limiter: Arc::new(Mutex::new(RateLimiter::new(10.0, 1.0))),
        shutdown_rx: shutdown_rx.clone(),
    };

    let app = build_router(state);
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".to_string());
    let bind_addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&bind_addr).await.unwrap();
    tracing::info!(
        addr = %bind_addr,
        storage = storage.backend_name(),
        "servidor iniciado"
    );

    let shutdown_tx_sig = shutdown_tx.clone();
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            let _ = shutdown_tx_sig.send(true);
        })
        .await
        .unwrap();

    // Desligamento gracioso: encerra flush periódico, para loops e garante persistência final.
    let _ = shutdown_tx.send(true);
    let _ = flush_handle.await;
    manager.stop_all();
    flush_all(&manager, &accounts, storage.as_ref(), &metrics_collector).await;
    tracing::info!("desligamento gracioso concluído");
}

fn build_router(state: AppState) -> Router {
    let troop_upload_routes = Router::new()
        .route("/api/admin/troops", post(admin_create_troop))
        .route("/api/admin/troops/:id", put(admin_update_troop))
        .route("/api/admin/troops/:id/stats", put(admin_update_troop_stats))
        .route("/api/admin/unit-config", get(admin_get_unit_config))
        .route(
            "/api/admin/unit-config/:kind",
            put(admin_update_unit_config),
        )
        .layer(DefaultBodyLimit::max(MAX_TROOP_UPLOAD_BYTES));

    Router::new()
        .route("/", get(index))
        .route("/health", get(health))
        .route("/metrics", get(prometheus_metrics))
        .route("/world.geojson", get(geojson))
        .route("/countries.geojson", get(countries_geojson))
        .route("/sea-routes.json", get(sea_routes))
        .route("/land-routes.json", get(land_routes))
        .route("/world-graph.json", get(world_graph))
        .route("/assets/flags/flags.css", get(flags_css))
        .route("/assets/flags/flags.png", get(flags_png))
        .route("/assets/props/:name", get(prop_image_handler))
        .route("/troops-admin", get(troops_admin))
        .route("/troops-config.js", get(troops_config_js))
        .route("/starting-units.js", get(starting_units_js))
        .route("/country-codes.js", get(country_codes_js))
        .route("/api/admin/starting-units", get(admin_get_starting_units))
        .route(
            "/api/admin/starting-units/:player",
            put(admin_put_starting_units),
        )
        .route("/troop-scale.js", get(troop_scale_js))
        .route("/troops/:id/:direction", get(troop_image))
        .route("/api/troops", get(list_troops))
        .route("/api/auth/register", post(auth_register))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/logout", post(auth_logout))
        .route("/api/auth/me", get(auth_me))
        .route("/api/ranking", get(get_ranking))
        .route("/api/profile/:username", get(get_profile))
        .route("/api/matches", get(list_matches).post(create_match))
        .route("/api/matches/:id/join", post(join_match))
        .route("/api/matches/:id/replay", get(export_replay))
        .route("/api/matches/:id/vp_history", get(get_vp_history))
        .route("/api/admin/stats", get(admin_stats))
        .route("/api/admin/matches/:id/stop", post(admin_stop_match))
        .route("/ws", get(ws_handler))
        .layer(DefaultBodyLimit::max(MAX_HTTP_BODY_BYTES))
        .merge(troop_upload_routes)
        .with_state(state)
}

async fn index(headers: HeaderMap) -> impl IntoResponse {
    static ETAG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    static GZ: std::sync::OnceLock<Bytes> = std::sync::OnceLock::new();
    let raw = Bytes::from_static(client_page::index_html().as_bytes());
    let etag = content_etag(&ETAG, &raw);
    revalidated_asset_gz(&headers, etag, "text/html; charset=utf-8", raw, &GZ)
}

async fn troops_admin() -> Html<&'static str> {
    Html(include_str!("../../client/troops-admin.html"))
}

async fn troop_scale_js() -> ([(header::HeaderName, &'static str); 1], &'static str) {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../client/js/00-troop-scale.js"),
    )
}

async fn troops_config_js() -> ([(header::HeaderName, &'static str); 1], &'static str) {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../client/troops-config.js"),
    )
}

async fn country_codes_js() -> ([(header::HeaderName, &'static str); 1], &'static str) {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../client/js/00-country-codes.js"),
    )
}

async fn starting_units_js() -> ([(header::HeaderName, &'static str); 1], &'static str) {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../../client/starting-units.js"),
    )
}

async fn admin_get_starting_units(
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
    match s.matches.world_starting_units() {
        Ok(countries) => Json(countries).into_response(),
        Err(error) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error":error})),
        )
            .into_response(),
    }
}

async fn admin_put_starting_units(
    headers: HeaderMap,
    State(s): State<AppState>,
    Path(player): Path<PlayerId>,
    Json(update): Json<matches::StartingUnitsUpdate>,
) -> impl IntoResponse {
    if !check_admin(&headers, s.admin_token.as_ref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({"error":"Acesso administrativo negado"})),
        )
            .into_response();
    }
    let result = tokio::task::spawn_blocking(move || {
        s.matches.update_world_starting_units(
            player,
            update,
            std::path::Path::new("data/scenario_world.json"),
        )
    })
    .await;
    match result {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(error)) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error":error})),
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error":"Falha ao salvar as forças iniciais"})),
        )
            .into_response(),
    }
}

async fn list_troops(State(s): State<AppState>) -> impl IntoResponse {
    Json(s.troops.list())
}

#[derive(Deserialize, Default)]
struct TroopImageQuery {
    size: Option<u32>,
    mask: Option<u8>,
    height: Option<u8>,
}

async fn troop_image(
    Path((id, direction)): Path<(String, String)>,
    Query(q): Query<TroopImageQuery>,
    State(s): State<AppState>,
) -> impl IntoResponse {
    let variant = ImageVariant {
        small: q.size.is_some_and(|px| px <= 128),
        mask: q.mask == Some(1),
    };
    match s.troops.image(&id, &direction, variant) {
        Ok((bytes, mime)) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, mime),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                (header::CACHE_CONTROL, "public, max-age=3600"),
            ],
            bytes,
        )
            .into_response(),
        Err(error) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": error })),
        )
            .into_response(),
    }
}

async fn health(State(s): State<AppState>) -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "ok",
            "storage": s.storage.backend_name(),
            "uptime_secs": s.metrics.uptime_secs(),
            "active_matches": s.matches.count(),
            "connected_players": s.metrics.connected_players(),
        })),
    )
}

async fn prometheus_metrics(State(s): State<AppState>) -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        s.metrics.render_prometheus(s.matches.count()),
    )
}

/// ETag forte (sha-256 truncado) do conteúdo; calculado uma vez por recurso.
fn content_etag(cell: &'static std::sync::OnceLock<String>, body: &[u8]) -> &'static str {
    cell.get_or_init(|| {
        let digest = crypto::sha256(body);
        let hex: String = digest[..12].iter().map(|b| format!("{b:02x}")).collect();
        format!("\"{hex}\"")
    })
}

fn gzip_bytes(raw: &[u8]) -> Bytes {
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;
    let mut enc = GzEncoder::new(Vec::with_capacity(raw.len() / 4), Compression::fast());
    let _ = enc.write_all(raw);
    Bytes::from(enc.finish().unwrap_or_else(|_| raw.to_vec()))
}

fn accepts_gzip(req: &HeaderMap) -> bool {
    req.get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',').any(|enc| {
                enc.trim()
                    .split(';')
                    .next()
                    .is_some_and(|k| k.eq_ignore_ascii_case("gzip"))
            })
        })
}

/// Dados do mapa/HTML: o navegador sempre revalida (ETag) e recebe 304 quando nada mudou;
/// quando aceita gzip, entrega payload pré-comprimido uma única vez em memória (~80% menor).
fn revalidated_asset_gz(
    req: &HeaderMap,
    etag: &'static str,
    content_type: &'static str,
    body: Bytes,
    gz_cell: &'static std::sync::OnceLock<Bytes>,
) -> axum::response::Response {
    let matches = req
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .any(|tag| tag.trim() == etag || tag.trim() == "*")
        });
    if matches {
        return (
            StatusCode::NOT_MODIFIED,
            [
                (header::CONTENT_TYPE, content_type),
                (header::CACHE_CONTROL, "no-cache"),
                (header::ETAG, etag),
                (header::VARY, "Accept-Encoding"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
        )
            .into_response();
    }
    if accepts_gzip(req) {
        let gz = gz_cell.get_or_init(|| gzip_bytes(&body)).clone();
        (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, content_type),
                (header::CONTENT_ENCODING, "gzip"),
                (header::CACHE_CONTROL, "no-cache"),
                (header::ETAG, etag),
                (header::VARY, "Accept-Encoding"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            gz,
        )
            .into_response()
    } else {
        (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, content_type),
                (header::CACHE_CONTROL, "no-cache"),
                (header::ETAG, etag),
                (header::VARY, "Accept-Encoding"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            body,
        )
            .into_response()
    }
}

async fn geojson(headers: HeaderMap, State(s): State<AppState>) -> impl IntoResponse {
    static ETAG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    static GZ: std::sync::OnceLock<Bytes> = std::sync::OnceLock::new();
    let etag = content_etag(&ETAG, &s.geojson);
    revalidated_asset_gz(
        &headers,
        etag,
        "application/geo+json",
        s.geojson.clone(),
        &GZ,
    )
}

async fn world_graph(headers: HeaderMap, State(s): State<AppState>) -> impl IntoResponse {
    static ETAG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    static GZ: std::sync::OnceLock<Bytes> = std::sync::OnceLock::new();
    let etag = content_etag(&ETAG, &s.world_graph);
    revalidated_asset_gz(
        &headers,
        etag,
        "application/json",
        s.world_graph.clone(),
        &GZ,
    )
}

async fn countries_geojson(headers: HeaderMap, State(s): State<AppState>) -> impl IntoResponse {
    static ETAG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    static GZ: std::sync::OnceLock<Bytes> = std::sync::OnceLock::new();
    let etag = content_etag(&ETAG, &s.countries_geojson);
    revalidated_asset_gz(
        &headers,
        etag,
        "application/geo+json",
        s.countries_geojson.clone(),
        &GZ,
    )
}

async fn land_routes() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "application/json")], include_str!("../../data/land-routes.json"))
}

async fn sea_routes(headers: HeaderMap, State(s): State<AppState>) -> impl IntoResponse {
    static ETAG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    static GZ: std::sync::OnceLock<Bytes> = std::sync::OnceLock::new();
    let etag = content_etag(&ETAG, &s.sea_routes);
    revalidated_asset_gz(
        &headers,
        etag,
        "application/json",
        s.sea_routes.clone(),
        &GZ,
    )
}

async fn flags_css() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        include_str!("../../client/assets/flags/flags.css"),
    )
}

/// Sprite de construção embutido (`?size=128` para a versão reduzida, `?mask=1` para a máscara, `?height=1` para o mapa de altura 3D).
async fn prop_image_handler(
    Path(name): Path<String>,
    Query(q): Query<TroopImageQuery>,
) -> impl IntoResponse {
    let small = q.size.is_some_and(|px| px <= 128);
    let mask = q.mask == Some(1);
    let height = q.height == Some(1);
    match props::prop_image(&name, small, mask, height) {
        Some(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            bytes,
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "construção não encontrada" })),
        )
            .into_response(),
    }
}

async fn flags_png() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        include_bytes!("../../client/assets/flags/flags.png").as_slice(),
    )
}

// ---------- Contas, Perfil e Ranking ----------

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[derive(Deserialize)]
struct AuthReq {
    username: String,
    password: String,
}

async fn auth_register(State(s): State<AppState>, Json(req): Json<AuthReq>) -> impl IntoResponse {
    if !s
        .auth_limiter
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .allow()
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({ "error": "Muitas tentativas. Aguarde alguns segundos." })),
        )
            .into_response();
    }
    let accounts = Arc::clone(&s.accounts);
    let username = req.username;
    let password = req.password;
    let res = tokio::task::spawn_blocking(move || accounts.register(&username, &password))
        .await
        .unwrap_or_else(|_| Err("Erro interno de autenticação".into()));
    match res {
        Ok(resp) => {
            if let Ok(json) = s.accounts.to_json() {
                let _ = s.storage.save_accounts_json(&json).await;
            }
            tracing::info!(username = %resp.profile.username, "conta registrada");
            (StatusCode::CREATED, Json(serde_json::json!(resp))).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

async fn auth_login(State(s): State<AppState>, Json(req): Json<AuthReq>) -> impl IntoResponse {
    if !s
        .auth_limiter
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .allow()
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({ "error": "Muitas tentativas. Aguarde alguns segundos." })),
        )
            .into_response();
    }
    let accounts = Arc::clone(&s.accounts);
    let username = req.username.clone();
    let password = req.password;
    let res = tokio::task::spawn_blocking(move || accounts.login(&username, &password))
        .await
        .unwrap_or_else(|_| Err("Erro interno de autenticação".into()));
    match res {
        Ok(resp) => {
            if let Ok(json) = s.accounts.to_json() {
                let _ = s.storage.save_accounts_json(&json).await;
            }
            tracing::info!(username = %resp.profile.username, "login efetuado");
            (StatusCode::OK, Json(serde_json::json!(resp))).into_response()
        }
        Err(e) => {
            tracing::warn!(username = %req.username, "falha de login");
            (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response()
        }
    }
}

async fn auth_logout(headers: HeaderMap, State(s): State<AppState>) -> impl IntoResponse {
    if let Some(tok) = bearer_token(&headers) {
        if s.accounts.logout(&tok) {
            if let Ok(json) = s.accounts.to_json() {
                let _ = s.storage.save_accounts_json(&json).await;
            }
        }
    }
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

async fn auth_me(headers: HeaderMap, State(s): State<AppState>) -> impl IntoResponse {
    let Some(tok) = bearer_token(&headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Token ausente" })),
        )
            .into_response();
    };
    match s.accounts.authenticate(&tok) {
        Some(profile) => (StatusCode::OK, Json(serde_json::json!(profile))).into_response(),
        None => (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sessão inválida" })),
        )
            .into_response(),
    }
}

async fn get_ranking(State(s): State<AppState>) -> impl IntoResponse {
    Json(s.accounts.ranking(50))
}

async fn get_profile(Path(username): Path<String>, State(s): State<AppState>) -> impl IntoResponse {
    match s.accounts.profile(&username) {
        Some(p) => (StatusCode::OK, Json(serde_json::json!(p))).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Perfil não encontrado" })),
        )
            .into_response(),
    }
}

// ---------- Administração ----------

fn check_admin(headers: &HeaderMap, expected: Option<&Arc<String>>) -> bool {
    let Some(exp) = expected else {
        return true;
    };
    if exp.is_empty() {
        return false;
    }
    headers
        .get("x-admin-token")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|got| crypto::constant_time_eq(got.as_bytes(), exp.as_bytes()))
}

async fn admin_stats(headers: HeaderMap, State(s): State<AppState>) -> impl IntoResponse {
    if !check_admin(&headers, s.admin_token.as_ref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Acesso administrativo negado" })),
        )
            .into_response();
    }
    let matches = s.matches.list();
    let (avg_ms, p95_ms, max_ms) = s.metrics.tick_stats_ms();
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "storage": s.storage.backend_name(),
            "accounts_total": s.accounts.count(),
            "matches_total": matches.len(),
            "connected_players": s.metrics.connected_players(),
            "tick_ms": { "avg": avg_ms, "p95": p95_ms, "max": max_ms },
            "slow_ticks": s.metrics.slow_ticks_total(),
            "matches": matches,
        })),
    )
        .into_response()
}

async fn admin_create_troop(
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

async fn admin_update_troop(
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

async fn admin_update_troop_stats(
    headers: HeaderMap,
    Path(id): Path<String>,
    State(s): State<AppState>,
    Json(stats): Json<UnitStats>,
) -> impl IntoResponse {
    if !check_admin(&headers, s.admin_token.as_ref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({"error":"Acesso administrativo negado"})),
        )
            .into_response();
    }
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

const UNIT_KINDS: [&str; 7] = [
    "Infantry",
    "Mechanized",
    "Tank",
    "Artillery",
    "AntiAir",
    "Aircraft",
    "Navy",
];

fn validate_unit_stats(stats: &UnitStats) -> Result<(), String> {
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

async fn admin_get_unit_config(headers: HeaderMap, State(s): State<AppState>) -> impl IntoResponse {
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

async fn admin_update_unit_config(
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

async fn admin_stop_match(
    headers: HeaderMap,
    Path(id): Path<String>,
    State(s): State<AppState>,
) -> impl IntoResponse {
    if !check_admin(&headers, s.admin_token.as_ref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Acesso administrativo negado" })),
        )
            .into_response();
    }
    if s.matches.remove(&id) {
        let _ = s.storage.delete_match(&id).await;
        tracing::info!(match_id = %id, "partida encerrada pelo administrador");
        (StatusCode::OK, Json(serde_json::json!({ "stopped": id }))).into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Partida não encontrada" })),
        )
            .into_response()
    }
}

// ---------- Partidas e Replay ----------

async fn list_matches(State(s): State<AppState>) -> impl IntoResponse {
    Json(s.matches.list())
}

#[derive(Deserialize)]
struct CreateMatchReq {
    name: Option<String>,
    speed: Option<u32>,
    scenario: Option<String>,
    fill_bots: Option<bool>,
}

async fn create_match(
    State(s): State<AppState>,
    Json(req): Json<CreateMatchReq>,
) -> impl IntoResponse {
    if !s
        .match_create_limiter
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .allow()
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({ "error": "Muitas salas criadas recentemente. Aguarde." })),
        )
            .into_response();
    }
    let created = s.matches.create_match_full(
        None,
        req.name,
        req.speed,
        req.scenario.as_deref(),
        req.fill_bots.unwrap_or(false),
        true,
    );
    match created {
        Ok(room) => {
            if let Ok(bytes) = s.storage.save_match(&room.to_record()).await {
                s.metrics.record_snapshot_bytes(bytes);
            }
            tracing::info!(
                match_id = %room.id,
                name = %room.name,
                scenario = %room.scenario,
                tick_ms = room.tick_ms(),
                "partida criada"
            );
            (StatusCode::CREATED, Json(serde_json::json!(room.summary()))).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct JoinMatchReq {
    player_id: Option<PlayerId>,
    token: Option<String>,
}

async fn join_match(
    headers: HeaderMap,
    Path(id): Path<String>,
    State(s): State<AppState>,
    Json(req): Json<JoinMatchReq>,
) -> impl IntoResponse {
    let Some(room) = s.matches.get(&id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Partida não encontrada" })),
        )
            .into_response();
    };
    let account_name = bearer_token(&headers)
        .and_then(|t| s.accounts.authenticate(&t))
        .map(|p| p.username);

    match room.join(req.player_id, account_name, req.token.as_deref()) {
        Ok(resp) => {
            if let Ok(bytes) = s.storage.save_match(&room.to_record()).await {
                s.metrics.record_snapshot_bytes(bytes);
            }
            tracing::info!(match_id = %id, player_id = resp.player_id, "jogador entrou na partida");
            (StatusCode::OK, Json(serde_json::json!(resp))).into_response()
        }
        Err(e) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

async fn export_replay(
    headers: HeaderMap,
    Path(id): Path<String>,
    State(s): State<AppState>,
) -> impl IntoResponse {
    let Some(room) = s.matches.get(&id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Partida não encontrada" })),
        )
            .into_response();
    };
    // Protege Fog of War: só libera replay após a partida terminar (ou para admin autenticado).
    if !room.is_finished() && !check_admin(&headers, s.admin_token.as_ref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Replay disponível apenas após o término da partida" })),
        )
            .into_response();
    }
    (StatusCode::OK, Json(room.export_replay())).into_response()
}

/// Série de VP por nação (S8). Pública como `GET /api/matches`: VP não é informação sob névoa.
async fn get_vp_history(Path(id): Path<String>, State(s): State<AppState>) -> impl IntoResponse {
    match s.matches.get(&id) {
        Some(room) => (StatusCode::OK, Json(room.vp_history_response())).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Partida não encontrada" })),
        )
            .into_response(),
    }
}

// ---------- WebSocket autenticado com Fog of War, Deltas, Chat e Rate Limiting ----------

#[derive(Deserialize)]
struct WsQuery {
    #[serde(rename = "match")]
    match_id: String,
    token: String,
}

#[derive(Deserialize)]
struct SetSpeedInput {
    speed: u32,
    #[serde(default)]
    paused: bool,
}

#[derive(Deserialize)]
struct ChatInput {
    channel: String,
    text: String,
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    Query(q): Query<WsQuery>,
    State(s): State<AppState>,
) -> impl IntoResponse {
    let Some(room) = s.matches.get(&q.match_id) else {
        return (StatusCode::NOT_FOUND, "Partida não encontrada").into_response();
    };
    let Some(session) = room.authenticate(&q.token) else {
        tracing::warn!(match_id = %q.match_id, "autenticação WebSocket rejeitada");
        return (StatusCode::UNAUTHORIZED, "Token inválido").into_response();
    };
    let metrics = Arc::clone(&s.metrics);
    let shutdown_rx = s.shutdown_rx.clone();
    ws.max_message_size(MAX_WS_PAYLOAD_BYTES)
        .max_frame_size(MAX_WS_PAYLOAD_BYTES)
        .on_upgrade(move |socket| {
            handle_socket(socket, room, q.token, session, metrics, shutdown_rx)
        })
        .into_response()
}

async fn handle_socket(
    mut socket: WebSocket,
    room: Arc<MatchRoom>,
    token: String,
    session: PlayerSession,
    metrics: Arc<Metrics>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let _conn_guard = ConnectionGuard::new(Arc::clone(&metrics));
    let _presence_guard = WsPresenceGuard::new(Arc::clone(&room), session.player_id);
    let mut rx = room.tx.subscribe();
    let mut limiter = RateLimiter::new(20.0, 10.0);

    let mut last_view = {
        let g = room.state.lock().unwrap_or_else(|e| e.into_inner());
        g.visible_for(session.player_id)
    };
    let initial = serde_json::json!({
        "type": "Snapshot",
        "tick_ms": room.tick_ms(),
        "paused": room.is_paused(),
        "state": &last_view,
    })
    .to_string();
    if socket.send(Message::Text(initial)).await.is_err() {
        return;
    }

    // Limite de taxa de deltas por cliente WS (~12,5 Hz máx.): em 1x–10x envia na hora;
    // em 100x/1000x agrupa múltiplos ticks sem recalcular `visible_for` acima da taxa de tela.
    const WS_MIN_DELTA_INTERVAL: Duration = Duration::from_millis(80);
    let mut last_delta_sent = tokio::time::Instant::now() - WS_MIN_DELTA_INTERVAL;
    let mut delta_pending = false;

    loop {
        let flush_deadline = if delta_pending {
            Some(last_delta_sent + WS_MIN_DELTA_INTERVAL)
        } else {
            None
        };
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
            }
            _ = async {
                if let Some(deadline) = flush_deadline {
                    tokio::time::sleep_until(deadline).await;
                } else {
                    std::future::pending::<()>().await;
                }
            }, if delta_pending => {
                delta_pending = false;
                last_delta_sent = tokio::time::Instant::now();
                let next_view = {
                    let g = room.state.lock().unwrap();
                    g.visible_for(session.player_id)
                };
                let delta = StateDelta::diff(&last_view, &next_view);
                last_view = next_view;
                let payload = serde_json::json!({
                    "type": "Delta",
                    "delta": delta,
                }).to_string();
                if socket.send(Message::Text(payload)).await.is_err() {
                    break;
                }
            }
            ev = rx.recv() => match ev {
                Ok(MatchEvent::Tick) => {
                    if last_delta_sent.elapsed() >= WS_MIN_DELTA_INTERVAL {
                        delta_pending = false;
                        last_delta_sent = tokio::time::Instant::now();
                        let next_view = {
                            let g = room.state.lock().unwrap();
                            g.visible_for(session.player_id)
                        };
                        let delta = StateDelta::diff(&last_view, &next_view);
                        last_view = next_view;
                        let payload = serde_json::json!({
                            "type": "Delta",
                            "delta": delta,
                        }).to_string();
                        if socket.send(Message::Text(payload)).await.is_err() {
                            break;
                        }
                    } else {
                        delta_pending = true;
                    }
                }
                Ok(MatchEvent::Chat(chat)) => {
                    let allowed = if chat.channel == "allies" {
                        let g = room.state.lock().unwrap();
                        g.are_allied(chat.from_player, session.player_id)
                    } else {
                        true
                    };
                    if allowed {
                        let payload = serde_json::json!({
                            "type": "Chat",
                            "message": chat,
                        }).to_string();
                        if socket.send(Message::Text(payload)).await.is_err() {
                            break;
                        }
                    }
                }
                Ok(MatchEvent::Speed(sp)) => {
                    let payload = serde_json::json!({
                        "type": "Speed",
                        "speed": sp,
                    }).to_string();
                    if socket.send(Message::Text(payload)).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    last_view = {
                        let g = room.state.lock().unwrap();
                        g.visible_for(session.player_id)
                    };
                    let payload = serde_json::json!({
                        "type": "Snapshot",
                        "tick_ms": room.tick_ms(),
                        "paused": room.is_paused(),
                        "state": &last_view,
                    }).to_string();
                    if socket.send(Message::Text(payload)).await.is_err() {
                        break;
                    }
                }
                Err(_) => break,
            },
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(text))) => {
                    if text.len() > MAX_WS_PAYLOAD_BYTES {
                        metrics.record_command(false);
                        let reply = serde_json::json!({ "error": "PayloadTooLarge" });
                        if socket.send(Message::Text(reply.to_string())).await.is_err() {
                            break;
                        }
                        continue;
                    }
                    if !limiter.allow() {
                        metrics.record_rate_limited();
                        tracing::warn!(
                            match_id = %room.id,
                            player_id = session.player_id,
                            "rate limit atingido no WebSocket"
                        );
                        let reply = serde_json::json!({ "error": "RateLimited" });
                        if socket.send(Message::Text(reply.to_string())).await.is_err() {
                            break;
                        }
                        continue;
                    }

                    let parsed_val: Result<serde_json::Value, _> = serde_json::from_str(&text);
                    let reply = match parsed_val {
                        Ok(val) if val.get("type").and_then(|t| t.as_str()) == Some("Chat") => {
                            match serde_json::from_value::<ChatInput>(val) {
                                Ok(ci) => match room.send_chat(&token, &ci.channel, &ci.text) {
                                    Ok(()) => {
                                        metrics.record_command(true);
                                        serde_json::json!({ "ok": true })
                                    }
                                    Err(e) => {
                                        metrics.record_command(false);
                                        serde_json::json!({ "error": e })
                                    }
                                },
                                Err(e) => {
                                    metrics.record_command(false);
                                    serde_json::json!({ "error": e.to_string() })
                                }
                            }
                        }
                        Ok(val) if val.get("type").and_then(|t| t.as_str()) == Some("SetSpeed") => {
                            match serde_json::from_value::<SetSpeedInput>(val) {
                                Ok(si) => match room.set_speed(&token, si.speed, si.paused) {
                                    Ok(_) => {
                                        metrics.record_command(true);
                                        tracing::info!(
                                            match_id = %room.id,
                                            player_id = session.player_id,
                                            speed = si.speed,
                                            paused = si.paused,
                                            "velocidade da partida alterada"
                                        );
                                        serde_json::json!({ "ok": true })
                                    }
                                    Err(e) => {
                                        metrics.record_command(false);
                                        serde_json::json!({ "error": e })
                                    }
                                },
                                Err(e) => {
                                    metrics.record_command(false);
                                    serde_json::json!({ "error": e.to_string() })
                                }
                            }
                        }
                        Ok(val) => match serde_json::from_value::<Command>(val) {
                            Ok(cmd) => match room.apply_authenticated(&token, cmd) {
                                Ok(()) => {
                                    metrics.record_command(true);
                                    serde_json::json!({ "ok": true })
                                }
                                Err(Ok(e)) => {
                                    metrics.record_command(false);
                                    tracing::debug!(
                                        match_id = %room.id,
                                        player_id = session.player_id,
                                        error = ?e,
                                        "comando rejeitado"
                                    );
                                    serde_json::json!({ "error": format!("{e:?}") })
                                }
                                Err(Err(e)) => {
                                    metrics.record_command(false);
                                    serde_json::json!({ "error": e })
                                }
                            },
                            Err(e) => {
                                metrics.record_command(false);
                                serde_json::json!({ "error": e.to_string() })
                            }
                        },
                        Err(e) => {
                            metrics.record_command(false);
                            serde_json::json!({ "error": e.to_string() })
                        }
                    };
                    if socket.send(Message::Text(reply.to_string())).await.is_err() {
                        break;
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                _ => {}
            },
        }
    }
}
