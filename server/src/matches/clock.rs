use super::MatchRoom;
use game_core::{view::PlayerView, StateDelta};
use serde::Serialize;
use std::{sync::Mutex, time::Instant};

#[derive(Default)]
pub(super) struct MatchClock {
    elapsed_ms: u64,
    running_since: Option<Instant>,
}

impl MatchClock {
    pub(super) fn new(elapsed_ms: u64) -> Mutex<Self> {
        Mutex::new(Self {
            elapsed_ms,
            running_since: None,
        })
    }

    fn elapsed_at(&self, now: Instant) -> u64 {
        self.elapsed_ms
            .saturating_add(self.running_since.map_or(0, |start| {
                now.saturating_duration_since(start)
                    .as_millis()
                    .min(u128::from(u64::MAX)) as u64
            }))
    }

    fn set_running_at(&mut self, running: bool, now: Instant) {
        match (running, self.running_since) {
            (true, None) => self.running_since = Some(now),
            (false, Some(_)) => {
                self.elapsed_ms = self.elapsed_at(now);
                self.running_since = None;
            }
            _ => {}
        }
    }
}

#[derive(Serialize)]
pub(crate) struct ClockView {
    pub elapsed_ms: u64,
    running: bool,
}

impl MatchRoom {
    pub(super) fn run_clock(&self, running: bool) {
        self.clock
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .set_running_at(running, Instant::now());
    }

    pub(crate) fn clock_view(&self) -> ClockView {
        let clock = self.clock.lock().unwrap_or_else(|err| err.into_inner());
        ClockView {
            elapsed_ms: clock.elapsed_at(Instant::now()),
            running: clock.running_since.is_some(),
        }
    }

    pub(crate) fn snapshot_payload(&self, state: &PlayerView) -> String {
        serde_json::json!({
            "type": "Snapshot",
            "tick_ms": self.tick_ms(),
            "paused": self.is_paused(),
            "wall_clock": self.clock_view(),
            "state": state,
        })
        .to_string()
    }

    pub(crate) fn delta_payload(&self, delta: StateDelta) -> String {
        serde_json::json!({"type": "Delta", "delta": delta, "wall_clock": self.clock_view()})
            .to_string()
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn relogio_acumula_tempo_real_e_ignora_intervalo_pausado() {
        let now = Instant::now();
        let mut clock = MatchClock {
            elapsed_ms: 500,
            running_since: None,
        };
        clock.set_running_at(true, now);
        clock.set_running_at(true, now + Duration::from_secs(1));
        clock.set_running_at(false, now + Duration::from_secs(2));
        assert_eq!(clock.elapsed_at(now + Duration::from_secs(10)), 2_500);
        clock.set_running_at(true, now + Duration::from_secs(10));
        assert_eq!(clock.elapsed_at(now + Duration::from_secs(11)), 3_500);
    }
}
