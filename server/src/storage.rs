//! Camada de persistência de partidas e contas.
//! - Quando `DATABASE_URL` está definido (postgres://...), grava snapshots JSONB no PostgreSQL
//!   usando o protocolo wire v3 nativo sobre TCP (suporta Trust, Cleartext, MD5 e SCRAM-SHA-256).
//! - Sem `DATABASE_URL`, usa snapshots JSON atômicos em disco (`data/saves/`).

use crate::crypto::{hex_encode, hmac_sha256, md5_hex, pbkdf2_hmac_sha256, random_bytes, sha256};
use crate::matches::MatchRecord;
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use std::path::{Path, PathBuf};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

#[async_trait]
pub trait Storage: Send + Sync {
    fn backend_name(&self) -> &'static str;
    async fn init(&self) -> Result<(), String>;
    async fn save_match(&self, record: &MatchRecord) -> Result<u64, String>;
    async fn load_matches(&self) -> Result<Vec<MatchRecord>, String>;
    async fn delete_match(&self, id: &str) -> Result<(), String>;
    async fn save_accounts_json(&self, json: &str) -> Result<(), String>;
    async fn load_accounts_json(&self) -> Result<Option<String>, String>;
}

// ---------- Fallback local: snapshots JSON atômicos em disco ----------

pub struct FileStorage {
    dir: PathBuf,
}

impl FileStorage {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn matches_dir(&self) -> PathBuf {
        self.dir.join("matches")
    }

    fn safe_filename(id: &str) -> String {
        id.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    }

    fn write_atomic(path: &Path, content: &[u8]) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("criar diretório: {e}"))?;
        }
        let suffix = hex_encode(&random_bytes::<6>());
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("snapshot");
        let tmp = path.with_file_name(format!("{file_name}.{suffix}.tmp"));
        {
            use std::io::Write as _;
            let mut f =
                std::fs::File::create(&tmp).map_err(|e| format!("criar temporário: {e}"))?;
            f.write_all(content)
                .map_err(|e| format!("gravar temporário: {e}"))?;
            f.sync_all()
                .map_err(|e| format!("sincronizar temporário: {e}"))?;
        }
        if let Err(first_err) = std::fs::rename(&tmp, path) {
            // No Windows, rename pode falhar se o destino já existe; substitui com fallback seguro.
            let _ = std::fs::remove_file(path);
            if let Err(e) = std::fs::rename(&tmp, path) {
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("renomear snapshot ({first_err} / {e})"));
            }
        }
        Ok(())
    }
}

#[async_trait]
impl Storage for FileStorage {
    fn backend_name(&self) -> &'static str {
        "file-json"
    }

    async fn init(&self) -> Result<(), String> {
        std::fs::create_dir_all(self.matches_dir())
            .map_err(|e| format!("erro criando pasta de saves: {e}"))
    }

    async fn save_match(&self, record: &MatchRecord) -> Result<u64, String> {
        let path = self
            .matches_dir()
            .join(format!("{}.json", Self::safe_filename(&record.id)));
        let data = serde_json::to_vec(record).map_err(|e| format!("serializar partida: {e}"))?;
        let size = data.len() as u64;
        tokio::task::spawn_blocking(move || Self::write_atomic(&path, &data))
            .await
            .map_err(|e| format!("join save_match: {e}"))??;
        Ok(size)
    }

    async fn load_matches(&self) -> Result<Vec<MatchRecord>, String> {
        let dir = self.matches_dir();
        tokio::task::spawn_blocking(move || {
            if !dir.exists() {
                return Ok(Vec::new());
            }
            let mut out = Vec::new();
            let entries =
                std::fs::read_dir(&dir).map_err(|e| format!("ler pasta de saves: {e}"))?;
            for entry in entries {
                let entry = entry.map_err(|e| format!("entrada de save: {e}"))?;
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| format!("ler {}: {e}", path.display()))?;
                let rec = crate::migrations::deserialize_and_migrate(&text)
                    .map_err(|e| format!("migrar {}: {e}", path.display()))?;
                out.push(rec);
            }
            out.sort_by(|a, b| a.id.cmp(&b.id));
            Ok(out)
        })
        .await
        .map_err(|e| format!("join load_matches: {e}"))?
    }

    async fn delete_match(&self, id: &str) -> Result<(), String> {
        let path = self
            .matches_dir()
            .join(format!("{}.json", Self::safe_filename(id)));
        tokio::task::spawn_blocking(move || {
            if path.exists() {
                std::fs::remove_file(&path).map_err(|e| format!("remover save: {e}"))?;
            }
            Ok(())
        })
        .await
        .map_err(|e| format!("join delete_match: {e}"))?
    }

    async fn save_accounts_json(&self, json: &str) -> Result<(), String> {
        let path = self.dir.join("accounts.json");
        let bytes = json.as_bytes().to_vec();
        tokio::task::spawn_blocking(move || Self::write_atomic(&path, &bytes))
            .await
            .map_err(|e| format!("join save_accounts: {e}"))?
    }

    async fn load_accounts_json(&self) -> Result<Option<String>, String> {
        let path = self.dir.join("accounts.json");
        tokio::task::spawn_blocking(move || {
            if !path.exists() {
                return Ok(None);
            }
            std::fs::read_to_string(&path)
                .map(Some)
                .map_err(|e| format!("ler contas: {e}"))
        })
        .await
        .map_err(|e| format!("join load_accounts: {e}"))?
    }
}

// ---------- PostgreSQL JSONB (protocolo wire v3 sobre TCP) ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PgConfig {
    pub user: String,
    pub password: String,
    pub host: String,
    pub port: u16,
    pub database: String,
}

impl PgConfig {
    pub fn parse_url(url: &str) -> Result<Self, String> {
        let rest = url
            .strip_prefix("postgres://")
            .or_else(|| url.strip_prefix("postgresql://"))
            .ok_or_else(|| {
                "DATABASE_URL deve começar com postgres:// ou postgresql://".to_string()
            })?;
        let rest = rest.split('?').next().unwrap_or(rest);
        let (auth_host, database) = rest
            .split_once('/')
            .ok_or_else(|| "DATABASE_URL sem nome do banco".to_string())?;
        let (auth, host_port) = match auth_host.rsplit_once('@') {
            Some((a, h)) => (Some(a), h),
            None => (None, auth_host),
        };
        let (user, password) = match auth {
            Some(a) => match a.split_once(':') {
                Some((u, p)) => (u.to_string(), p.to_string()),
                None => (a.to_string(), String::new()),
            },
            None => ("postgres".to_string(), String::new()),
        };
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (
                h.to_string(),
                p.parse::<u16>()
                    .map_err(|_| "porta inválida em DATABASE_URL".to_string())?,
            ),
            None => (host_port.to_string(), 5432),
        };
        if host.is_empty() || database.is_empty() {
            return Err("host ou banco vazio em DATABASE_URL".to_string());
        }
        Ok(Self {
            user,
            password,
            host,
            port,
            database: database.to_string(),
        })
    }
}

/// Protege strings arbitrárias (como JSON) em SQL usando dollar-quoting com tag aleatória.
pub fn pg_dollar_quote(s: &str) -> String {
    loop {
        let tag = format!("$gw_{}$", hex_encode(&random_bytes::<6>()));
        if !s.contains(&tag) {
            return format!("{tag}{s}{tag}");
        }
    }
}

pub struct PostgresStorage {
    cfg: PgConfig,
}

impl PostgresStorage {
    pub fn from_url(url: &str) -> Result<Self, String> {
        Ok(Self {
            cfg: PgConfig::parse_url(url)?,
        })
    }

    async fn query(&self, sql: &str) -> Result<Vec<Vec<Option<String>>>, String> {
        let addr = format!("{}:{}", self.cfg.host, self.cfg.port);
        let mut stream = TcpStream::connect(&addr)
            .await
            .map_err(|e| format!("conectar ao PostgreSQL ({addr}): {e}"))?;
        pg_handshake(&mut stream, &self.cfg).await?;
        let rows = pg_simple_query(&mut stream, sql).await?;
        // Terminate ('X')
        let _ = stream.write_all(&[b'X', 0, 0, 0, 4]).await;
        Ok(rows)
    }
}

async fn pg_read_msg<S: AsyncRead + Unpin>(stream: &mut S) -> Result<(u8, Vec<u8>), String> {
    let mut header = [0u8; 5];
    stream
        .read_exact(&mut header)
        .await
        .map_err(|e| format!("PG leitura cabeçalho: {e}"))?;
    let tag = header[0];
    let len = u32::from_be_bytes([header[1], header[2], header[3], header[4]]) as usize;
    if len < 4 {
        return Err("PG mensagem malformada".to_string());
    }
    let mut body = vec![0u8; len - 4];
    stream
        .read_exact(&mut body)
        .await
        .map_err(|e| format!("PG leitura corpo: {e}"))?;
    Ok((tag, body))
}

async fn pg_write_msg<S: AsyncWrite + Unpin>(
    stream: &mut S,
    tag: u8,
    body: &[u8],
) -> Result<(), String> {
    let len = (body.len() + 4) as u32;
    let mut buf = Vec::with_capacity(5 + body.len());
    buf.push(tag);
    buf.extend_from_slice(&len.to_be_bytes());
    buf.extend_from_slice(body);
    stream
        .write_all(&buf)
        .await
        .map_err(|e| format!("PG envio: {e}"))
}

fn pg_parse_error(body: &[u8]) -> String {
    let mut msg = String::new();
    let mut i = 0;
    while i < body.len() && body[i] != 0 {
        let code = body[i];
        i += 1;
        let end = body[i..]
            .iter()
            .position(|&b| b == 0)
            .map(|p| i + p)
            .unwrap_or(body.len());
        if code == b'M' {
            msg = String::from_utf8_lossy(&body[i..end]).to_string();
        }
        i = (end + 1).min(body.len());
    }
    if msg.is_empty() {
        "erro desconhecido do PostgreSQL".to_string()
    } else {
        msg
    }
}

async fn pg_handshake<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    cfg: &PgConfig,
) -> Result<(), String> {
    // StartupMessage: length(u32) + protocol 3.0 (196608) + params + 0
    let mut params = Vec::new();
    params.extend_from_slice(&196_608u32.to_be_bytes());
    for (k, v) in [
        ("user", cfg.user.as_str()),
        ("database", cfg.database.as_str()),
    ] {
        params.extend_from_slice(k.as_bytes());
        params.push(0);
        params.extend_from_slice(v.as_bytes());
        params.push(0);
    }
    params.push(0);
    let total_len = (params.len() + 4) as u32;
    let mut startup = Vec::with_capacity(4 + params.len());
    startup.extend_from_slice(&total_len.to_be_bytes());
    startup.extend_from_slice(&params);
    stream
        .write_all(&startup)
        .await
        .map_err(|e| format!("PG startup: {e}"))?;

    let mut scram_client_first_bare = String::new();
    let mut scram_expected_server_sig: Option<[u8; 32]> = None;

    loop {
        let (tag, body) = pg_read_msg(stream).await?;
        match tag {
            b'R' => {
                if body.len() < 4 {
                    return Err("PG Auth inválido".into());
                }
                let code = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                match code {
                    0 => {} // AuthenticationOk
                    3 => {
                        // CleartextPassword
                        let mut p = cfg.password.as_bytes().to_vec();
                        p.push(0);
                        pg_write_msg(stream, b'p', &p).await?;
                    }
                    5 => {
                        // MD5Password
                        if body.len() < 8 {
                            return Err("PG MD5 sem salt".into());
                        }
                        let mut first = Vec::new();
                        first.extend_from_slice(cfg.password.as_bytes());
                        first.extend_from_slice(cfg.user.as_bytes());
                        let h1 = md5_hex(&first);
                        let mut second = h1.into_bytes();
                        second.extend_from_slice(&body[4..8]);
                        let mut resp = format!("md5{}", md5_hex(&second)).into_bytes();
                        resp.push(0);
                        pg_write_msg(stream, b'p', &resp).await?;
                    }
                    10 => {
                        // SASL (SCRAM-SHA-256)
                        let nonce = hex_encode(&random_bytes::<18>());
                        scram_client_first_bare = format!("n=,r={nonce}");
                        let client_first = format!("n,,{scram_client_first_bare}");
                        let mut payload = Vec::new();
                        payload.extend_from_slice(b"SCRAM-SHA-256\0");
                        payload.extend_from_slice(&(client_first.len() as u32).to_be_bytes());
                        payload.extend_from_slice(client_first.as_bytes());
                        pg_write_msg(stream, b'p', &payload).await?;
                    }
                    11 => {
                        // SASLContinue
                        let server_first = String::from_utf8_lossy(&body[4..]).to_string();
                        let mut r_val = "";
                        let mut s_val = "";
                        let mut i_val = 4096u32;
                        for part in server_first.split(',') {
                            if let Some(v) = part.strip_prefix("r=") {
                                r_val = v;
                            } else if let Some(v) = part.strip_prefix("s=") {
                                s_val = v;
                            } else if let Some(v) = part.strip_prefix("i=") {
                                i_val = v.parse().unwrap_or(4096);
                            }
                        }
                        let salt = B64
                            .decode(s_val)
                            .map_err(|_| "SCRAM salt inválido".to_string())?;
                        let salted = pbkdf2_hmac_sha256(cfg.password.as_bytes(), &salt, i_val);
                        let client_key = hmac_sha256(&salted, b"Client Key");
                        let stored_key = sha256(&client_key);
                        let client_final_no_proof = format!("c=biws,r={r_val}");
                        let auth_msg = format!(
                            "{scram_client_first_bare},{server_first},{client_final_no_proof}"
                        );
                        let client_sig = hmac_sha256(&stored_key, auth_msg.as_bytes());
                        let mut proof = [0u8; 32];
                        for idx in 0..32 {
                            proof[idx] = client_key[idx] ^ client_sig[idx];
                        }
                        let server_key = hmac_sha256(&salted, b"Server Key");
                        scram_expected_server_sig =
                            Some(hmac_sha256(&server_key, auth_msg.as_bytes()));
                        let final_msg = format!("{client_final_no_proof},p={}", B64.encode(proof));
                        pg_write_msg(stream, b'p', final_msg.as_bytes()).await?;
                    }
                    12 => {
                        // SASLFinal
                        let server_final = String::from_utf8_lossy(&body[4..]);
                        if let (Some(expected), Some(v)) =
                            (scram_expected_server_sig, server_final.strip_prefix("v="))
                        {
                            let got = B64.decode(v).unwrap_or_default();
                            if got != expected {
                                return Err("Assinatura SCRAM do servidor inválida".into());
                            }
                        }
                    }
                    other => return Err(format!("Método de auth PG não suportado: {other}")),
                }
            }
            b'Z' => return Ok(()), // ReadyForQuery
            b'E' => return Err(pg_parse_error(&body)),
            b'S' | b'K' | b'N' => {} // ParameterStatus, BackendKeyData, NoticeResponse
            _ => {}
        }
    }
}

async fn pg_simple_query<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    sql: &str,
) -> Result<Vec<Vec<Option<String>>>, String> {
    let mut payload = sql.as_bytes().to_vec();
    payload.push(0);
    pg_write_msg(stream, b'Q', &payload).await?;

    let mut rows = Vec::new();
    let mut err: Option<String> = None;
    loop {
        let (tag, body) = pg_read_msg(stream).await?;
        match tag {
            b'D' => {
                if body.len() < 2 {
                    continue;
                }
                let cols = u16::from_be_bytes([body[0], body[1]]) as usize;
                let mut pos = 2;
                let mut row = Vec::with_capacity(cols);
                for _ in 0..cols {
                    if pos + 4 > body.len() {
                        break;
                    }
                    let clen = i32::from_be_bytes([
                        body[pos],
                        body[pos + 1],
                        body[pos + 2],
                        body[pos + 3],
                    ]);
                    pos += 4;
                    if clen < 0 {
                        row.push(None);
                    } else {
                        let clen = clen as usize;
                        let end = (pos + clen).min(body.len());
                        row.push(Some(String::from_utf8_lossy(&body[pos..end]).to_string()));
                        pos = end;
                    }
                }
                rows.push(row);
            }
            b'E' => err = Some(pg_parse_error(&body)),
            b'Z' => {
                return match err {
                    Some(e) => Err(e),
                    None => Ok(rows),
                };
            }
            _ => {}
        }
    }
}

#[async_trait]
impl Storage for PostgresStorage {
    fn backend_name(&self) -> &'static str {
        "postgres-jsonb"
    }

    async fn init(&self) -> Result<(), String> {
        let schema = include_str!("../schema.sql");
        self.query(schema).await?;
        Ok(())
    }

    async fn save_match(&self, record: &MatchRecord) -> Result<u64, String> {
        let state_json =
            serde_json::to_string(&record.state).map_err(|e| format!("serializar estado: {e}"))?;
        let tokens_json =
            serde_json::to_string(&record.tokens).map_err(|e| format!("serializar tokens: {e}"))?;
        let replay_json = serde_json::to_string(&record.replay_commands)
            .map_err(|e| format!("serializar replay: {e}"))?;
        let bots_json = serde_json::to_string(&record.bot_players)
            .map_err(|e| format!("serializar bots: {e}"))?;
        let vp_json = serde_json::to_string(&record.vp_history)
            .map_err(|e| format!("serializar histórico de VP: {e}"))?;
        let total_bytes = (state_json.len()
            + tokens_json.len()
            + replay_json.len()
            + bots_json.len()
            + vp_json.len()) as u64;
        let sql = format!(
            "INSERT INTO matches (id, name, schema_version, tick_ms, scenario, bot_players, state, tokens, replay_commands, vp_history, updated_at) \
             VALUES ({id}, {name}, {ver}, {tick_ms}, {scenario}, {bots}::jsonb, {state}::jsonb, {tokens}::jsonb, {replay}::jsonb, {vp}::jsonb, NOW()) \
             ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, schema_version = EXCLUDED.schema_version, \
             tick_ms = EXCLUDED.tick_ms, scenario = EXCLUDED.scenario, bot_players = EXCLUDED.bot_players, \
             state = EXCLUDED.state, tokens = EXCLUDED.tokens, \
             replay_commands = EXCLUDED.replay_commands, vp_history = EXCLUDED.vp_history, updated_at = NOW();",
            id = pg_dollar_quote(&record.id),
            name = pg_dollar_quote(&record.name),
            ver = record.schema_version,
            tick_ms = record.tick_ms,
            scenario = pg_dollar_quote(&record.scenario),
            bots = pg_dollar_quote(&bots_json),
            state = pg_dollar_quote(&state_json),
            tokens = pg_dollar_quote(&tokens_json),
            replay = pg_dollar_quote(&replay_json),
            vp = pg_dollar_quote(&vp_json),
        );
        self.query(&sql).await?;
        Ok(total_bytes)
    }

    async fn load_matches(&self) -> Result<Vec<MatchRecord>, String> {
        let rows = self
            .query(
                "SELECT id, name, schema_version, tick_ms, scenario, bot_players::text, state::text, tokens::text, replay_commands::text, vp_history::text \
                 FROM matches ORDER BY id;",
            )
            .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            if row.len() < 10 {
                continue;
            }
            let id = row[0].clone().unwrap_or_default();
            let name = row[1].clone().unwrap_or_default();
            let schema_version: u32 = row[2].as_deref().and_then(|s| s.parse().ok()).unwrap_or(1);
            let tick_ms: u64 = row[3]
                .as_deref()
                .and_then(|s| s.parse().ok())
                .unwrap_or(crate::matches::DEFAULT_TICK_MS);
            let scenario = row[4]
                .clone()
                .unwrap_or_else(|| "south_america".to_string());
            let bots_val: serde_json::Value =
                serde_json::from_str(row[5].as_deref().unwrap_or("[]"))
                    .map_err(|e| format!("bot_players inválido no PG para {id}: {e}"))?;
            let state_val: serde_json::Value =
                serde_json::from_str(row[6].as_deref().unwrap_or("{}"))
                    .map_err(|e| format!("estado inválido no PG para {id}: {e}"))?;
            let tokens_val: serde_json::Value =
                serde_json::from_str(row[7].as_deref().unwrap_or("{}"))
                    .map_err(|e| format!("tokens inválidos no PG para {id}: {e}"))?;
            let replay_val: serde_json::Value =
                serde_json::from_str(row[8].as_deref().unwrap_or("[]"))
                    .map_err(|e| format!("replay inválido no PG para {id}: {e}"))?;
            let vp_val: serde_json::Value = serde_json::from_str(row[9].as_deref().unwrap_or("{}"))
                .map_err(|e| format!("histórico de VP inválido no PG para {id}: {e}"))?;
            let combined = serde_json::json!({
                "schema_version": schema_version,
                "id": id,
                "name": name,
                "tick_ms": tick_ms,
                "scenario": scenario,
                "bot_players": bots_val,
                "state": state_val,
                "tokens": tokens_val,
                "replay_commands": replay_val,
                "vp_history": vp_val,
            })
            .to_string();
            let rec = crate::migrations::deserialize_and_migrate(&combined)
                .map_err(|e| format!("migrar registro PG {id}: {e}"))?;
            out.push(rec);
        }
        Ok(out)
    }

    async fn delete_match(&self, id: &str) -> Result<(), String> {
        let sql = format!("DELETE FROM matches WHERE id = {};", pg_dollar_quote(id));
        self.query(&sql).await?;
        Ok(())
    }

    async fn save_accounts_json(&self, json: &str) -> Result<(), String> {
        let sql = format!(
            "INSERT INTO accounts (username, password_hash, data, updated_at) \
             VALUES ('__store__', '', {data}::jsonb, NOW()) \
             ON CONFLICT (username) DO UPDATE SET data = EXCLUDED.data, updated_at = NOW();",
            data = pg_dollar_quote(json),
        );
        self.query(&sql).await?;
        Ok(())
    }

    async fn load_accounts_json(&self) -> Result<Option<String>, String> {
        let rows = self
            .query("SELECT data::text FROM accounts WHERE username = '__store__';")
            .await?;
        Ok(rows
            .into_iter()
            .next()
            .and_then(|r| r.into_iter().next())
            .flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matches::MatchManager;
    use game_core::{
        tick, Command, GameConfig, Neighbor, Resources, Scenario, ScenarioPlayer, Terrain,
        UnitKind, World, WorldProvince,
    };
    use std::time::Duration;

    fn sample_world() -> (World, Scenario) {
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
                ScenarioPlayer {
                    id: 1,
                    name: "J1".into(),
                    provinces: vec!["BRA".into()],
                    capital: None,
                    starting_units: vec![],
                    starting_unit_models: Vec::new(),
                    research_speed_pct: 100,
                    starting_techs: vec![],
                    resource_multipliers: None,
                },
                ScenarioPlayer {
                    id: 2,
                    name: "J2".into(),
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

    #[tokio::test]
    async fn reiniciar_servidor_retoma_partida_do_mesmo_ponto() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "guerra_mundial_test_{}",
            hex_encode(&random_bytes::<6>())
        ));
        let storage = FileStorage::new(&tmp_dir);
        storage.init().await.unwrap();

        let (w, sc) = sample_world();
        let mgr1 = MatchManager::new(
            w.clone(),
            sc.clone(),
            GameConfig::default(),
            Duration::from_secs(1),
            None,
            None,
        );
        let room = mgr1
            .create_match(Some("persist-1".into()), Some("Campanha".into()), false)
            .unwrap();
        let joined = room.join(Some(1), Some("comandante".into()), None).unwrap();
        room.apply_authenticated(
            &joined.token,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        )
        .unwrap();
        {
            let mut g = room.state.lock().unwrap();
            for _ in 0..7 {
                tick(&mut g);
            }
        }
        storage.save_match(&room.to_record()).await.unwrap();
        drop(mgr1);

        // Simula reinício do servidor com um novo MatchManager carregando do Storage.
        let mgr2 = MatchManager::new(
            w,
            sc,
            GameConfig::default(),
            Duration::from_secs(1),
            None,
            None,
        );
        let loaded = storage.load_matches().await.unwrap();
        assert_eq!(loaded.len(), 1);
        for rec in loaded {
            mgr2.load_record(rec, false);
        }

        let resumed = mgr2.get("persist-1").unwrap();
        assert_eq!(resumed.state.lock().unwrap().tick, 7);
        assert_eq!(resumed.state.lock().unwrap().units.len(), 1);
        let sess = resumed.authenticate(&joined.token).unwrap();
        assert_eq!(sess.player_id, 1);
        assert_eq!(sess.account.as_deref(), Some("comandante"));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn parse_database_url_postgres() {
        let cfg = PgConfig::parse_url("postgres://admin:s3nh4@db.local:5433/guerra").unwrap();
        assert_eq!(cfg.user, "admin");
        assert_eq!(cfg.password, "s3nh4");
        assert_eq!(cfg.host, "db.local");
        assert_eq!(cfg.port, 5433);
        assert_eq!(cfg.database, "guerra");
    }

    #[tokio::test]
    async fn protocolo_wire_postgres_handshake_e_select() {
        let (mut client, mut server) = tokio::io::duplex(4096);
        let cfg = PgConfig::parse_url("postgres://u:p@localhost:5432/db").unwrap();

        let server_task = tokio::spawn(async move {
            // Lê StartupMessage
            let mut len_buf = [0u8; 4];
            server.read_exact(&mut len_buf).await.unwrap();
            let len = u32::from_be_bytes(len_buf) as usize;
            let mut rest = vec![0u8; len - 4];
            server.read_exact(&mut rest).await.unwrap();
            // Responde AuthenticationOk + ReadyForQuery
            pg_write_msg(&mut server, b'R', &0u32.to_be_bytes())
                .await
                .unwrap();
            pg_write_msg(&mut server, b'Z', b"I").await.unwrap();

            // Lê SimpleQuery
            let (tag, _q) = pg_read_msg(&mut server).await.unwrap();
            assert_eq!(tag, b'Q');
            // Envia 1 DataRow com 1 coluna "ok_json" + ReadyForQuery
            let mut row = Vec::new();
            row.extend_from_slice(&1u16.to_be_bytes());
            let val = b"{\"tick\":42}";
            row.extend_from_slice(&(val.len() as i32).to_be_bytes());
            row.extend_from_slice(val);
            pg_write_msg(&mut server, b'D', &row).await.unwrap();
            pg_write_msg(&mut server, b'Z', b"I").await.unwrap();
        });

        pg_handshake(&mut client, &cfg).await.unwrap();
        let rows = pg_simple_query(&mut client, "SELECT state::text FROM matches;")
            .await
            .unwrap();
        server_task.await.unwrap();
        assert_eq!(rows, vec![vec![Some("{\"tick\":42}".to_string())]]);
    }

    #[tokio::test]
    async fn e3_campanha_48_horas_sobrevive_a_reinicios_sem_perda() {
        // 48 horas simuladas a 1 tick/s = 172.800 ticks, com 3 reinícios completos do servidor.
        const HOURS_48_TICKS: u64 = 48 * 3600;
        const SEGMENT_TICKS: u64 = HOURS_48_TICKS / 3; // 57.600 ticks (16h) por segmento

        let tmp_dir = std::env::temp_dir().join(format!(
            "guerra_mundial_48h_{}",
            hex_encode(&random_bytes::<6>())
        ));
        let storage = FileStorage::new(&tmp_dir);
        storage.init().await.unwrap();

        let inc = Resources {
            money: 50,
            metal: 5,
            oil: 2,
        };
        // Mundo com 2 continentes (P1<->P2 e P3<->P4) para campanha longa de 48h com atividade real sem eliminação precoce.
        let w = World {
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
                    name: "Uruguai".into(),
                    iso: "URY".into(),
                    country: "URY".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![Neighbor {
                        id: 1,
                        km: 300,
                        sea: false,
                    }],
                    income: inc,
                },
                WorldProvince {
                    id: 3,
                    name: "Argentina".into(),
                    iso: "ARG".into(),
                    country: "ARG".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![Neighbor {
                        id: 4,
                        km: 300,
                        sea: false,
                    }],
                    income: inc,
                },
                WorldProvince {
                    id: 4,
                    name: "Chile".into(),
                    iso: "CHL".into(),
                    country: "CHL".into(),
                    terrain: Terrain::Mountain,
                    is_sea: false,
                    neighbors: vec![Neighbor {
                        id: 3,
                        km: 300,
                        sea: false,
                    }],
                    income: inc,
                },
            ],
        };
        let sc = Scenario {
            victory_points_target: Some(999),
            key_provinces: vec!["BRA".into(), "ARG".into()],
            players: vec![
                ScenarioPlayer {
                    id: 1,
                    name: "J1".into(),
                    provinces: vec!["BRA".into()],
                    capital: None,
                    starting_units: vec![UnitKind::Infantry],
                    starting_unit_models: Vec::new(),
                    research_speed_pct: 100,
                    starting_techs: vec![],
                    resource_multipliers: None,
                },
                ScenarioPlayer {
                    id: 2,
                    name: "J2".into(),
                    provinces: vec!["ARG".into()],
                    capital: None,
                    starting_units: vec![UnitKind::Infantry],
                    starting_unit_models: Vec::new(),
                    research_speed_pct: 100,
                    starting_techs: vec![],
                    resource_multipliers: None,
                },
            ],
        };

        let mgr = MatchManager::new(
            w.clone(),
            sc.clone(),
            GameConfig::default(),
            Duration::from_secs(1),
            None,
            None,
        );
        let room = mgr
            .create_match_full(
                Some("campanha-48h".into()),
                Some("Campanha 48 Horas".into()),
                Some(1),
                None,
                true,
                false,
            )
            .unwrap();
        // Jogador 1 humano entra; Jogador 2 permanece como Bot.
        let j1 = room.join(Some(1), Some("marechal".into()), None).unwrap();
        room.apply_authenticated(
            &j1.token,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        )
        .unwrap();
        storage.save_match(&room.to_record()).await.unwrap();
        drop(mgr);

        let mut current_tick = 0u64;
        for restart_idx in 0..3 {
            // Reinicia o servidor (novo MatchManager) carregando exclusivamente do disco.
            let mgr_reloaded = MatchManager::new(
                w.clone(),
                sc.clone(),
                GameConfig::default(),
                Duration::from_secs(1),
                None,
                None,
            );
            let loaded = storage.load_matches().await.unwrap();
            assert_eq!(loaded.len(), 1);
            for rec in loaded {
                mgr_reloaded.load_record(rec, false);
            }
            let r = mgr_reloaded.get("campanha-48h").unwrap();
            assert_eq!(r.state.lock().unwrap().tick, current_tick);
            assert!(r.authenticate(&j1.token).is_some());
            assert!(r.bot_players.lock().unwrap().contains(&2));

            // Avança 16 horas simuladas (57.600 ticks), aplicando ordens ocasionais do bot.
            {
                let mut g = r.state.lock().unwrap();
                for step in 0..SEGMENT_TICKS {
                    if step % 1800 == 0 {
                        let cmds = game_core::decide_bot_commands(&g, 2);
                        for cmd in cmds {
                            let _ = game_core::apply(&mut g, 2, cmd);
                        }
                    }
                    tick(&mut g);
                }
            }
            current_tick += SEGMENT_TICKS;
            let hash_before = game_core::state_hash(&r.state.lock().unwrap());
            storage.save_match(&r.to_record()).await.unwrap();
            drop(mgr_reloaded);

            // Recarrega imediatamente e confere integridade bit-a-bit via hash canônico.
            let check_loaded = storage.load_matches().await.unwrap();
            let hash_after = game_core::state_hash(&check_loaded[0].state);
            assert_eq!(
                hash_before,
                hash_after,
                "hash deve ser idêntico após reinício #{}",
                restart_idx + 1
            );
            assert_eq!(check_loaded[0].state.tick, current_tick);
        }

        assert_eq!(current_tick, HOURS_48_TICKS);
        let final_loaded = storage.load_matches().await.unwrap();
        assert_eq!(final_loaded[0].state.tick, 172_800);
        assert!(final_loaded[0].tokens.contains_key(&j1.token));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
