use crate::accounts::AccountStore;
use crate::crypto::{random_bytes, random_token};
use crate::metrics::Metrics;
use crate::migrations::CURRENT_SCHEMA_VERSION;
use game_core::{
    apply, state_hash, tick, Command, CommandError, GameConfig, GameState, MatchReplay, PlayerId,
    RecordedCommand, Scenario, World,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSession {
    pub player_id: PlayerId,
    pub player_name: String,
    #[serde(default)]
    pub account: Option<String>,
}

pub const DEFAULT_TICK_MS: u64 = 1000;

/// Converte um multiplicador de velocidade (1x, 2x, 5x, 10x) em duração de tick (ms).
pub fn tick_ms_for_speed(speed: u32) -> Result<u64, String> {
    match speed {
        1 => Ok(1000),
        2 => Ok(500),
        5 => Ok(200),
        10 => Ok(100),
        other => Err(format!(
            "Velocidade inválida: {other}x (valores suportados: 1, 2, 5 ou 10)"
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

/// Dados persistíveis de uma partida (versão de schema + velocidade + estado + sessões + log de replay).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchRecord {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default = "default_tick_ms")]
    pub tick_ms: u64,
    pub state: GameState,
    pub tokens: BTreeMap<String, PlayerSession>,
    #[serde(default)]
    pub replay_commands: Vec<RecordedCommand>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MatchSummary {
    pub id: String,
    pub name: String,
    pub tick: u64,
    pub tick_ms: u64,
    pub speed: u32,
    pub finished: bool,
    pub winner: Option<PlayerId>,
    pub players: Vec<PlayerSlotInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerSlotInfo {
    pub id: PlayerId,
    pub name: String,
    pub claimed: bool,
    pub account: Option<String>,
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
    pub tick_ms: u64,
    pub state: Arc<Mutex<GameState>>,
    pub tokens: Arc<Mutex<BTreeMap<String, PlayerSession>>>,
    pub replay_commands: Arc<Mutex<Vec<RecordedCommand>>>,
    pub tx: broadcast::Sender<MatchEvent>,
    tick_handle: Mutex<Option<JoinHandle<()>>>,
    result_recorded: AtomicBool,
}

impl MatchRoom {
    pub fn from_record(record: MatchRecord) -> Arc<Self> {
        let already_finished = record.state.finished;
        let (tx, _) = broadcast::channel(64);
        let tick_ms = record.tick_ms.max(10);
        Arc::new(Self {
            id: record.id,
            name: record.name,
            tick_ms,
            state: Arc::new(Mutex::new(record.state)),
            tokens: Arc::new(Mutex::new(record.tokens)),
            replay_commands: Arc::new(Mutex::new(record.replay_commands)),
            tx,
            tick_handle: Mutex::new(None),
            result_recorded: AtomicBool::new(already_finished),
        })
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
        let tick_duration = Duration::from_millis(self.tick_ms.max(10));
        let room = Arc::clone(self);
        let handle = tokio::spawn(async move {
            let mut interval = tokio::time::interval(tick_duration);
            loop {
                interval.tick().await;
                let t0 = Instant::now();
                let finished_winner = {
                    let mut g = room.state.lock().unwrap();
                    tick(&mut g);
                    if g.finished {
                        Some(g.winner)
                    } else {
                        None
                    }
                };
                if let Some(ref m) = metrics {
                    m.record_tick(&room.id, t0.elapsed(), tick_duration);
                }
                if let Some(winner_pid) = finished_winner {
                    if !room.result_recorded.swap(true, Ordering::SeqCst) {
                        if let Some(ref acc_store) = accounts {
                            let tokens = room.tokens.lock().unwrap();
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
                }
                let _ = room.tx.send(MatchEvent::Tick);
            }
        });
        *guard = Some(handle);
    }

    pub fn stop_loop(&self) {
        if let Some(handle) = self.tick_handle.lock().unwrap().take() {
            handle.abort();
        }
    }

    pub fn to_record(&self) -> MatchRecord {
        MatchRecord {
            schema_version: CURRENT_SCHEMA_VERSION,
            id: self.id.clone(),
            name: self.name.clone(),
            tick_ms: self.tick_ms,
            state: self.state.lock().unwrap().clone(),
            tokens: self.tokens.lock().unwrap().clone(),
            replay_commands: self.replay_commands.lock().unwrap().clone(),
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
        let players = g
            .players
            .values()
            .map(|p| {
                let sess = tokens.values().find(|s| s.player_id == p.id);
                PlayerSlotInfo {
                    id: p.id,
                    name: p.name.clone(),
                    claimed: sess.is_some(),
                    account: sess.and_then(|s| s.account.clone()),
                }
            })
            .collect();
        MatchSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            tick: g.tick,
            tick_ms: self.tick_ms,
            speed: speed_for_tick_ms(self.tick_ms),
            finished: g.finished,
            winner: g.winner,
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
        let token = random_token();
        tokens.insert(
            token.clone(),
            PlayerSession {
                player_id: target_id,
                player_name: player_name.clone(),
                account,
            },
        );
        Ok(JoinResponse {
            match_id: self.id.clone(),
            player_id: target_id,
            player_name,
            token,
        })
    }
}

pub struct MatchManager {
    rooms: Mutex<BTreeMap<String, Arc<MatchRoom>>>,
    world: Arc<World>,
    scenario: Arc<Scenario>,
    config: GameConfig,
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
        Self {
            rooms: Mutex::new(BTreeMap::new()),
            world: Arc::new(world),
            scenario: Arc::new(scenario),
            config,
            tick_duration,
            accounts,
            metrics,
        }
    }

    pub fn load_record(&self, record: MatchRecord, start_ticks: bool) -> Arc<MatchRoom> {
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

    pub fn create_match(
        &self,
        id: Option<String>,
        name: Option<String>,
        start_ticks: bool,
    ) -> Result<Arc<MatchRoom>, String> {
        let default_ms = (self.tick_duration.as_millis() as u64).max(10);
        self.create_match_with_tick_ms(id, name, default_ms, start_ticks)
    }

    pub fn create_match_with_speed(
        &self,
        id: Option<String>,
        name: Option<String>,
        speed: u32,
        start_ticks: bool,
    ) -> Result<Arc<MatchRoom>, String> {
        let tick_ms = tick_ms_for_speed(speed)?;
        self.create_match_with_tick_ms(id, name, tick_ms, start_ticks)
    }

    fn create_match_with_tick_ms(
        &self,
        id: Option<String>,
        name: Option<String>,
        tick_ms: u64,
        start_ticks: bool,
    ) -> Result<Arc<MatchRoom>, String> {
        let seed = u64::from_le_bytes(random_bytes::<8>());
        let state =
            GameState::from_data_with_config(&self.world, &self.scenario, self.config.clone())?
                .with_seed(seed);
        let match_id = id.unwrap_or_else(|| format!("m-{}", &random_token()[..8]));
        let match_name = name.unwrap_or_else(|| format!("Operação {}", match_id.to_uppercase()));
        let record = MatchRecord {
            schema_version: CURRENT_SCHEMA_VERSION,
            id: match_id.clone(),
            name: match_name,
            tick_ms: tick_ms.max(10),
            state,
            tokens: BTreeMap::new(),
            replay_commands: Vec::new(),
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

    pub fn get(&self, id: &str) -> Option<Arc<MatchRoom>> {
        self.rooms.lock().unwrap().get(id).cloned()
    }

    pub fn list(&self) -> Vec<MatchSummary> {
        self.rooms
            .lock()
            .unwrap()
            .values()
            .map(|r| r.summary())
            .collect()
    }

    pub fn count(&self) -> usize {
        self.rooms.lock().unwrap().len()
    }

    pub fn all_records(&self) -> Vec<MatchRecord> {
        self.rooms
            .lock()
            .unwrap()
            .values()
            .map(|r| r.to_record())
            .collect()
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
            players: vec![
                game_core::ScenarioPlayer {
                    id: 1,
                    name: "Jogador 1".into(),
                    provinces: vec!["BRA".into()],
                },
                game_core::ScenarioPlayer {
                    id: 2,
                    name: "Jogador 2".into(),
                    provinces: vec!["ARG".into()],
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
        assert!(tick_ms_for_speed(3).is_err());
        assert_eq!(speed_for_tick_ms(1000), 1);
        assert_eq!(speed_for_tick_ms(200), 5);
        assert_eq!(speed_for_tick_ms(100), 10);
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
                state,
                tokens: BTreeMap::new(),
                replay_commands: Vec::new(),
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
}
