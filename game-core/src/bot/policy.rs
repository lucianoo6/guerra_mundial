use serde::{Deserialize, Serialize};

/// Pesos inteiros de uma política de expansão. Os perfis são declarativos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotPolicy {
    pub open_vp: i32,
    pub enemy_bonus: i32,
    pub neutral_bonus: i32,
    pub defended_vp: i32,
    pub min_attack_ratio_pct: i32,
    pub distance_penalty: i32,
    #[serde(default = "default_supply_cut_weight")]
    pub supply_cut_weight: i32,
    #[serde(default = "default_fuel_reserve")]
    pub ground_reserve_pct: i32,
    #[serde(default = "default_fuel_reserve")]
    pub aviation_reserve_pct: i32,
    #[serde(default = "default_refine_revenue")]
    pub refine_revenue_pct: i32,
}

const fn default_supply_cut_weight() -> i32 {
    15
}

const fn default_fuel_reserve() -> i32 {
    125
}
const fn default_refine_revenue() -> i32 {
    100
}

impl Default for BotPolicy {
    fn default() -> Self {
        Self {
            open_vp: 30,
            enemy_bonus: 25,
            neutral_bonus: 15,
            defended_vp: 20,
            min_attack_ratio_pct: 110,
            distance_penalty: 0,
            supply_cut_weight: default_supply_cut_weight(),
            ground_reserve_pct: default_fuel_reserve(),
            aviation_reserve_pct: default_fuel_reserve(),
            refine_revenue_pct: default_refine_revenue(),
        }
    }
}

impl BotPolicy {
    pub fn is_valid(self) -> bool {
        [
            self.open_vp,
            self.enemy_bonus,
            self.neutral_bonus,
            self.defended_vp,
            self.distance_penalty,
            self.supply_cut_weight,
        ]
        .into_iter()
        .all(|value| (0..=200).contains(&value))
            && (50..=300).contains(&self.min_attack_ratio_pct)
            && (100..=300).contains(&self.ground_reserve_pct)
            && (100..=300).contains(&self.aviation_reserve_pct)
            && (0..=100).contains(&self.refine_revenue_pct)
    }
}

/// Uma decisão a cada cinco ticks, intercalada entre jogadores ativos.
pub fn active_bot(tick: u64, players: &[crate::PlayerId]) -> Option<crate::PlayerId> {
    const SLOT_TICKS: u64 = 5;
    if !tick.is_multiple_of(SLOT_TICKS) || players.is_empty() {
        return None;
    }
    players
        .get((tick / SLOT_TICKS % players.len() as u64) as usize)
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agenda_distribui_os_bots_sem_executar_fora_do_intervalo() {
        assert_eq!(active_bot(1, &[1, 2]), None);
        assert_eq!(active_bot(5, &[1, 2]), Some(2));
        assert_eq!(active_bot(10, &[1, 2]), Some(1));
        assert_eq!(active_bot(10, &[]), None);
        assert!(BotPolicy::default().is_valid());
        assert!(!BotPolicy {
            min_attack_ratio_pct: -1,
            ..BotPolicy::default()
        }
        .is_valid());
    }
}
