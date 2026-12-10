use crate::accounts::AccountStore;
use crate::crypto::{random_bytes, random_token};
use crate::metrics::Metrics;
use crate::migrations::CURRENT_SCHEMA_VERSION;
use crate::vp_history::{VpHistory, VpHistoryResponse, VpPlayer};
use game_core::{
    apply, decide_bot_commands, state_hash, tick, Command, CommandError, GameConfig, GameState,
    MatchReplay, PlayerId, RecordedCommand, Scenario, UnitDefinition, UnitKind, World,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::{broadcast, Notify};
use tokio::task::JoinHandle;

/// Tempo real (em segundos) sem conexão humana antes do bot temporário assumir em partidas
/// multiplayer (estilo Conflict of Nations / Supremacy 1914: 48 horas reais, independente de 1x/10x/100x).
pub const DEFAULT_BOT_TAKEOVER_IDLE_SECS: u64 = 48 * 3600;

fn default_scenario_id() -> String {
    "south_america".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSession {
    pub player_id: PlayerId,
    pub player_name: String,
    #[serde(default)]
    pub account: Option<String>,
}

pub const DEFAULT_TICK_MS: u64 = 1000;

/// Converte um multiplicador de velocidade (1x, 2x, 5x, 10x, 100x, 1000x) em duração de tick (ms).
pub fn tick_ms_for_speed(speed: u32) -> Result<u64, String> {
    match speed {
        1 => Ok(1000),
        2 => Ok(500),
        5 => Ok(200),
        10 => Ok(100),
        100 => Ok(10),
        1000 => Ok(1),
        other => Err(format!(
            "Velocidade inválida: {other}x (valores suportados: 1, 2, 5, 10, 100 ou 1000)"
        )),
    }
}

/// Converte duração de tick (ms) no multiplicador aproximado (ex.: 200ms -> 5x).
pub fn speed_for_tick_ms(tick_ms: u64) -> u32 {
    1000u64.checked_div(tick_ms).unwrap_or(1).max(1) as u32
}

fn default_schema_version() -> u32 {
    CURRENT_SCHEMA_VERSION
}

fn default_tick_ms() -> u64 {
    DEFAULT_TICK_MS
}

/// Meta de VP da partida: alvo explícito do cenário ou % de controle sobre o VP total.
fn vp_goal_of(g: &GameState) -> u32 {
    g.victory_points_target.unwrap_or_else(|| {
        let total_vp = g.total_victory_points();
        ((total_vp as u64 * g.config.victory_control_percent as u64).div_ceil(100)) as u32
    })
}

/// Dados persistíveis de uma partida (versão de schema + velocidade + cenário + bots + estado + sessões + replay).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchRecord {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default = "default_tick_ms")]
    pub tick_ms: u64,
    #[serde(default = "default_scenario_id")]
    pub scenario: String,
    #[serde(default)]
    pub bot_players: BTreeSet<PlayerId>,
    pub state: GameState,
    pub tokens: BTreeMap<String, PlayerSession>,
    #[serde(default)]
    pub replay_commands: Vec<RecordedCommand>,
    /// Histórico de VP por nação (S8); registros antigos carregam vazio.
    #[serde(default)]
    pub vp_history: VpHistory,
}

#[derive(Debug, Clone, Serialize)]
pub struct MatchSummary {
    pub id: String,
    pub name: String,
    pub scenario: String,
    pub tick: u64,
    pub tick_ms: u64,
    pub speed: u32,
    pub paused: bool,
    pub finished: bool,
    pub winner: Option<PlayerId>,
    pub bots_count: usize,
    pub victory_points_goal: u32,
    pub players: Vec<PlayerSlotInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerSlotInfo {
    pub id: PlayerId,
    pub name: String,
    pub home_province: Option<game_core::ProvinceId>,
    pub claimed: bool,
    pub account: Option<String>,
    pub is_bot: bool,
    pub auto_bot: bool,
    pub victory_points: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct JoinResponse {
    pub match_id: String,
    pub player_id: PlayerId,
    pub player_name: String,
    pub token: String,
}

#[derive(Debug, Clone)]
pub enum MatchEvent {
    Tick,
    Chat(ChatBroadcast),
    /// Velocidade ou pausa da sala alterada (S6): repassada a todos os clientes conectados.
    Speed(SpeedBroadcast),
}

#[derive(Debug, Clone, Serialize)]
pub struct SpeedBroadcast {
    pub tick_ms: u64,
    pub speed: u32,
    pub paused: bool,
    pub by_player: PlayerId,
    pub tick: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatBroadcast {
    pub from_player: PlayerId,
    pub from_name: String,
    pub channel: String,
    pub text: String,
    pub tick: u64,
}

pub struct MatchRoom {
    pub id: String,
    pub name: String,
    pub scenario: String,
    /// Duração atual do tick em ms; mutável em partida via `set_speed` (S6).
    tick_ms: AtomicU64,
    /// Sala pausada: o loop de ticks continua acordando, mas não avança a simulação.
    paused: AtomicBool,
    /// Acorda o loop de ticks quando a velocidade muda, sem esperar o intervalo antigo.
    speed_changed: Notify,
    pub state: Arc<Mutex<GameState>>,
    pub tokens: Arc<Mutex<BTreeMap<String, PlayerSession>>>,
    pub bot_players: Arc<Mutex<BTreeSet<PlayerId>>>,
    pub auto_bot_players: Arc<Mutex<BTreeSet<PlayerId>>>,
    connected_players: Arc<Mutex<BTreeMap<PlayerId, usize>>>,
    last_human_seen: Arc<Mutex<BTreeMap<PlayerId, u64>>>,
    last_human_seen_at: Arc<Mutex<BTreeMap<PlayerId, Instant>>>,
    bot_takeover_idle_secs: AtomicU64,
    /// Override opcional em ticks (0 = desativado, usa `bot_takeover_idle_secs` em tempo real).
    bot_takeover_idle_ticks: AtomicU64,
    last_attack_alert_tick: Arc<Mutex<BTreeMap<PlayerId, u64>>>,
    pub replay_commands: Arc<Mutex<Vec<RecordedCommand>>>,
    /// Amostras de VP por nação para o gráfico de campanha (S8). Lock sempre depois de `state`.
    vp_history: Mutex<VpHistory>,
    pub tx: broadcast::Sender<MatchEvent>,
    tick_handle: Mutex<Option<JoinHandle<()>>>,
    result_recorded: AtomicBool,
}

impl MatchRoom {
    pub fn from_record(record: MatchRecord) -> Arc<Self> {
        let already_finished = record.state.finished;
        let current_tick = record.state.tick;
        let now_instant = Instant::now();
        let mut last_seen = BTreeMap::new();
        let mut last_seen_at = BTreeMap::new();
        for sess in record.tokens.values() {
            last_seen.insert(sess.player_id, current_tick);
            last_seen_at.insert(sess.player_id, now_instant);
        }
        let (tx, _) = broadcast::channel(64);
        let tick_ms = record.tick_ms.max(1);
        let mut vp_history = record.vp_history;
        vp_history.ensure_started(&record.state);
        Arc::new(Self {
            id: record.id,
            name: record.name,
            scenario: record.scenario,
            tick_ms: AtomicU64::new(tick_ms),
            paused: AtomicBool::new(false),
            speed_changed: Notify::new(),
            state: Arc::new(Mutex::new(record.state)),
            tokens: Arc::new(Mutex::new(record.tokens)),
            bot_players: Arc::new(Mutex::new(record.bot_players)),
            auto_bot_players: Arc::new(Mutex::new(BTreeSet::new())),
            connected_players: Arc::new(Mutex::new(BTreeMap::new())),
            last_human_seen: Arc::new(Mutex::new(last_seen)),
            last_human_seen_at: Arc::new(Mutex::new(last_seen_at)),
            bot_takeover_idle_secs: AtomicU64::new(DEFAULT_BOT_TAKEOVER_IDLE_SECS),
            bot_takeover_idle_ticks: AtomicU64::new(0),
            last_attack_alert_tick: Arc::new(Mutex::new(BTreeMap::new())),
            replay_commands: Arc::new(Mutex::new(record.replay_commands)),
            vp_history: Mutex::new(vp_history),
            tx,
            tick_handle: Mutex::new(None),
            result_recorded: AtomicBool::new(already_finished),
        })
    }

    #[cfg(test)]
    pub fn set_bot_takeover_idle_ticks(&self, ticks: u64) {
        self.bot_takeover_idle_ticks
            .store(ticks.max(1), Ordering::SeqCst);
    }

    /// Registra conexão WebSocket de um humano e devolve imediatamente o controle caso estivesse em auto-bot.
    pub fn on_ws_connect(&self, player_id: PlayerId) {
        let now_tick = self.state.lock().unwrap_or_else(|e| e.into_inner()).tick;
        let mut conn = self
            .connected_players
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *conn.entry(player_id).or_insert(0) += 1;
        drop(conn);
        self.last_human_seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(player_id, now_tick);
        self.last_human_seen_at
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(player_id, Instant::now());
        self.auto_bot_players
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&player_id);
    }

    /// Registra desconexão WebSocket; após `bot_takeover_idle_secs` (48h reais em multiplayer) sem
    /// reconectar, um bot temporário assume. Em partida solo o humano nunca é substituído por IA.
    /// Seguro para chamada dentro de `Drop` (nunca dispara double-panic por poison).
    pub fn on_ws_disconnect(&self, player_id: PlayerId) {
        let now_tick = self.state.lock().unwrap_or_else(|e| e.into_inner()).tick;
        let mut conn = self
            .connected_players
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(c) = conn.get_mut(&player_id) {
            *c = c.saturating_sub(1);
            if *c == 0 {
                conn.remove(&player_id);
            }
        }
        drop(conn);
        self.last_human_seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(player_id, now_tick);
        self.last_human_seen_at
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(player_id, Instant::now());
    }

    pub fn tick_ms(&self) -> u64 {
        self.tick_ms.load(Ordering::SeqCst)
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    /// Altera velocidade (1x/2x/5x/10x) e pausa da sala em andamento.
    /// Só o único comandante humano da sala pode fazê-lo: com dois ou mais humanos
    /// ninguém altera o ritmo dos demais sozinho.
    pub fn set_speed(
        &self,
        token: &str,
        speed: u32,
        paused: bool,
    ) -> Result<SpeedBroadcast, String> {
        let session = self
            .authenticate(token)
            .ok_or_else(|| "Unauthorized".to_string())?;
        let new_ms = tick_ms_for_speed(speed)?;
        let current_tick = {
            let g = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if g.finished {
                return Err("Partida encerrada".to_string());
            }
            g.tick
        };
        let other_humans = self
            .tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .any(|s| s.player_id != session.player_id);
        if other_humans {
            return Err(
                "Só o único comandante humano da sala pode alterar a velocidade".to_string(),
            );
        }
        self.tick_ms.store(new_ms, Ordering::SeqCst);
        self.paused.store(paused, Ordering::SeqCst);
        self.speed_changed.notify_one();
        let ev = SpeedBroadcast {
            tick_ms: new_ms,
            speed: speed_for_tick_ms(new_ms),
            paused,
            by_player: session.player_id,
            tick: current_tick,
        };
        let _ = self.tx.send(MatchEvent::Speed(ev.clone()));
        Ok(ev)
    }

    pub fn is_finished(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .finished
    }

    /// Executa 1 tick autoritativo: avança simulação, gerencia auto-bot de ausentes e executa bots escalonados.
    /// Retorna `(winner_se_terminou, alertas_de_ataque_novos_para_humanos)`.
    pub fn step_tick(&self) -> (Option<Option<PlayerId>>, Vec<(PlayerId, String)>) {
        let idle_ticks_override = self.bot_takeover_idle_ticks.load(Ordering::SeqCst);
        let idle_secs_limit = self.bot_takeover_idle_secs.load(Ordering::SeqCst);
        let mut g = self.state.lock().unwrap();
        tick(&mut g);

        if !g.finished {
            // 1) Promove humanos ausentes para auto-bot temporário (48h reais em multiplayer; nunca em solo).
            {
                let tokens = self.tokens.lock().unwrap();
                let conn = self.connected_players.lock().unwrap();
                let last_seen = self.last_human_seen.lock().unwrap();
                let last_seen_at = self.last_human_seen_at.lock().unwrap();
                let mut auto_bots = self.auto_bot_players.lock().unwrap();
                let is_multiplayer = tokens.len() >= 2;
                for sess in tokens.values() {
                    let pid = sess.player_id;
                    let is_online = conn.get(&pid).copied().unwrap_or(0) > 0;
                    if is_online {
                        auto_bots.remove(&pid);
                    } else if idle_ticks_override > 0 {
                        if let Some(&seen) = last_seen.get(&pid) {
                            if g.tick.saturating_sub(seen) >= idle_ticks_override {
                                auto_bots.insert(pid);
                            }
                        }
                    } else if is_multiplayer {
                        if let Some(&seen_at) = last_seen_at.get(&pid) {
                            if seen_at.elapsed().as_secs() >= idle_secs_limit {
                                auto_bots.insert(pid);
                            }
                        }
                    } else {
                        auto_bots.remove(&pid);
                    }
                }
            }

            // 2) Executa bots ativos escalonados por tick (mesma interface `apply` de humanos).
            let active_bots: Vec<PlayerId> = {
                let perm = self.bot_players.lock().unwrap();
                let temp = self.auto_bot_players.lock().unwrap();
                perm.union(&temp).copied().collect()
            };
            let mut accepted_bot_cmds: Vec<RecordedCommand> = Vec::new();
            // No mundo com 50 nações, recalcular vários bots no mesmo tick degrada
            // progressivamente conforme crescem os exércitos. Distribui uma IA a
            // cada cinco ticks, mantendo o relógio da partida fluido mesmo em 10x.
            let bot_cycle = active_bots.len().max(1) as u64 * 5;
            let cycle_slot = g.tick % bot_cycle;
            let active_bot = cycle_slot
                .is_multiple_of(5)
                .then(|| active_bots.get((cycle_slot / 5) as usize))
                .flatten();
            if let Some(&pid) = active_bot {
                let cmds = decide_bot_commands(&g, pid);
                for cmd in cmds {
                    if apply(&mut g, pid, cmd.clone()).is_ok() {
                        accepted_bot_cmds.push(RecordedCommand {
                            tick: g.tick,
                            player: pid,
                            command: cmd,
                        });
                    }
                }
            }
            if !accepted_bot_cmds.is_empty() {
                self.replay_commands
                    .lock()
                    .unwrap()
                    .extend(accepted_bot_cmds);
            }
        }

        // 3) Detecta novos alertas de ataque para humanos (para webhook opcional E3).
        let mut new_alerts = Vec::new();
        {
            let tokens = self.tokens.lock().unwrap();
            let mut last_alert = self.last_attack_alert_tick.lock().unwrap();
            for sess in tokens.values() {
                if let Some(pl) = g.players.get(&sess.player_id) {
                    if let Some(rep) = pl
                        .intel_reports
                        .iter()
                        .rev()
                        .find(|r| r.category == "Alerta de Ataque")
                    {
                        let prev = last_alert.get(&sess.player_id).copied().unwrap_or(0);
                        if rep.tick > prev {
                            last_alert.insert(sess.player_id, rep.tick);
                            new_alerts.push((sess.player_id, rep.detail.clone()));
                        }
                    }
                }
            }
        }

        self.vp_history
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record_if_due(&g);

        let finished_winner = if g.finished { Some(g.winner) } else { None };
        (finished_winner, new_alerts)
    }

    pub fn start_loop(
        self: &Arc<Self>,
        accounts: Option<Arc<AccountStore>>,
        metrics: Option<Arc<Metrics>>,
    ) {
        let mut guard = self.tick_handle.lock().unwrap();
        if guard.is_some() {
            return;
        }
        let webhook_url = std::env::var("ATTACK_WEBHOOK_URL")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let room = Arc::clone(self);
        let handle = tokio::spawn(async move {
            let make_interval = |d: Duration| {
                let mut iv = tokio::time::interval_at(tokio::time::Instant::now() + d, d);
                iv.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                iv
            };
            let loop_params = |ms: u64| -> (Duration, u64) {
                if ms < 50 {
                    (Duration::from_millis(50), (50 / ms).max(1))
                } else {
                    (Duration::from_millis(ms), 1)
                }
            };
            let mut cur_ms = room.tick_ms().max(1);
            let (mut tick_duration, mut batch_ticks) = loop_params(cur_ms);
            let mut interval = make_interval(tick_duration);
            loop {
                tokio::select! {
                    _ = interval.tick() => {}
                    _ = room.speed_changed.notified() => {}
                }
                // Velocidade alterada em partida: recria o intervalo com a nova duração.
                let ms = room.tick_ms().max(1);
                if ms != cur_ms {
                    cur_ms = ms;
                    let (dur, batch) = loop_params(ms);
                    tick_duration = dur;
                    batch_ticks = batch;
                    interval = make_interval(tick_duration);
                    continue;
                }
                if room.is_paused() {
                    continue;
                }
                let t0 = Instant::now();
                let mut finished_winner = None;
                let mut new_alerts = Vec::new();
                for _ in 0..batch_ticks {
                    if room.is_paused() {
                        break;
                    }
                    let (winner, alerts) = room.step_tick();
                    new_alerts.extend(alerts);
                    if winner.is_some() {
                        finished_winner = winner;
                        break;
                    }
                }
                if let Some(ref m) = metrics {
                    m.record_tick(&room.id, t0.elapsed(), tick_duration);
                }
                if let Some(ref url) = webhook_url {
                    for (pid, msg) in new_alerts {
                        let url_c = url.clone();
                        let mid = room.id.clone();
                        tokio::spawn(async move {
                            let _ = post_attack_webhook(&url_c, &mid, pid, &msg).await;
                        });
                    }
                }
                if let Some(winner_pid) = finished_winner {
                    if !room.result_recorded.swap(true, Ordering::SeqCst) {
                        if let Some(ref acc_store) = accounts {
                            let tokens = room.tokens.lock().unwrap_or_else(|e| e.into_inner());
                            let winner_acc = winner_pid.and_then(|wpid| {
                                tokens
                                    .values()
                                    .find(|s| s.player_id == wpid)
                                    .and_then(|s| s.account.clone())
                            });
                            let losers: Vec<String> = tokens
                                .values()
                                .filter(|s| Some(s.player_id) != winner_pid)
                                .filter_map(|s| s.account.clone())
                                .collect();
                            acc_store.record_match_result(winner_acc.as_deref(), &losers);
                        }
                    }
                    let _ = room.tx.send(MatchEvent::Tick);
                    // Partida encerrada: libera a task de tick em vez de rodar para sempre.
                    break;
                }
                let _ = room.tx.send(MatchEvent::Tick);
            }
        });
        *guard = Some(handle);
    }

    pub fn stop_loop(&self) {
        if let Some(handle) = self
            .tick_handle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            handle.abort();
        }
    }

    pub fn to_record(&self) -> MatchRecord {
        // Ordem canônica de locks (state -> tokens -> bot_players -> replay_commands) garante snapshot consistente sem deadlock.
        let state_g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let tokens_g = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
        let bots_g = self.bot_players.lock().unwrap_or_else(|e| e.into_inner());
        let replay_g = self
            .replay_commands
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        MatchRecord {
            schema_version: CURRENT_SCHEMA_VERSION,
            id: self.id.clone(),
            name: self.name.clone(),
            tick_ms: self.tick_ms(),
            scenario: self.scenario.clone(),
            bot_players: bots_g.clone(),
            state: state_g.clone(),
            tokens: tokens_g.clone(),
            replay_commands: replay_g.clone(),
            vp_history: self
                .vp_history
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        }
    }

    /// Série de VP por nação para o gráfico de campanha (S8). Dado público: o VP já sai em `summary`.
    pub fn vp_history_response(&self) -> VpHistoryResponse {
        let g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let hist = self.vp_history.lock().unwrap_or_else(|e| e.into_inner());
        VpHistoryResponse {
            match_id: self.id.clone(),
            tick: g.tick,
            finished: g.finished,
            victory_points_goal: vp_goal_of(&g),
            interval: hist.interval,
            players: g
                .players
                .values()
                .map(|p| VpPlayer {
                    id: p.id,
                    name: p.name.clone(),
                })
                .collect(),
            samples: hist.samples.clone(),
        }
    }

    pub fn export_replay(&self) -> MatchReplay {
        let g = self.state.lock().unwrap();
        let commands = self.replay_commands.lock().unwrap().clone();
        MatchReplay {
            seed: g.rng_seed,
            final_tick: g.tick,
            expected_hash: Some(state_hash(&g)),
            commands,
        }
    }

    pub fn summary(&self) -> MatchSummary {
        let g = self.state.lock().unwrap();
        let tokens = self.tokens.lock().unwrap();
        let bots = self.bot_players.lock().unwrap();
        let auto_bots = self.auto_bot_players.lock().unwrap();
        let vp_goal = vp_goal_of(&g);
        let players: Vec<PlayerSlotInfo> = g
            .players
            .values()
            .map(|p| {
                let sess = tokens.values().find(|s| s.player_id == p.id);
                let home_province = p.core_provinces.iter().next().copied().or_else(|| {
                    g.provinces
                        .values()
                        .find(|pr| pr.owner == Some(p.id))
                        .map(|pr| pr.id)
                });
                PlayerSlotInfo {
                    id: p.id,
                    name: p.name.clone(),
                    home_province,
                    claimed: sess.is_some(),
                    account: sess.and_then(|s| s.account.clone()),
                    is_bot: bots.contains(&p.id),
                    auto_bot: auto_bots.contains(&p.id),
                    victory_points: g.player_victory_points(p.id),
                }
            })
            .collect();
        MatchSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            scenario: self.scenario.clone(),
            tick: g.tick,
            tick_ms: self.tick_ms(),
            speed: speed_for_tick_ms(self.tick_ms()),
            paused: self.is_paused(),
            finished: g.finished,
            winner: g.winner,
            bots_count: bots.len() + auto_bots.len(),
            victory_points_goal: vp_goal,
            players,
        }
    }

    /// Autentica o token, executa o comando em nome do jogador da sessão e grava no replay.
    pub fn apply_authenticated(
        &self,
        token: &str,
        cmd: Command,
    ) -> Result<(), Result<CommandError, &'static str>> {
        let session = self.authenticate(token).ok_or(Err("Unauthorized"))?;
        let mut g = self.state.lock().unwrap();
        let current_tick = g.tick;
        apply(&mut g, session.player_id, cmd.clone()).map_err(Ok)?;
        self.replay_commands.lock().unwrap().push(RecordedCommand {
            tick: current_tick,
            player: session.player_id,
            command: cmd,
        });
        Ok(())
    }

    pub fn send_chat(&self, token: &str, channel: &str, text: &str) -> Result<(), &'static str> {
        let session = self.authenticate(token).ok_or("Unauthorized")?;
        let clean = text.trim();
        if clean.is_empty() || clean.len() > 240 {
            return Err("InvalidChatMessage");
        }
        let chan = match channel {
            "global" | "allies" => channel.to_string(),
            _ => return Err("InvalidChannel"),
        };
        let current_tick = self.state.lock().unwrap().tick;
        let _ = self.tx.send(MatchEvent::Chat(ChatBroadcast {
            from_player: session.player_id,
            from_name: session
                .account
                .unwrap_or_else(|| session.player_name.clone()),
            channel: chan,
            text: clean.to_string(),
            tick: current_tick,
        }));
        Ok(())
    }

    pub fn authenticate(&self, token: &str) -> Option<PlayerSession> {
        self.tokens.lock().unwrap().get(token).cloned()
    }

    pub fn join(
        &self,
        requested_player: Option<PlayerId>,
        account: Option<String>,
        existing_token: Option<&str>,
    ) -> Result<JoinResponse, String> {
        let g = self.state.lock().unwrap();
        let mut tokens = self.tokens.lock().unwrap();

        if let Some(tok) = existing_token {
            if let Some(sess) = tokens.get(tok) {
                return Ok(JoinResponse {
                    match_id: self.id.clone(),
                    player_id: sess.player_id,
                    player_name: sess.player_name.clone(),
                    token: tok.to_string(),
                });
            }
        }

        if let Some(ref acc) = account {
            if let Some((tok, sess)) = tokens
                .iter()
                .find(|(_, s)| s.account.as_deref() == Some(acc.as_str()))
            {
                return Ok(JoinResponse {
                    match_id: self.id.clone(),
                    player_id: sess.player_id,
                    player_name: sess.player_name.clone(),
                    token: tok.clone(),
                });
            }
        }

        let target_id = match requested_player {
            Some(pid) => {
                if !g.players.contains_key(&pid) {
                    return Err(format!("Jogador {pid} não existe nesta partida"));
                }
                if tokens.values().any(|s| s.player_id == pid) {
                    return Err(format!("Jogador {pid} já está ocupado"));
                }
                pid
            }
            None => g
                .players
                .keys()
                .copied()
                .find(|pid| !tokens.values().any(|s| s.player_id == *pid))
                .ok_or_else(|| "Partida lotada".to_string())?,
        };

        let player_name = g.players[&target_id].name.clone();
        let now_tick = g.tick;
        let token = random_token();
        tokens.insert(
            token.clone(),
            PlayerSession {
                player_id: target_id,
                player_name: player_name.clone(),
                account,
            },
        );
        // Se a vaga era controlada por bot (permanente ou auto-bot), o humano assume imediatamente!
        self.bot_players.lock().unwrap().remove(&target_id);
        self.auto_bot_players.lock().unwrap().remove(&target_id);
        self.last_human_seen
            .lock()
            .unwrap()
            .insert(target_id, now_tick);
        self.last_human_seen_at
            .lock()
            .unwrap()
            .insert(target_id, Instant::now());
        Ok(JoinResponse {
            match_id: self.id.clone(),
            player_id: target_id,
            player_name,
            token,
        })
    }
}

/// Envio assíncrono opcional de notificação de ataque via HTTP POST (`ATTACK_WEBHOOK_URL=http://host:port/path`).
async fn post_attack_webhook(
    url: &str,
    match_id: &str,
    player_id: PlayerId,
    message: &str,
) -> Result<(), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "ATTACK_WEBHOOK_URL deve começar com http://".to_string())?;
    let (host_port, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    let addr = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:80")
    };
    let body = serde_json::json!({
        "event": "attack_alert",
        "match_id": match_id,
        "player_id": player_id,
        "message": message,
    })
    .to_string();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut stream = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::net::TcpStream::connect(&addr),
    )
    .await
    .map_err(|_| "timeout webhook".to_string())?
    .map_err(|e| format!("conectar webhook: {e}"))?;
    let _ = stream.write_all(req.as_bytes()).await;
    Ok(())
}

#[derive(Deserialize)]
pub struct StartingUnitsUpdate {
    pub starting_units: Vec<UnitKind>,
    pub starting_unit_models: Vec<String>,
}

#[derive(Serialize)]
pub struct StartingUnitsCountry {
    pub id: PlayerId,
    pub name: String,
    pub iso3: Option<String>,
    pub starting_units: Vec<UnitKind>,
    pub starting_unit_models: Vec<String>,
}

pub struct MatchManager {
    rooms: Mutex<BTreeMap<String, Arc<MatchRoom>>>,
    world: Arc<World>,
    scenarios: RwLock<BTreeMap<String, Arc<Scenario>>>,
    default_scenario: String,
    config: std::sync::RwLock<GameConfig>,
    tick_duration: Duration,
    accounts: Option<Arc<AccountStore>>,
    metrics: Option<Arc<Metrics>>,
}

impl MatchManager {
    pub fn new(
        world: World,
        scenario: Scenario,
        config: GameConfig,
        tick_duration: Duration,
        accounts: Option<Arc<AccountStore>>,
        metrics: Option<Arc<Metrics>>,
    ) -> Self {
        let mut scenarios = BTreeMap::new();
        scenarios.insert("south_america".to_string(), Arc::new(scenario));
        Self {
            rooms: Mutex::new(BTreeMap::new()),
            world: Arc::new(world),
            scenarios: RwLock::new(scenarios),
            default_scenario: "south_america".to_string(),
            config: std::sync::RwLock::new(config),
            tick_duration,
            accounts,
            metrics,
        }
    }

    pub fn with_scenario(mut self, key: impl Into<String>, scenario: Scenario) -> Self {
        self.scenarios
            .get_mut()
            .unwrap()
            .insert(key.into(), Arc::new(scenario));
        self
    }

    pub fn world_starting_units(&self) -> Result<Vec<StartingUnitsCountry>, String> {
        let scenarios = self.scenarios.read().unwrap();
        let world = scenarios
            .get("world_50")
            .ok_or("Cenário mundial indisponível.")?;
        Ok(world
            .players
            .iter()
            .map(|country| StartingUnitsCountry {
                id: country.id,
                name: country.name.clone(),
                iso3: country.provinces.first().and_then(|code| {
                    self.world
                        .provinces
                        .iter()
                        .find(|p| p.country == *code || p.iso == *code)
                        .map(|p| p.country.clone())
                }),
                starting_units: country.starting_units.clone(),
                starting_unit_models: country.starting_unit_models.clone(),
            })
            .collect())
    }

    pub fn update_world_starting_units(
        &self,
        player: PlayerId,
        update: StartingUnitsUpdate,
        path: &std::path::Path,
    ) -> Result<(), String> {
        {
            let config = self.config.read().unwrap();
            for id in &update.starting_unit_models {
                if !config.unit_definitions.contains_key(id) {
                    return Err(format!("Modelo desconhecido no catálogo: {id}"));
                }
            }
        }
        let mut scenarios = self.scenarios.write().unwrap();
        if !scenarios.contains_key("world_50") {
            return Err("Cenário mundial indisponível.".into());
        }
        // Preserva os outros campos do cenário, inclusive ajustes externos ao painel.
        let original = std::fs::read(path).map_err(|err| format!("Ler cenário: {err}"))?;
        let mut document: serde_json::Value = serde_json::from_slice(&original)
            .map_err(|err| format!("Interpretar cenário: {err}"))?;
        let country = document["players"]
            .as_array_mut()
            .and_then(|players| {
                players
                    .iter_mut()
                    .find(|value| value["id"].as_u64() == Some(u64::from(player)))
            })
            .ok_or("País não encontrado no cenário.")?;
        country["starting_units"] =
            serde_json::to_value(update.starting_units).map_err(|err| err.to_string())?;
        country["starting_unit_models"] =
            serde_json::to_value(update.starting_unit_models).map_err(|err| err.to_string())?;

        let updated: Scenario =
            serde_json::from_value(document.clone()).map_err(|err| err.to_string())?;
        let json = serde_json::to_string_pretty(&document).map_err(|err| err.to_string())?;
        let temp = path.with_extension(format!("{}.tmp", random_token()));
        let result =
            std::fs::write(&temp, format!("{json}\n")).and_then(|()| std::fs::rename(&temp, path));
        if let Err(error) = result {
            let _ = std::fs::remove_file(&temp);
            return Err(format!("Salvar cenário: {error}"));
        }
        scenarios.insert("world_50".into(), Arc::new(updated));
        Ok(())
    }

    pub fn load_record(&self, mut record: MatchRecord, start_ticks: bool) -> Arc<MatchRoom> {
        // Tempos de construção são regras de balanceamento do servidor e devem
        // acompanhar a configuração atual também nas partidas restauradas.
        let current_config = self.config.read().unwrap();
        for (kind, stats) in &mut record.state.config.buildings {
            if let Some(current) = current_config.buildings.get(kind) {
                stats.build_ticks = current.build_ticks;
            }
        }
        // A árvore de pesquisa também é balanceamento global. Mantém os IDs já
        // pesquisados, mas atualiza custos, requisitos, efeitos e duração.
        record.state.config.techs = current_config.techs.clone();
        record.state.config.embark_ticks = current_config.embark_ticks;
        record.state.config.air_sortie_ticks = current_config.air_sortie_ticks;
        record.state.config.aggressive_air_patrol = current_config.aggressive_air_patrol;
        record.state.config.refining.barrels_per_cycle = current_config.refining.barrels_per_cycle;
        record.state.config.air_centers = current_config.air_centers.clone();
        drop(current_config);
        let room = MatchRoom::from_record(record);
        if start_ticks {
            room.start_loop(self.accounts.clone(), self.metrics.clone());
        }
        self.rooms
            .lock()
            .unwrap()
            .insert(room.id.clone(), Arc::clone(&room));
        room
    }

    #[cfg(test)]
    pub fn create_match(
        &self,
        id: Option<String>,
        name: Option<String>,
        start_ticks: bool,
    ) -> Result<Arc<MatchRoom>, String> {
        let default_ms = (self.tick_duration.as_millis() as u64).max(10);
        self.create_match_internal(id, name, default_ms, None, false, start_ticks)
    }

    pub fn create_match_full(
        &self,
        id: Option<String>,
        name: Option<String>,
        speed: Option<u32>,
        scenario_id: Option<&str>,
        fill_bots: bool,
        start_ticks: bool,
    ) -> Result<Arc<MatchRoom>, String> {
        let tick_ms = match speed {
            Some(sp) => tick_ms_for_speed(sp)?,
            None => (self.tick_duration.as_millis() as u64).max(10),
        };
        self.create_match_internal(id, name, tick_ms, scenario_id, fill_bots, start_ticks)
    }

    fn create_match_internal(
        &self,
        id: Option<String>,
        name: Option<String>,
        tick_ms: u64,
        scenario_id: Option<&str>,
        fill_bots: bool,
        start_ticks: bool,
    ) -> Result<Arc<MatchRoom>, String> {
        let max_matches: usize = std::env::var("MAX_ACTIVE_MATCHES")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(64);
        if self.count() >= max_matches {
            return Err(format!(
                "Limite máximo de salas ativas atingido ({max_matches})"
            ));
        }
        let sc_key = scenario_id.unwrap_or(&self.default_scenario);
        let scenario = self
            .scenarios
            .read()
            .unwrap()
            .get(sc_key)
            .cloned()
            .ok_or_else(|| format!("Cenário desconhecido: '{sc_key}'"))?;
        let seed = u64::from_le_bytes(random_bytes::<8>());
        let config = self.config.read().unwrap().clone();
        let state =
            GameState::from_data_with_config(&self.world, &scenario, config)?.with_seed(seed);
        let bot_players: BTreeSet<PlayerId> = if fill_bots {
            state.players.keys().copied().collect()
        } else {
            BTreeSet::new()
        };
        let match_id = id.unwrap_or_else(|| format!("m-{}", &random_token()[..8]));
        let match_name = match name {
            Some(raw) => {
                let clean: String = raw
                    .trim()
                    .chars()
                    .filter(|c| !c.is_control() && *c != '\0')
                    .take(64)
                    .collect();
                if clean.is_empty() {
                    format!("Operação {}", match_id.to_uppercase())
                } else {
                    clean
                }
            }
            None => format!("Operação {}", match_id.to_uppercase()),
        };
        let record = MatchRecord {
            schema_version: CURRENT_SCHEMA_VERSION,
            id: match_id.clone(),
            name: match_name,
            tick_ms: tick_ms.max(1),
            scenario: sc_key.to_string(),
            bot_players,
            state,
            tokens: BTreeMap::new(),
            replay_commands: Vec::new(),
            vp_history: VpHistory::default(),
        };
        let room = MatchRoom::from_record(record);
        if start_ticks {
            room.start_loop(self.accounts.clone(), self.metrics.clone());
        }
        let mut rooms = self.rooms.lock().unwrap();
        if rooms.contains_key(&match_id) {
            room.stop_loop();
            return Err(format!("Partida '{match_id}' já existe"));
        }
        rooms.insert(match_id, Arc::clone(&room));
        Ok(room)
    }

    /// Atualiza o balanceamento usado apenas pelas próximas partidas criadas.
    /// Partidas em andamento preservam a configuração com que foram iniciadas.
    pub fn replace_config(&self, config: GameConfig) {
        *self.config.write().unwrap() = config;
    }

    pub fn upsert_unit_definition(&self, definition: UnitDefinition) {
        self.config
            .write()
            .unwrap()
            .unit_definitions
            .insert(definition.id.clone(), definition);
    }

    pub fn upsert_unit_model(
        &self,
        id: String,
        name: String,
        kind: game_core::UnitKind,
        stats: Option<game_core::UnitStats>,
    ) {
        let mut config = self.config.write().unwrap();
        let stats = stats.unwrap_or_else(|| config.unit(kind).clone());
        config.unit_definitions.insert(
            id.clone(),
            UnitDefinition {
                id,
                name,
                kind,
                stats,
            },
        );
    }

    pub fn get(&self, id: &str) -> Option<Arc<MatchRoom>> {
        self.rooms.lock().unwrap().get(id).cloned()
    }

    pub fn list(&self) -> Vec<MatchSummary> {
        let rooms: Vec<Arc<MatchRoom>> = self.rooms.lock().unwrap().values().cloned().collect();
        rooms.iter().map(|r| r.summary()).collect()
    }

    pub fn count(&self) -> usize {
        self.rooms.lock().unwrap().len()
    }

    pub fn all_records(&self) -> Vec<MatchRecord> {
        let rooms: Vec<Arc<MatchRoom>> = self.rooms.lock().unwrap().values().cloned().collect();
        rooms.iter().map(|r| r.to_record()).collect()
    }

    pub fn stop_all(&self) {
        for room in self.rooms.lock().unwrap().values() {
            room.stop_loop();
        }
    }

    pub fn remove(&self, id: &str) -> bool {
        if let Some(room) = self.rooms.lock().unwrap().remove(id) {
            room.stop_loop();
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::{Neighbor, Resources, Terrain, UnitKind, WorldProvince};

    #[test]
    fn world_starting_units_are_saved_and_used_by_new_matches() {
        let (world, scenario) = test_world();
        let source = serde_json::json!({
            "players": [
                {"id":1,"name":"Brasil","provinces":["BRA"],"resource_multipliers":{"money_pct":119}},
                {"id":2,"name":"Argentina","provinces":["ARG"],"starting_units":["Tank"]}
            ]
        });
        let path = std::env::temp_dir().join(format!("starting-units-{}.json", random_token()));
        std::fs::write(&path, serde_json::to_vec(&source).unwrap()).unwrap();
        let mut config = GameConfig::default();
        config.unit_definitions.insert(
            "archer".into(),
            UnitDefinition {
                id: "archer".into(),
                name: "Archer".into(),
                kind: UnitKind::Artillery,
                stats: config.unit(UnitKind::Artillery).clone(),
            },
        );
        let manager =
            MatchManager::new(world, scenario, config, Duration::from_secs(1), None, None)
                .with_scenario("world_50", serde_json::from_value(source.clone()).unwrap());
        let update = StartingUnitsUpdate {
            starting_units: vec![UnitKind::Infantry; 2],
            starting_unit_models: vec!["archer".into(); 3],
        };
        manager
            .update_world_starting_units(1, update, &path)
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let _ = std::fs::remove_file(path);
        assert_eq!(
            saved["players"][0]["resource_multipliers"],
            source["players"][0]["resource_multipliers"]
        );
        assert_eq!(saved["players"][1], source["players"][1]);
        let room = manager
            .create_match_full(None, None, None, Some("world_50"), false, false)
            .unwrap();
        let state = room.state.lock().unwrap();
        assert_eq!(
            state.units.values().filter(|unit| unit.owner == 1).count(),
            5
        );
        assert_eq!(
            state
                .unit_definitions
                .values()
                .filter(|id| *id == "archer")
                .count(),
            3
        );
    }

    fn test_world() -> (World, Scenario) {
        let inc = Resources {
            money: 50,
            metal: 5,
            oil: 2,
        };
        let world = World {
            provinces: vec![
                WorldProvince {
                    id: 1,
                    name: "Brasil".into(),
                    iso: "BRA".into(),
                    country: "BRA".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![Neighbor {
                        id: 2,
                        km: 300,
                        sea: false,
                    }],
                    income: inc,
                },
                WorldProvince {
                    id: 2,
                    name: "Argentina".into(),
                    iso: "ARG".into(),
                    country: "ARG".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![Neighbor {
                        id: 1,
                        km: 300,
                        sea: false,
                    }],
                    income: inc,
                },
            ],
        };
        let scenario = Scenario {
            victory_points_target: None,
            key_provinces: vec![],
            players: vec![
                game_core::ScenarioPlayer {
                    id: 1,
                    name: "Jogador 1".into(),
                    provinces: vec!["BRA".into()],
                    capital: None,
                    starting_units: vec![],
                    starting_unit_models: Vec::new(),
                    research_speed_pct: 100,
                    starting_techs: vec![],
                    resource_multipliers: None,
                },
                game_core::ScenarioPlayer {
                    id: 2,
                    name: "Jogador 2".into(),
                    provinces: vec!["ARG".into()],
                    capital: None,
                    starting_units: vec![],
                    starting_unit_models: Vec::new(),
                    research_speed_pct: 100,
                    starting_techs: vec![],
                    resource_multipliers: None,
                },
            ],
        };
        (world, scenario)
    }

    #[test]
    fn cliente_nao_consegue_dar_ordem_por_outro_jogador() {
        let (w, sc) = test_world();
        let mgr = MatchManager::new(
            w,
            sc,
            GameConfig::default(),
            Duration::from_secs(1),
            None,
            None,
        );
        let room = mgr
            .create_match(Some("sala-1".into()), Some("Teste".into()), false)
            .unwrap();

        let j1 = room.join(Some(1), None, None).unwrap();
        let j2 = room.join(Some(2), None, None).unwrap();
        assert_ne!(j1.token, j2.token);

        let malicious_json = r#"{"type":"Produce","player":2,"province":2,"kind":"Infantry"}"#;
        let cmd: Command = serde_json::from_str(malicious_json).unwrap();
        let res = room.apply_authenticated(&j1.token, cmd);
        assert_eq!(res, Err(Ok(CommandError::NotYourProvince)));

        let valid_cmd = Command::Produce {
            province: 1,
            kind: UnitKind::Infantry,
        };
        assert!(room.apply_authenticated(&j1.token, valid_cmd).is_ok());

        let bad = room.apply_authenticated(
            "token-falso",
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        );
        assert_eq!(bad, Err(Err("Unauthorized")));
    }

    #[test]
    fn partidas_multiplas_tem_estados_isolados() {
        let (w, sc) = test_world();
        let mgr = MatchManager::new(
            w,
            sc,
            GameConfig::default(),
            Duration::from_secs(1),
            None,
            None,
        );
        let r1 = mgr.create_match(Some("a".into()), None, false).unwrap();
        let r2 = mgr.create_match(Some("b".into()), None, false).unwrap();

        let j1 = r1.join(Some(1), None, None).unwrap();
        r1.apply_authenticated(
            &j1.token,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        )
        .unwrap();

        assert_eq!(r1.state.lock().unwrap().production.len(), 1);
        assert_eq!(r2.state.lock().unwrap().production.len(), 0);
        // Replay registra o comando aceito.
        let rep = r1.export_replay();
        assert_eq!(rep.commands.len(), 1);
        assert!(rep.expected_hash.is_some());
    }

    #[test]
    fn presets_de_velocidade_validos_e_invalidos() {
        assert_eq!(tick_ms_for_speed(1), Ok(1000));
        assert_eq!(tick_ms_for_speed(2), Ok(500));
        assert_eq!(tick_ms_for_speed(5), Ok(200));
        assert_eq!(tick_ms_for_speed(10), Ok(100));
        assert_eq!(tick_ms_for_speed(100), Ok(10));
        assert_eq!(tick_ms_for_speed(1000), Ok(1));
        assert!(tick_ms_for_speed(3).is_err());
        assert_eq!(speed_for_tick_ms(1000), 1);
        assert_eq!(speed_for_tick_ms(200), 5);
        assert_eq!(speed_for_tick_ms(100), 10);
        assert_eq!(speed_for_tick_ms(10), 100);
        assert_eq!(speed_for_tick_ms(1), 1000);
    }

    fn speed_test_room(id: &str, tick_ms: u64) -> Arc<MatchRoom> {
        let (w, sc) = test_world();
        let state = GameState::from_data_with_config(&w, &sc, GameConfig::default()).unwrap();
        MatchRoom::from_record(MatchRecord {
            schema_version: CURRENT_SCHEMA_VERSION,
            id: id.into(),
            name: id.into(),
            tick_ms,
            scenario: "south_america".into(),
            bot_players: BTreeSet::new(),
            state,
            tokens: BTreeMap::new(),
            replay_commands: Vec::new(),
            vp_history: VpHistory::default(),
        })
    }

    #[test]
    fn historico_de_vp_amostra_por_intervalo_e_sobrevive_ao_registro() {
        let room = speed_test_room("vp", 1000);
        for _ in 0..25 {
            room.step_tick();
        }
        let resp = room.vp_history_response();
        let ticks: Vec<u64> = resp.samples.iter().map(|s| s.tick).collect();
        assert_eq!(ticks, vec![0, 10, 20]);
        assert_eq!(resp.tick, 25);
        assert!(!resp.players.is_empty());
        let total_now: u32 = resp
            .players
            .iter()
            .map(|p| room.state.lock().unwrap().player_victory_points(p.id))
            .sum();
        let total_last: u32 = resp.samples.last().unwrap().vp.values().sum();
        assert_eq!(
            total_last, total_now,
            "VP só muda com conquista; sem combate a soma se mantém"
        );
        for p in &resp.players {
            assert!(resp.samples[0].vp.contains_key(&p.id));
        }

        let restored = MatchRoom::from_record(room.to_record());
        assert_eq!(restored.vp_history_response().samples, resp.samples);
    }

    #[test]
    fn comandante_solo_altera_velocidade_e_pausa() {
        let room = speed_test_room("solo", 1000);
        let j1 = room.join(Some(1), None, None).unwrap();
        let mut rx = room.tx.subscribe();

        let ev = room.set_speed(&j1.token, 5, false).unwrap();
        assert_eq!(ev.tick_ms, 200);
        assert_eq!(room.tick_ms(), 200);
        assert!(!room.is_paused());
        assert!(matches!(rx.try_recv(), Ok(MatchEvent::Speed(sp)) if sp.speed == 5 && !sp.paused));

        room.set_speed(&j1.token, 5, true).unwrap();
        let summary = room.summary();
        assert_eq!(summary.speed, 5);
        assert!(summary.paused);
        // A velocidade alterada é persistida no registro da partida.
        assert_eq!(room.to_record().tick_ms, 200);
    }

    #[test]
    fn velocidade_rejeita_token_invalido_valor_invalido_e_partida_com_dois_humanos() {
        let room = speed_test_room("multi", 1000);
        let j1 = room.join(Some(1), None, None).unwrap();
        assert!(room.set_speed("token-falso", 2, false).is_err());
        assert!(room.set_speed(&j1.token, 3, false).is_err());

        room.join(Some(2), None, None).unwrap();
        let err = room.set_speed(&j1.token, 2, false).unwrap_err();
        assert!(err.contains("único comandante"), "{err}");
        assert_eq!(room.tick_ms(), 1000);
        assert!(!room.is_paused());
    }

    #[tokio::test]
    async fn pausa_congela_ticks_e_retomar_volta_a_avancar() {
        let room = speed_test_room("pausa", 1000);
        let j1 = room.join(Some(1), None, None).unwrap();
        room.start_loop(None, None);
        // Troca para 10x (100 ms) já pausado: o loop deve acordar e não avançar.
        room.set_speed(&j1.token, 10, true).unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        let frozen = room.state.lock().unwrap().tick;
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(room.state.lock().unwrap().tick, frozen);

        room.set_speed(&j1.token, 10, false).unwrap();
        tokio::time::sleep(Duration::from_millis(450)).await;
        let resumed = room.state.lock().unwrap().tick;
        room.stop_loop();
        assert!(
            resumed >= frozen + 2,
            "esperava ticks após retomar: {frozen} -> {resumed}"
        );
    }

    #[tokio::test]
    async fn mesma_partida_em_velocidades_diferentes_gera_mesmo_hash() {
        let (w, sc) = test_world();
        let seed = 0x5EED_CAFE_1234_5678;

        let make_room = |id: &str, tick_ms: u64| {
            let state = GameState::from_data_with_config(&w, &sc, GameConfig::default())
                .unwrap()
                .with_seed(seed);
            MatchRoom::from_record(MatchRecord {
                schema_version: CURRENT_SCHEMA_VERSION,
                id: id.into(),
                name: id.into(),
                tick_ms,
                scenario: "south_america".into(),
                bot_players: BTreeSet::new(),
                state,
                tokens: BTreeMap::new(),
                replay_commands: Vec::new(),
                vp_history: VpHistory::default(),
            })
        };

        let slow = make_room("lenta", 40);
        let fast = make_room("rapida", 12);

        let j1_slow = slow.join(Some(1), None, None).unwrap();
        let j1_fast = fast.join(Some(1), None, None).unwrap();
        let j2_slow = slow.join(Some(2), None, None).unwrap();
        let j2_fast = fast.join(Some(2), None, None).unwrap();

        // Aplica exatamente a mesma sequência inicial de ordens antes de rodar os loops.
        for (room, t1, t2) in [(&slow, &j1_slow, &j2_slow), (&fast, &j1_fast, &j2_fast)] {
            room.apply_authenticated(
                &t1.token,
                Command::Produce {
                    province: 1,
                    kind: UnitKind::Infantry,
                },
            )
            .unwrap();
            room.apply_authenticated(
                &t2.token,
                Command::Produce {
                    province: 2,
                    kind: UnitKind::Tank,
                },
            )
            .unwrap();
        }

        async fn run_to_tick(room: Arc<MatchRoom>, target: u64) -> (String, Duration) {
            let mut rx = room.tx.subscribe();
            let started = Instant::now();
            room.start_loop(None, None);
            let mut hash_at_target: Option<String> = None;
            loop {
                match rx.recv().await {
                    Ok(MatchEvent::Tick) => {
                        let g = room.state.lock().unwrap();
                        if g.tick == target {
                            hash_at_target = Some(state_hash(&g));
                            break;
                        }
                        if g.tick > target {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let g = room.state.lock().unwrap();
                        if g.tick >= target {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            let elapsed = started.elapsed();
            room.stop_loop();
            // Caso o scheduler tenha avançado além de `target`, valida também via replay exato no tick `target`.
            let hash = hash_at_target.unwrap_or_else(|| {
                let mut rep = room.export_replay();
                rep.final_tick = target;
                rep.expected_hash = None;
                let (w, sc) = test_world();
                let initial =
                    GameState::from_data_with_config(&w, &sc, GameConfig::default()).unwrap();
                game_core::replay(&initial, &rep).unwrap().final_hash
            });
            (hash, elapsed)
        }

        let (h_fast, t_fast) = run_to_tick(Arc::clone(&fast), 15).await;
        let (h_slow, t_slow) = run_to_tick(Arc::clone(&slow), 15).await;

        assert_eq!(
            h_fast, h_slow,
            "o estado no tick 15 deve ser idêntico independente da velocidade de tick"
        );
        assert!(
            t_fast < t_slow,
            "partida rápida ({t_fast:?}) deve avançar mais rápido que a lenta ({t_slow:?})"
        );
    }

    #[test]
    fn e2_jogador_assume_vaga_de_bot_e_ausencia_ativa_bot_temporario() {
        let (mut w, mut sc) = test_world();
        // Mantém as duas províncias distantes o suficiente para a partida de 2 províncias
        // não terminar por conquista antes de completar a janela de ausência (37 ticks).
        for p in &mut w.provinces {
            for n in &mut p.neighbors {
                n.km = 6_000;
            }
        }
        sc.players[0].starting_units = vec![UnitKind::Infantry];
        sc.players[1].starting_units = vec![UnitKind::Infantry];
        let mgr = MatchManager::new(
            w,
            sc,
            GameConfig::default(),
            Duration::from_secs(1),
            None,
            None,
        );
        // Cria sala 100% preenchida por bots.
        let room = mgr
            .create_match_full(Some("bots-1".into()), None, Some(1), None, true, false)
            .unwrap();
        room.set_bot_takeover_idle_ticks(10);
        assert!(room.bot_players.lock().unwrap().contains(&1));
        assert!(room.bot_players.lock().unwrap().contains(&2));

        // Roda alguns ticks para os bots já atuarem no início da partida.
        for _ in 0..10 {
            room.step_tick();
        }
        assert!(
            !room.replay_commands.lock().unwrap().is_empty(),
            "bots devem ter emitido ordens válidas registradas no replay"
        );

        // Humano entra no meio da partida e assume o slot do Bot 1!
        let joined = room.join(Some(1), Some("humano1".into()), None).unwrap();
        assert!(
            !room.bot_players.lock().unwrap().contains(&1),
            "slot 1 deve deixar de ser bot permanente ao ser assumido"
        );
        assert!(room.bot_players.lock().unwrap().contains(&2));

        // Conecta via WS -> permanece humano; desconecta e fica ausente 12 ticks -> auto-bot assume!
        room.on_ws_connect(1);
        for _ in 0..15 {
            room.step_tick();
        }
        assert!(!room.auto_bot_players.lock().unwrap().contains(&1));

        room.on_ws_disconnect(1);
        for _ in 0..12 {
            room.step_tick();
        }
        assert!(
            room.auto_bot_players.lock().unwrap().contains(&1),
            "após ausência, bot temporário deve assumir automaticamente o jogador 1"
        );

        // Humano reconecta -> controle volta instantaneamente para o humano!
        room.on_ws_connect(1);
        assert!(
            !room.auto_bot_players.lock().unwrap().contains(&1),
            "ao reconectar, auto-bot deve devolver controle imediatamente"
        );
        assert!(room.authenticate(&joined.token).is_some());
    }

    #[test]
    fn ausencia_curta_e_partida_solo_nao_ativam_auto_bot() {
        let (w, sc) = test_world();
        let mgr = MatchManager::new(
            w,
            sc,
            GameConfig::default(),
            Duration::from_secs(1),
            None,
            None,
        );
        let room = mgr
            .create_match_full(Some("solo-away".into()), None, Some(1), None, true, false)
            .unwrap();
        let _p1 = room.join(Some(1), Some("solo".into()), None).unwrap();
        room.on_ws_connect(1);
        room.on_ws_disconnect(1);
        for _ in 0..200 {
            room.step_tick();
        }
        assert!(
            !room.auto_bot_players.lock().unwrap().contains(&1),
            "em partida solo, fechar o navegador não deve ativar auto-bot"
        );
    }

    #[test]
    fn e1_teste_de_carga_50_nacoes_com_bots_dentro_do_orcamento() {
        let world: World =
            serde_json::from_str(include_str!("../../data/world.json")).expect("world.json");
        let sc50: Scenario = serde_json::from_str(include_str!("../../data/scenario_world.json"))
            .expect("scenario_world.json");
        let cfg: GameConfig =
            serde_json::from_str(include_str!("../../data/config.json")).expect("config.json");
        let tree: game_core::TechTreeFile =
            serde_json::from_str(include_str!("../../data/techs.json")).expect("techs.json");

        let mgr = MatchManager::new(
            world,
            sc50.clone(),
            cfg.with_tech_tree(tree),
            Duration::from_secs(1),
            None,
            None,
        )
        .with_scenario("world_50", sc50);

        let room = mgr
            .create_match_full(
                Some("load-50".into()),
                Some("Carga Mundial 50".into()),
                Some(1),
                Some("world_50"),
                true,
                false,
            )
            .unwrap();

        assert_eq!(room.state.lock().unwrap().players.len(), 50);
        assert_eq!(room.bot_players.lock().unwrap().len(), 50);

        const SAMPLE_TICKS: usize = 300;
        let mut tick_us: Vec<u128> = Vec::with_capacity(SAMPLE_TICKS);
        let mut delta_bytes: Vec<usize> = Vec::new();

        // Acompanha deltas reais para 5 jogadores distribuídos pelos continentes (1, 10, 20, 30, 45).
        let watched: [PlayerId; 5] = [1, 10, 20, 30, 45];
        let mut last_views: BTreeMap<PlayerId, game_core::PlayerView> = {
            let g = room.state.lock().unwrap();
            watched.iter().map(|&p| (p, g.visible_for(p))).collect()
        };
        let snapshot_bytes = serde_json::to_vec(&last_views[&1]).unwrap().len();

        for i in 0..SAMPLE_TICKS {
            let t0 = Instant::now();
            room.step_tick();
            tick_us.push(t0.elapsed().as_micros());

            if i % 10 == 0 {
                let g = room.state.lock().unwrap();
                for &p in &watched {
                    let next = g.visible_for(p);
                    let delta = game_core::StateDelta::diff(&last_views[&p], &next);
                    delta_bytes.push(serde_json::to_vec(&delta).unwrap().len());
                    last_views.insert(p, next);
                }
            }
        }

        let mut sorted = tick_us.clone();
        sorted.sort_unstable();
        let avg_ms = (tick_us.iter().sum::<u128>() as f64 / tick_us.len() as f64) / 1000.0;
        let p95_ms = sorted[(sorted.len() * 95) / 100] as f64 / 1000.0;
        let max_ms = *sorted.last().unwrap() as f64 / 1000.0;
        let avg_delta = delta_bytes.iter().sum::<usize>() / delta_bytes.len().max(1);
        let max_delta = delta_bytes.iter().copied().max().unwrap_or(0);
        let record_bytes = serde_json::to_vec(&room.to_record()).unwrap().len();
        let total_cmds = room.replay_commands.lock().unwrap().len();

        println!(
            "[E1 LOAD 50 NATIONS] ticks={SAMPLE_TICKS} bot_cmds={total_cmds} tick_ms(avg={avg_ms:.2}, p95={p95_ms:.2}, max={max_ms:.2}) snapshot_B={snapshot_bytes} delta_B(avg={avg_delta}, max={max_delta}) save_B={record_bytes}"
        );

        assert!(
            total_cmds >= 100,
            "50 bots devem gerar atividade significativa (obtido {total_cmds})"
        );
        // Mesmo em modo debug sem otimizações, a média deve ficar confortavelmente abaixo do orçamento de 1 tick (1000 ms) e abaixo de 150 ms.
        assert!(
            avg_ms < 150.0,
            "tick médio com 50 nações + bots excedeu orçamento: {avg_ms:.2} ms"
        );
    }

    #[test]
    fn audit_double_option_json_roundtrip() {
        let mut s = GameState::demo();
        let v1 = s.visible_for(1);
        game_core::apply(
            &mut s,
            1,
            Command::StartResearch {
                tech_id: "field_logistics".into(),
            },
        )
        .unwrap();
        let v2 = s.visible_for(1);
        // Simula conclusão da pesquisa -> active_research muda de Some(...) para None.
        let rticks = s.config.tech("field_logistics").unwrap().research_ticks;
        for _ in 0..rticks {
            game_core::tick(&mut s);
        }
        let v3 = s.visible_for(1);

        let delta = game_core::StateDelta::diff(&v2, &v3);
        assert_eq!(delta.my_active_research, Some(None));
        let json = serde_json::to_string(&delta).unwrap();
        let decoded: game_core::StateDelta = serde_json::from_str(&json).unwrap();
        assert_eq!(
            decoded.my_active_research,
            Some(None),
            "Option<Option<T>> deve preservar Some(None) no round-trip JSON"
        );
        // Delta sem mudança deve omitir o campo -> None após desserialização.
        let delta_same = game_core::StateDelta::diff(&v1, &v1);
        let json_same = serde_json::to_string(&delta_same).unwrap();
        let decoded_same: game_core::StateDelta = serde_json::from_str(&json_same).unwrap();
        assert_eq!(decoded_same.my_active_research, None);
    }

    #[test]
    fn audit_world_50_real_capitals() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap();
        let world: World =
            serde_json::from_str(&std::fs::read_to_string(root.join("data/world.json")).unwrap())
                .unwrap();
        let scenario: Scenario = serde_json::from_str(
            &std::fs::read_to_string(root.join("data/scenario_world.json")).unwrap(),
        )
        .unwrap();
        let state = GameState::from_data(&world, &scenario).unwrap();
        let by_iso: std::collections::HashMap<&str, u32> = world
            .provinces
            .iter()
            .map(|p| (p.iso.as_str(), p.id))
            .collect();
        // Verifica capitais reais: Brasília (BR-DF), Washington (US-DC), Moscou (RU-MOS), Pequim (CN-BJ)
        for iso in ["BR-DF", "US-DC", "RU-MOS", "CN-BJ", "IN-DL", "AR-C"] {
            let pid = by_iso[iso];
            let p = &state.provinces[&pid];
            assert!(
                p.is_key_province && p.victory_points >= 5,
                "capital {iso} ({}) deve ser província-chave de 5 VP",
                p.name
            );
        }
    }
}
