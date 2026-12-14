mod duel;

use super::{error, require_admin, ApiError, Metrics, Profile};
use crate::AppState;
use axum::{
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::{
    net::SocketAddr,
    path::PathBuf,
    process::Stdio,
    sync::{Mutex, OnceLock},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::oneshot,
};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    epochs: u32,
    population: u32,
    pairs: u32,
    ticks: u32,
    validation_ticks: u32,
    seed_profile: Option<Profile>,
    specialist_side: Option<u8>,
}

impl Settings {
    fn valid(&self) -> bool {
        self.seed_profile.as_ref().is_none_or(Profile::is_valid)
            && self
                .specialist_side
                .is_none_or(|side| side <= 1 && self.seed_profile.is_some())
            && (1..=12).contains(&self.epochs)
            && (2..=8).contains(&self.population)
            && (1..=4).contains(&self.pairs)
            && (500..=50000).contains(&self.ticks)
            && (self.ticks..=100000).contains(&self.validation_ticks)
            && u64::from(self.epochs)
                * u64::from(self.population)
                * u64::from(self.pairs)
                * if self.specialist_side.is_some() { 1 } else { 2 }
                * u64::from(self.ticks)
                <= 6_000_000
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Running,
    Cancelling,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Clone, Serialize, Deserialize)]
struct Epoch {
    epoch: u32,
    total: u32,
    elapsed: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    speed_x: Option<f64>,
    metrics: Metrics,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    candidates: Vec<Candidate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    strategy: Option<serde_json::Value>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Candidate {
    index: u32,
    selected: bool,
    comparison: Verdict,
    #[serde(default)]
    criterion: Option<String>,
    changes: std::collections::BTreeMap<String, [i32; 2]>,
    metrics: Metrics,
    matches: Vec<CandidateMatch>,
}

#[derive(Clone, Serialize, Deserialize)]
struct CandidateMatch {
    side: u8,
    outcome: i8,
    finished: bool,
    ticks: u64,
    vp_margin: i64,
}

#[derive(Clone, Serialize, Deserialize)]
struct ComparisonSide {
    #[serde(flatten)]
    metrics: Metrics,
    declared_wins: u32,
    declared_losses: u32,
    tick_limits: u32,
    #[serde(default)]
    mean_hp_margin: Option<f64>,
    mean_win_ticks: Option<f64>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Verdict {
    Better,
    Equal,
    Worse,
}

#[derive(Clone, Serialize, Deserialize)]
struct Comparison {
    initial: ComparisonSide,
    #[serde(rename = "final")]
    final_profile: ComparisonSide,
    verdict: Verdict,
    #[serde(default)]
    criterion: Option<String>,
    same_weights: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct ResultData {
    profile: Profile,
    #[serde(default)]
    specialist_side: Option<u8>,
    total: u32,
    accepted: u64,
    rejected: u64,
    elapsed: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    comparison: Option<Comparison>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    strategy: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum Event {
    Epoch(Epoch),
    Done(Box<ResultData>),
    Cancelled,
}

#[derive(Clone, Serialize, Deserialize)]
struct Report {
    status: Status,
    epochs: u32,
    history: Vec<Epoch>,
    result: Option<ResultData>,
    message: Option<String>,
}

#[derive(Default)]
struct Training {
    report: Option<Report>,
    cancel: Option<oneshot::Sender<()>>,
    duel: Option<duel::Report>,
}

fn report_path() -> PathBuf {
    super::settings_path().with_file_name("bot-training.local.json")
}

fn training() -> &'static Mutex<Training> {
    static TRAINING: OnceLock<Mutex<Training>> = OnceLock::new();
    TRAINING.get_or_init(|| {
        let report = std::fs::read(report_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Report>(&bytes).ok());
        Mutex::new(Training {
            report,
            cancel: None,
            duel: None,
        })
    })
}

fn local_admin(headers: &HeaderMap, state: &AppState, peer: SocketAddr) -> Result<(), ApiError> {
    let local_host = headers
        .get(axum::http::header::HOST)
        .and_then(|host| host.to_str().ok())
        .and_then(|host| host.parse::<axum::http::uri::Authority>().ok())
        .is_some_and(|host| matches!(host.host(), "localhost" | "127.0.0.1" | "[::1]"));
    if state.admin_token.is_none() && !(peer.ip().is_loopback() && local_host) {
        return Err(error(
            StatusCode::FORBIDDEN,
            "Treinamento sem token disponível somente no servidor local.",
        ));
    }
    require_admin(headers, state)
}

fn unavailable() -> ApiError {
    error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Treinamento indisponível.",
    )
}

fn simulator_executable() -> Result<PathBuf, ApiError> {
    let executable = std::env::var_os("BOT_TRAIN_SIMULATOR")
        .map_or_else(
            || {
                std::env::current_exe().map(|path| {
                    path.with_file_name(format!("bot_sim{}", std::env::consts::EXE_SUFFIX))
                })
            },
            |path| Ok(PathBuf::from(path)),
        )
        .map_err(|_| unavailable())?;
    if !executable.is_file() {
        return Err(error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Compile o executável bot_sim ao lado do servidor.",
        ));
    }
    Ok(executable)
}

fn prepare(settings: &Settings) -> Result<Command, ApiError> {
    let executable = simulator_executable()?;
    let python = std::env::var_os("BOT_TRAIN_PYTHON").unwrap_or_else(|| {
        if cfg!(windows) {
            "python".into()
        } else {
            "python3".into()
        }
    });
    let mut command = Command::new(python);
    command
        .args(["-X", "utf8", "-u", "tools/train_bot.py", "--simulator"])
        .arg(executable)
        .args([
            "--json-events",
            "--workers",
            "1",
            "--epochs",
            &settings.epochs.to_string(),
            "--population",
            &settings.population.to_string(),
            "--pairs",
            &settings.pairs.to_string(),
            "--ticks",
            &settings.ticks.to_string(),
            "--validation-ticks",
            &settings.validation_ticks.to_string(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(true);
    if let Some(side) = settings.specialist_side {
        command.args(["--specialist-side", &side.to_string()]);
    }
    #[cfg(windows)]
    command.creation_flags(0x0800_0000 | 0x0000_4000); // Sem janela, prioridade abaixo da normal.
    Ok(command)
}

fn record_epoch(epoch: Epoch) {
    if let Ok(mut job) = training().lock() {
        if let Some(report) = &mut job.report {
            if report.history.len() < report.epochs as usize {
                report.history.push(epoch);
            }
        }
    }
}

fn finish(outcome: Result<Option<ResultData>, String>) {
    let Ok(mut job) = training().lock() else {
        return;
    };
    job.cancel = None;
    let Some(report) = &mut job.report else {
        return;
    };
    if report.status == Status::Cancelling {
        report.status = Status::Cancelled;
    } else {
        match outcome {
            Ok(Some(result)) => {
                report.status = Status::Completed;
                report.result = Some(result);
            }
            Ok(None) => report.status = Status::Cancelled,
            Err(message) => {
                report.status = Status::Failed;
                report.message = Some(message);
            }
        }
    }
    let path = report_path();
    let temp = path.with_extension("tmp");
    let saved = serde_json::to_vec(report)
        .map_err(std::io::Error::other)
        .and_then(|bytes| std::fs::write(&temp, bytes))
        .and_then(|()| std::fs::rename(&temp, &path));
    if let Err(err) = saved {
        let _ = std::fs::remove_file(temp);
        tracing::warn!(error = %err, "falha ao salvar relatório de treinamento");
    }
}

async fn observe(
    mut child: tokio::process::Child,
    mut cancel: oneshot::Receiver<()>,
    seed_profile: Option<Profile>,
) {
    let Some(stdout) = child.stdout.take() else {
        finish(Err("Saída do treinador indisponível.".into()));
        return;
    };
    let mut stdin = child.stdin.take();
    let mut seed = match serde_json::to_vec(&seed_profile) {
        Ok(seed) => seed,
        Err(_) => {
            finish(Err("Não foi possível preparar o perfil inicial.".into()));
            return;
        }
    };
    seed.push(b'\n');
    if let Some(input) = &mut stdin {
        if input.write_all(&seed).await.is_err() {
            finish(Err(
                "Não foi possível enviar o perfil inicial ao treinador.".into(),
            ));
            return;
        }
    }
    let mut lines = BufReader::new(stdout).lines();
    let mut result = None;
    let mut cancelling = false;
    loop {
        tokio::select! {
            _ = &mut cancel, if !cancelling => {
                cancelling = true;
                drop(stdin.take());
            }
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { break };
                match serde_json::from_str::<Event>(&line) {
                    Ok(Event::Epoch(epoch)) => record_epoch(epoch),
                    Ok(Event::Done(done)) if done.profile.is_valid() => result = Some(*done),
                    _ => {}
                }
            }
        }
    }
    let success = child.wait().await.is_ok_and(|status| status.success());
    if cancelling {
        finish(Ok(None));
    } else if success && result.is_some() {
        finish(Ok(result));
    } else {
        finish(Err(
            "O treinador encerrou sem gerar um perfil válido. Confira o terminal do servidor."
                .into(),
        ));
    }
}

async fn get_report(
    headers: HeaderMap,
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<Json<Option<Report>>, ApiError> {
    local_admin(&headers, &state, peer)?;
    Ok(Json(
        training().lock().map_err(|_| unavailable())?.report.clone(),
    ))
}

async fn start(
    headers: HeaderMap,
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(settings): Json<Settings>,
) -> Result<(StatusCode, Json<Report>), ApiError> {
    local_admin(&headers, &state, peer)?;
    if !settings.valid() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Parâmetros fora dos limites de treinamento.",
        ));
    }
    let mut job = training().lock().map_err(|_| unavailable())?;
    if job.cancel.is_some()
        || job
            .report
            .as_ref()
            .is_some_and(|report| report.status == Status::Cancelling)
    {
        return Err(error(
            StatusCode::CONFLICT,
            "Já existe um treino em andamento.",
        ));
    }
    if job.duel.as_ref().is_some_and(duel::Report::running) {
        return Err(error(
            StatusCode::CONFLICT,
            "Já existe um duelo em andamento.",
        ));
    }
    let child = prepare(&settings)?.spawn().map_err(|err| {
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Não foi possível iniciar Python: {err}"),
        )
    })?;
    let (send, receive) = oneshot::channel();
    let report = Report {
        status: Status::Running,
        epochs: settings.epochs,
        history: Vec::new(),
        result: None,
        message: None,
    };
    job.cancel = Some(send);
    job.report = Some(report.clone());
    tokio::spawn(observe(child, receive, settings.seed_profile));
    Ok((StatusCode::ACCEPTED, Json(report)))
}

async fn cancel(
    headers: HeaderMap,
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<StatusCode, ApiError> {
    local_admin(&headers, &state, peer)?;
    let mut job = training().lock().map_err(|_| unavailable())?;
    if let Some(cancel) = job.cancel.take() {
        if let Some(report) = &mut job.report {
            report.status = Status::Cancelling;
        }
        let _ = cancel.send(());
    }
    Ok(StatusCode::ACCEPTED)
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/admin/bots/training",
            get(get_report).post(start).delete(cancel),
        )
        .merge(duel::routes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parametros_limitam_o_custo_total_do_treino() {
        let mut settings = Settings {
            epochs: 4,
            population: 4,
            pairs: 2,
            ticks: 10000,
            validation_ticks: 20000,
            seed_profile: None,
            specialist_side: None,
        };
        assert!(settings.valid());
        settings.epochs = 12;
        settings.population = 8;
        settings.pairs = 4;
        settings.ticks = 50000;
        settings.validation_ticks = 60000;
        assert!(!settings.valid());
    }
}
