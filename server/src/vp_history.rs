//! Histórico de pontos de vitória (VP) por nação ao longo da partida (tela S8: gráfico de campanha).
//!
//! Amostra o VP de cada nação a cada `interval` ticks. Para não crescer sem limite em partidas longas,
//! quando passa de `VP_MAX_SAMPLES` descarta uma amostra a cada duas (mantendo a primeira e a última)
//! e dobra o intervalo. O VP já é público (aparece em `GET /api/matches`), então não vaza névoa de guerra.

use game_core::{GameState, PlayerId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Intervalo inicial de amostragem, em ticks.
pub const VP_SAMPLE_EVERY_TICKS: u64 = 10;
/// Teto de amostras guardadas; ao passar dele o histórico é compactado pela metade.
pub const VP_MAX_SAMPLES: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VpSample {
    pub tick: u64,
    pub vp: BTreeMap<PlayerId, u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VpHistory {
    #[serde(default = "default_interval")]
    pub interval: u64,
    #[serde(default)]
    pub samples: Vec<VpSample>,
}

fn default_interval() -> u64 {
    VP_SAMPLE_EVERY_TICKS
}

impl Default for VpHistory {
    fn default() -> Self {
        Self {
            interval: VP_SAMPLE_EVERY_TICKS,
            samples: Vec::new(),
        }
    }
}

/// Resposta de `GET /api/matches/{id}/vp_history`.
#[derive(Debug, Clone, Serialize)]
pub struct VpHistoryResponse {
    pub match_id: String,
    pub tick: u64,
    pub finished: bool,
    pub victory_points_goal: u32,
    pub interval: u64,
    pub players: Vec<VpPlayer>,
    pub samples: Vec<VpSample>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VpPlayer {
    pub id: PlayerId,
    pub name: String,
}

fn snapshot(g: &GameState) -> VpSample {
    VpSample {
        tick: g.tick,
        vp: g
            .players
            .keys()
            .map(|&pid| (pid, g.player_victory_points(pid)))
            .collect(),
    }
}

impl VpHistory {
    /// Garante uma amostra no tick atual quando o histórico está vazio (ponto de partida do gráfico).
    pub fn ensure_started(&mut self, g: &GameState) {
        if self.samples.is_empty() {
            self.samples.push(snapshot(g));
        }
    }

    /// Chamado após cada tick: grava nos múltiplos do intervalo e sempre no tick final da partida.
    pub fn record_if_due(&mut self, g: &GameState) {
        let due = g.tick.is_multiple_of(self.interval.max(1)) || g.finished;
        if !due || self.samples.last().is_some_and(|s| s.tick == g.tick) {
            return;
        }
        self.samples.push(snapshot(g));
        if self.samples.len() > VP_MAX_SAMPLES {
            self.compact();
        }
    }

    /// Mantém uma amostra a cada duas (primeira e última preservadas) e dobra o intervalo.
    fn compact(&mut self) {
        let last = self.samples.last().cloned();
        let mut kept: Vec<VpSample> = self.samples.iter().step_by(2).cloned().collect();
        if let Some(last) = last {
            if kept.last().map(|s| s.tick) != Some(last.tick) {
                kept.push(last);
            }
        }
        self.samples = kept;
        self.interval = self.interval.saturating_mul(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(tick: u64) -> VpSample {
        VpSample {
            tick,
            vp: BTreeMap::from([(1, tick as u32)]),
        }
    }

    #[test]
    fn compactar_mantem_primeira_e_ultima_e_dobra_intervalo() {
        let mut h = VpHistory {
            interval: 10,
            samples: (0..=VP_MAX_SAMPLES as u64)
                .map(|i| sample(i * 10))
                .collect(),
        };
        let first = h.samples.first().unwrap().tick;
        let last = h.samples.last().unwrap().tick;
        h.compact();
        assert_eq!(h.interval, 20);
        assert!(h.samples.len() <= VP_MAX_SAMPLES / 2 + 2);
        assert_eq!(h.samples.first().unwrap().tick, first);
        assert_eq!(h.samples.last().unwrap().tick, last);
        assert!(h.samples.windows(2).all(|w| w[0].tick < w[1].tick));
    }

    #[test]
    fn registro_antigo_sem_campo_desserializa_vazio() {
        let h: VpHistory = serde_json::from_str("{}").unwrap();
        assert_eq!(h, VpHistory::default());
    }
}
