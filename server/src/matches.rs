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

fn default_schema_version() -> u32 {
    CURRENT_SCHEMA_VERSION
}

/// Dados persistíveis de uma partida (versão de schema + estado + sessões + log de replay).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchRecord {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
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
        Arc::new(Self {
            id: record.id,
            name: record.name,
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
        tick_duration: Duration,
        accounts: Option<Arc<AccountStore>>,
        metrics: Option<Arc<Metrics>>,
    ) {
        let mut guard = self.tick_handle.lock().unwrap();
        if guard.is_some() {
            return;
        }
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
            room.start_loop(
                self.tick_duration,
                self.accounts.clone(),
                self.metrics.clone(),
            );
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
            state,
            tokens: BTreeMap::new(),
            replay_commands: Vec::new(),
        };
        let room = MatchRoom::from_record(record);
        if start_ticks {
            room.start_loop(
                self.tick_duration,
                self.accounts.clone(),
                self.metrics.clone(),
            );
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
}
