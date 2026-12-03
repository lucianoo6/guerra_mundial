//! Observabilidade (A3): subscriber estruturado JSON para `tracing` (nível configurável via
//! `LOG_LEVEL`/`RUST_LOG`) e coletor de métricas no formato Prometheus (`/metrics`).

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Metadata, Subscriber};

// ---------- Tracing JSON Subscriber ----------

struct JsonFieldVisitor {
    fields: BTreeMap<String, serde_json::Value>,
}

impl JsonFieldVisitor {
    fn new() -> Self {
        Self {
            fields: BTreeMap::new(),
        }
    }
}

impl Visit for JsonFieldVisitor {
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.fields
            .insert(field.name().to_string(), serde_json::json!(value));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.fields
            .insert(field.name().to_string(), serde_json::json!(value));
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.fields
            .insert(field.name().to_string(), serde_json::json!(value));
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.fields
            .insert(field.name().to_string(), serde_json::json!(value));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.fields
            .insert(field.name().to_string(), serde_json::json!(value));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.fields.insert(
            field.name().to_string(),
            serde_json::json!(format!("{value:?}")),
        );
    }
}

struct JsonLogSubscriber {
    max_level: Level,
}

impl Subscriber for JsonLogSubscriber {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= &self.max_level
    }

    fn new_span(&self, _span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _span: &tracing::span::Id, _values: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}

    fn event(&self, event: &Event<'_>) {
        if !self.enabled(event.metadata()) {
            return;
        }
        let mut visitor = JsonFieldVisitor::new();
        event.record(&mut visitor);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let line = serde_json::json!({
            "ts": ts,
            "level": event.metadata().level().as_str(),
            "target": event.metadata().target(),
            "fields": visitor.fields,
        });
        println!("{line}");
    }

    fn enter(&self, _span: &tracing::span::Id) {}
    fn exit(&self, _span: &tracing::span::Id) {}
}

pub fn init_logging() {
    let raw = std::env::var("LOG_LEVEL")
        .or_else(|_| std::env::var("RUST_LOG"))
        .unwrap_or_else(|_| "info".to_string());
    let max_level = match raw.trim().to_ascii_lowercase().as_str() {
        "error" => Level::ERROR,
        "warn" | "warning" => Level::WARN,
        "debug" => Level::DEBUG,
        "trace" => Level::TRACE,
        _ => Level::INFO,
    };
    let _ = tracing::subscriber::set_global_default(JsonLogSubscriber { max_level });
}

// ---------- Coletor de métricas Prometheus ----------

const MAX_TICK_SAMPLES: usize = 1024;

pub struct Metrics {
    started_at: Instant,
    tick_samples_us: Mutex<VecDeque<u64>>,
    ticks_total: AtomicU64,
    slow_ticks_total: AtomicU64,
    connected_players: AtomicUsize,
    last_snapshot_bytes: AtomicU64,
    commands_total: AtomicU64,
    commands_rejected_total: AtomicU64,
    rate_limited_total: AtomicU64,
}

impl Metrics {
    pub fn new() -> Self {
        Self {
            started_at: Instant::now(),
            tick_samples_us: Mutex::new(VecDeque::with_capacity(MAX_TICK_SAMPLES)),
            ticks_total: AtomicU64::new(0),
            slow_ticks_total: AtomicU64::new(0),
            connected_players: AtomicUsize::new(0),
            last_snapshot_bytes: AtomicU64::new(0),
            commands_total: AtomicU64::new(0),
            commands_rejected_total: AtomicU64::new(0),
            rate_limited_total: AtomicU64::new(0),
        }
    }

    pub fn uptime_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    /// Registra a duração de um tick; dispara aviso se exceder 50% do intervalo.
    pub fn record_tick(&self, match_id: &str, elapsed: Duration, budget: Duration) {
        let us = elapsed.as_micros().min(u64::MAX as u128) as u64;
        self.ticks_total.fetch_add(1, Ordering::Relaxed);
        {
            let mut q = self.tick_samples_us.lock().unwrap();
            if q.len() >= MAX_TICK_SAMPLES {
                q.pop_front();
            }
            q.push_back(us);
        }
        let half_budget = budget / 2;
        if elapsed > half_budget {
            self.slow_ticks_total.fetch_add(1, Ordering::Relaxed);
            tracing::warn!(
                match_id = match_id,
                tick_ms = elapsed.as_secs_f64() * 1000.0,
                budget_ms = budget.as_secs_f64() * 1000.0,
                "tick excedeu 50% do intervalo configurado"
            );
        }
    }

    pub fn tick_stats_ms(&self) -> (f64, f64, f64) {
        let q = self.tick_samples_us.lock().unwrap();
        if q.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let mut sorted: Vec<u64> = q.iter().copied().collect();
        sorted.sort_unstable();
        let sum: u128 = sorted.iter().map(|&v| v as u128).sum();
        let avg_ms = (sum as f64 / sorted.len() as f64) / 1000.0;
        let p95_idx = ((sorted.len() * 95).div_ceil(100)).saturating_sub(1);
        let p95_ms = sorted[p95_idx] as f64 / 1000.0;
        let max_ms = *sorted.last().unwrap_or(&0) as f64 / 1000.0;
        (avg_ms, p95_ms, max_ms)
    }

    pub fn inc_connected(&self) {
        self.connected_players.fetch_add(1, Ordering::Relaxed);
    }

    pub fn dec_connected(&self) {
        self.connected_players.fetch_sub(1, Ordering::Relaxed);
    }

    pub fn connected_players(&self) -> usize {
        self.connected_players.load(Ordering::Relaxed)
    }

    pub fn record_snapshot_bytes(&self, bytes: u64) {
        self.last_snapshot_bytes.store(bytes, Ordering::Relaxed);
    }

    pub fn record_command(&self, ok: bool) {
        self.commands_total.fetch_add(1, Ordering::Relaxed);
        if !ok {
            self.commands_rejected_total.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn record_rate_limited(&self) {
        self.rate_limited_total.fetch_add(1, Ordering::Relaxed);
    }

    pub fn slow_ticks_total(&self) -> u64 {
        self.slow_ticks_total.load(Ordering::Relaxed)
    }

    /// Lê RSS do processo em bytes no Linux (`/proc/self/statm`); em outros SOs retorna 0.
    fn process_rss_bytes() -> u64 {
        #[cfg(target_os = "linux")]
        {
            if let Ok(text) = std::fs::read_to_string("/proc/self/statm") {
                if let Some(pages) = text
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    return pages.saturating_mul(4096);
                }
            }
        }
        0
    }

    pub fn render_prometheus(&self, active_matches: usize) -> String {
        let (avg_ms, p95_ms, max_ms) = self.tick_stats_ms();
        let rss = Self::process_rss_bytes();
        let mut out = String::with_capacity(1024);

        let _ = writeln!(
            out,
            "# HELP guerra_tick_duration_ms_avg Duracao media de tick em ms"
        );
        let _ = writeln!(out, "# TYPE guerra_tick_duration_ms_avg gauge");
        let _ = writeln!(out, "guerra_tick_duration_ms_avg {avg_ms:.3}");

        let _ = writeln!(
            out,
            "# HELP guerra_tick_duration_ms_p95 Percentil 95 da duracao de tick em ms"
        );
        let _ = writeln!(out, "# TYPE guerra_tick_duration_ms_p95 gauge");
        let _ = writeln!(out, "guerra_tick_duration_ms_p95 {p95_ms:.3}");

        let _ = writeln!(
            out,
            "# HELP guerra_tick_duration_ms_max Duracao maxima recente de tick em ms"
        );
        let _ = writeln!(out, "# TYPE guerra_tick_duration_ms_max gauge");
        let _ = writeln!(out, "guerra_tick_duration_ms_max {max_ms:.3}");

        let _ = writeln!(out, "# HELP guerra_ticks_total Total de ticks simulados");
        let _ = writeln!(out, "# TYPE guerra_ticks_total counter");
        let _ = writeln!(
            out,
            "guerra_ticks_total {}",
            self.ticks_total.load(Ordering::Relaxed)
        );

        let _ = writeln!(
            out,
            "# HELP guerra_slow_ticks_total Ticks que excederam 50% do intervalo"
        );
        let _ = writeln!(out, "# TYPE guerra_slow_ticks_total counter");
        let _ = writeln!(
            out,
            "guerra_slow_ticks_total {}",
            self.slow_ticks_total.load(Ordering::Relaxed)
        );

        let _ = writeln!(
            out,
            "# HELP guerra_active_matches Partidas ativas em memoria"
        );
        let _ = writeln!(out, "# TYPE guerra_active_matches gauge");
        let _ = writeln!(out, "guerra_active_matches {active_matches}");

        let _ = writeln!(
            out,
            "# HELP guerra_connected_players Conexoes WebSocket ativas"
        );
        let _ = writeln!(out, "# TYPE guerra_connected_players gauge");
        let _ = writeln!(out, "guerra_connected_players {}", self.connected_players());

        let _ = writeln!(
            out,
            "# HELP guerra_snapshot_size_bytes Tamanho do ultimo snapshot salvo em bytes"
        );
        let _ = writeln!(out, "# TYPE guerra_snapshot_size_bytes gauge");
        let _ = writeln!(
            out,
            "guerra_snapshot_size_bytes {}",
            self.last_snapshot_bytes.load(Ordering::Relaxed)
        );

        let _ = writeln!(
            out,
            "# HELP guerra_process_rss_bytes Uso de memoria RSS do processo em bytes"
        );
        let _ = writeln!(out, "# TYPE guerra_process_rss_bytes gauge");
        let _ = writeln!(out, "guerra_process_rss_bytes {rss}");

        let _ = writeln!(
            out,
            "# HELP guerra_commands_total Total de comandos recebidos"
        );
        let _ = writeln!(out, "# TYPE guerra_commands_total counter");
        let _ = writeln!(
            out,
            "guerra_commands_total {}",
            self.commands_total.load(Ordering::Relaxed)
        );

        let _ = writeln!(
            out,
            "# HELP guerra_commands_rejected_total Comandos rejeitados"
        );
        let _ = writeln!(out, "# TYPE guerra_commands_rejected_total counter");
        let _ = writeln!(
            out,
            "guerra_commands_rejected_total {}",
            self.commands_rejected_total.load(Ordering::Relaxed)
        );

        let _ = writeln!(
            out,
            "# HELP guerra_rate_limited_total Requisicoes bloqueadas por rate limit"
        );
        let _ = writeln!(out, "# TYPE guerra_rate_limited_total counter");
        let _ = writeln!(
            out,
            "guerra_rate_limited_total {}",
            self.rate_limited_total.load(Ordering::Relaxed)
        );

        let _ = writeln!(
            out,
            "# HELP guerra_uptime_seconds Tempo de atividade do servidor"
        );
        let _ = writeln!(out, "# TYPE guerra_uptime_seconds gauge");
        let _ = writeln!(out, "guerra_uptime_seconds {}", self.uptime_secs());

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metricas_calculam_media_p95_max_e_alerta_tick_lento() {
        let m = Metrics::new();
        let budget = Duration::from_secs(1);
        for ms in [10, 20, 30, 40, 600] {
            m.record_tick("m1", Duration::from_millis(ms), budget);
        }
        let (avg, p95, max) = m.tick_stats_ms();
        assert!((avg - 140.0).abs() < 1.0);
        assert!(p95 >= 600.0);
        assert!(max >= 600.0);
        assert_eq!(m.slow_ticks_total(), 1);

        m.inc_connected();
        m.record_snapshot_bytes(12_345);
        let prom = m.render_prometheus(3);
        assert!(prom.contains("guerra_active_matches 3"));
        assert!(prom.contains("guerra_connected_players 1"));
        assert!(prom.contains("guerra_snapshot_size_bytes 12345"));
        assert!(prom.contains("guerra_slow_ticks_total 1"));
    }
}
