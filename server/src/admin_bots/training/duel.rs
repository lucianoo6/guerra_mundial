use super::*;

const DUEL_SEED: u64 = 42;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DuelSettings {
    profiles: [Profile; 2],
    ticks: u32,
}

#[derive(Clone, Deserialize, Serialize)]
struct MatchResult {
    side: u8,
    outcome: i8,
    finished: bool,
    ticks: u64,
    elapsed_real_ms: u64,
    hp_margin: i64,
    victory_points: u32,
    opponent_victory_points: u32,
}

#[derive(Clone, Serialize)]
pub(super) struct Report {
    status: Status,
    names: [String; 2],
    matches: Vec<MatchResult>,
    message: Option<String>,
    decision: Option<Decision>,
}

#[derive(Clone, Serialize)]
struct Decision {
    winner: u8,
    criterion: &'static str,
}

fn decide(games: &[MatchResult; 2]) -> Option<Decision> {
    let [first, second] = games;
    let declared = games
        .iter()
        .filter(|game| game.finished)
        .map(|game| i64::from(game.outcome))
        .sum();
    let points = games
        .iter()
        .map(|game| i64::from(game.victory_points) - i64::from(game.opponent_victory_points))
        .sum();
    let time = if first.finished && second.finished && first.outcome * second.outcome == -1 {
        (i64::from(first.outcome)) * (second.ticks as i64 - first.ticks as i64)
    } else {
        0
    };
    let hp = games.iter().map(|game| game.hp_margin).sum();
    [
        ("declared_wins", declared),
        ("vp", points),
        ("time", time),
        ("hp", hp),
    ]
    .into_iter()
    .find_map(|(criterion, margin)| {
        (margin != 0).then_some(Decision {
            winner: u8::from(margin < 0),
            criterion,
        })
    })
}

impl Report {
    pub(super) fn running(&self) -> bool {
        self.status == Status::Running
    }
}

impl DuelSettings {
    fn payload(&self) -> serde_json::Value {
        let [first, second] = &self.profiles;
        serde_json::json!([0, 1].map(|side| serde_json::json!({
            "weights": first.weights, "opponent_weights": second.weights,
            "side": side, "seed": DUEL_SEED, "max_ticks": self.ticks,
        })))
    }
}

async fn simulate(executable: PathBuf, settings: DuelSettings) -> Result<[MatchResult; 2], String> {
    let mut child = Command::new(executable)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut input = child
        .stdin
        .take()
        .ok_or("Entrada do simulador indisponível.")?;
    input
        .write_all(settings.payload().to_string().as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    drop(input);
    let output = child.wait_with_output().await.map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let matches: [MatchResult; 2] =
        serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    if matches
        .iter()
        .enumerate()
        .any(|(side, game)| usize::from(game.side) != side)
    {
        return Err("O simulador não confirmou a troca de lados.".into());
    }
    Ok(matches)
}

async fn observe_duel(executable: PathBuf, settings: DuelSettings) {
    let result = simulate(executable, settings).await;
    if let Ok(mut job) = training().lock() {
        if let Some(report) = job.duel.as_mut() {
            match result {
                Ok(matches) => {
                    report.status = Status::Completed;
                    report.decision = decide(&matches);
                    report.matches = Vec::from(matches);
                }
                Err(message) => {
                    report.status = Status::Failed;
                    report.message = Some(message);
                }
            }
        }
    }
}

async fn get_duel(
    headers: HeaderMap,
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<Json<Option<Report>>, ApiError> {
    local_admin(&headers, &state, peer)?;
    Ok(Json(
        training().lock().map_err(|_| unavailable())?.duel.clone(),
    ))
}

async fn start_duel(
    headers: HeaderMap,
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(settings): Json<DuelSettings>,
) -> Result<(StatusCode, Json<Report>), ApiError> {
    local_admin(&headers, &state, peer)?;
    if !(500..=100_000).contains(&settings.ticks)
        || !settings.profiles.iter().all(Profile::is_valid)
    {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Perfis ou limite de ticks inválidos para o duelo.",
        ));
    }
    let mut job = training().lock().map_err(|_| unavailable())?;
    if job.cancel.is_some()
        || job
            .report
            .as_ref()
            .is_some_and(|r| r.status == Status::Cancelling)
        || job.duel.as_ref().is_some_and(Report::running)
    {
        return Err(error(
            StatusCode::CONFLICT,
            "Já existe treino ou duelo em andamento.",
        ));
    }
    let executable = simulator_executable()?;
    let report = Report {
        status: Status::Running,
        names: settings
            .profiles
            .each_ref()
            .map(|profile| profile.name.clone()),
        matches: Vec::new(),
        message: None,
        decision: None,
    };
    job.duel = Some(report.clone());
    tokio::spawn(observe_duel(executable, settings));
    Ok((StatusCode::ACCEPTED, Json(report)))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/admin/bots/duel", get(get_duel).post(start_duel))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(side: u8, outcome: i8, ticks: u64, hp_margin: i64) -> MatchResult {
        MatchResult {
            side,
            outcome,
            finished: true,
            ticks,
            elapsed_real_ms: 0,
            victory_points: 30,
            opponent_victory_points: 30,
            hp_margin,
        }
    }

    #[test]
    fn desempate_do_duelo_prioriza_tempo_e_depois_hp() {
        let [first, mut second] = [game(0, 1, 800, -50), game(1, -1, 900, 10)];
        let decision = decide(&[first.clone(), second.clone()]).unwrap();
        assert_eq!((decision.winner, decision.criterion), (0, "time"));
        second.ticks = first.ticks;
        let decision = decide(&[first, second]).unwrap();
        assert_eq!((decision.winner, decision.criterion), (1, "hp"));
    }
}
