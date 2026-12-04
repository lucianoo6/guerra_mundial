mod accounts;
mod crypto;
mod matches;
mod metrics;
mod migrations;
mod ratelimit;
mod storage;
mod troops;

use accounts::AccountStore;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        DefaultBodyLimit, Path, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse},
    routing::{get, post, put},
    Json, Router,
};
use game_core::{Command, GameConfig, PlayerId, Scenario, StateDelta, TechTreeFile, World};
use matches::{MatchEvent, MatchManager, MatchRoom, PlayerSession};
use metrics::Metrics;
use ratelimit::RateLimiter;
use serde::Deserialize;
use std::{sync::Arc, time::Duration};
use storage::{FileStorage, PostgresStorage, Storage};
use tokio::sync::broadcast;
use troops::{CreateTroop, TroopStore, UpdateTroop};

const MAX_WS_PAYLOAD_BYTES: usize = 4096;

#[derive(Clone)]
struct AppState {
    matches: Arc<MatchManager>,
    storage: Arc<dyn Storage>,
    accounts: Arc<AccountStore>,
    metrics: Arc<Metrics>,
    admin_token: Arc<String>,
    geojson: Arc<String>,
    countries_geojson: Arc<String>,
    troops: Arc<TroopStore>,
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
    let scenario: Scenario = read_json("data/scenario.json");
    let config: GameConfig = load_config("data/config.json", "data/techs.json");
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
            for rec in saved {
                if rec.state.provinces.len() != expected_provinces {
                    tracing::warn!(
                        match_id = %rec.id,
                        saved_provinces = rec.state.provinces.len(),
                        expected_provinces = expected_provinces,
                        "snapshot ignorado por pertencer a outro mapa"
                    );
                    continue;
                }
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
                let room = manager
                    .create_match(
                        Some("default".into()),
                        Some("Teatro Sul-Americano".into()),
                        true,
                    )
                    .expect("cenário inválido");
                if let Ok(bytes) = storage.save_match(&room.to_record()).await {
                    metrics_collector.record_snapshot_bytes(bytes);
                }
            }
        }
        Err(e) => panic!("falha ao carregar partidas salvas: {e}"),
    }

    // Snapshot periódico a cada 5 segundos (partidas + contas/ranking).
    {
        let mgr = Arc::clone(&manager);
        let st = Arc::clone(&storage);
        let acc = Arc::clone(&accounts);
        let met = Arc::clone(&metrics_collector);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            loop {
                interval.tick().await;
                flush_all(&mgr, &acc, st.as_ref(), &met).await;
            }
        });
    }

    let admin_token =
        std::env::var("ADMIN_TOKEN").unwrap_or_else(|_| "dev-admin-token".to_string());
    let troops_dir = std::env::var("TROOPS_DIR").unwrap_or_else(|_| "troops".to_string());
    let troops = Arc::new(TroopStore::load(troops_dir).expect("falha ao carregar tropas"));

    let countries_geojson = std::fs::read_to_string("data/countries.geojson")
        .unwrap_or_else(|_| r#"{"type":"FeatureCollection","features":[]}"#.to_string());

    let state = AppState {
        matches: Arc::clone(&manager),
        storage: Arc::clone(&storage),
        accounts: Arc::clone(&accounts),
        metrics: Arc::clone(&metrics_collector),
        admin_token: Arc::new(admin_token),
        geojson: Arc::new(read_text("data/world.geojson")),
        countries_geojson: Arc::new(countries_geojson),
        troops,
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

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .unwrap();

    // Desligamento gracioso: para loops e garante persistência final de todas as partidas.
    manager.stop_all();
    flush_all(&manager, &accounts, storage.as_ref(), &metrics_collector).await;
    tracing::info!("desligamento gracioso concluído");
}

fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/health", get(health))
        .route("/metrics", get(prometheus_metrics))
        .route("/world.geojson", get(geojson))
        .route("/countries.geojson", get(countries_geojson))
        .route("/assets/flags/flags.css", get(flags_css))
        .route("/assets/flags/flags.png", get(flags_png))
        .route("/troops-admin", get(troops_admin))
        .route("/troops/:id/:direction", get(troop_image))
        .route("/api/troops", get(list_troops))
        .route("/api/auth/register", post(auth_register))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/me", get(auth_me))
        .route("/api/ranking", get(get_ranking))
        .route("/api/profile/:username", get(get_profile))
        .route("/api/matches", get(list_matches).post(create_match))
        .route("/api/matches/:id/join", post(join_match))
        .route("/api/matches/:id/replay", get(export_replay))
        .route("/api/admin/stats", get(admin_stats))
        .route("/api/admin/matches/:id/stop", post(admin_stop_match))
        .route("/api/admin/troops", post(admin_create_troop))
        .route("/api/admin/troops/:id", put(admin_update_troop))
        .route("/ws", get(ws_handler))
        .layer(DefaultBodyLimit::max(48 * 1024 * 1024))
        .with_state(state)
}

async fn index() -> Html<&'static str> {
    Html(include_str!("../../client/index.html"))
}

async fn troops_admin() -> Html<&'static str> {
    Html(include_str!("../../client/troops-admin.html"))
}

async fn list_troops(State(s): State<AppState>) -> impl IntoResponse {
    Json(s.troops.list())
}

async fn troop_image(
    Path((id, direction)): Path<(String, String)>,
    State(s): State<AppState>,
) -> impl IntoResponse {
    match s.troops.image(&id, &direction) {
        Ok((bytes, mime)) => {
            (StatusCode::OK, [(header::CONTENT_TYPE, mime)], bytes).into_response()
        }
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

async fn geojson(State(s): State<AppState>) -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/geo+json")],
        s.geojson.as_ref().clone(),
    )
}

async fn countries_geojson(State(s): State<AppState>) -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/geo+json")],
        s.countries_geojson.as_ref().clone(),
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
    match s.accounts.register(&req.username, &req.password) {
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
    match s.accounts.login(&req.username, &req.password) {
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

fn check_admin(headers: &HeaderMap, expected: &str) -> bool {
    headers
        .get("x-admin-token")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|got| crypto::constant_time_eq(got.as_bytes(), expected.as_bytes()))
}

async fn admin_stats(headers: HeaderMap, State(s): State<AppState>) -> impl IntoResponse {
    if !check_admin(&headers, &s.admin_token) {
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
    if !check_admin(&headers, &s.admin_token) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Acesso administrativo negado" })),
        )
            .into_response();
    }
    match s.troops.create(req) {
        Ok(troop) => {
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
    if !check_admin(&headers, &s.admin_token) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Acesso administrativo negado" })),
        )
            .into_response();
    }
    match s.troops.update(&id, req) {
        Ok(troop) => {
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

async fn admin_stop_match(
    headers: HeaderMap,
    Path(id): Path<String>,
    State(s): State<AppState>,
) -> impl IntoResponse {
    if !check_admin(&headers, &s.admin_token) {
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
                tick_ms = room.tick_ms,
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

async fn export_replay(Path(id): Path<String>, State(s): State<AppState>) -> impl IntoResponse {
    let Some(room) = s.matches.get(&id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Partida não encontrada" })),
        )
            .into_response();
    };
    (StatusCode::OK, Json(room.export_replay())).into_response()
}

// ---------- WebSocket autenticado com Fog of War, Deltas, Chat e Rate Limiting ----------

#[derive(Deserialize)]
struct WsQuery {
    #[serde(rename = "match")]
    match_id: String,
    token: String,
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
    ws.on_upgrade(move |socket| handle_socket(socket, room, q.token, session, metrics))
        .into_response()
}

async fn handle_socket(
    mut socket: WebSocket,
    room: Arc<MatchRoom>,
    token: String,
    session: PlayerSession,
    metrics: Arc<Metrics>,
) {
    let _conn_guard = ConnectionGuard::new(Arc::clone(&metrics));
    let _presence_guard = WsPresenceGuard::new(Arc::clone(&room), session.player_id);
    let mut rx = room.tx.subscribe();
    let mut limiter = RateLimiter::new(20.0, 10.0);

    let mut last_view = {
        let g = room.state.lock().unwrap();
        g.visible_for(session.player_id)
    };
    let initial = serde_json::json!({
        "type": "Snapshot",
        "tick_ms": room.tick_ms,
        "state": &last_view,
    })
    .to_string();
    if socket.send(Message::Text(initial)).await.is_err() {
        return;
    }

    loop {
        tokio::select! {
            ev = rx.recv() => match ev {
                Ok(MatchEvent::Tick) => {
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
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    last_view = {
                        let g = room.state.lock().unwrap();
                        g.visible_for(session.player_id)
                    };
                    let payload = serde_json::json!({
                        "type": "Snapshot",
                        "tick_ms": room.tick_ms,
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
