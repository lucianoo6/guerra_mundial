use super::{UnitStats, MILLILITERS_PER_LITER};

impl UnitStats {
    pub(crate) fn movement_fuel_milliliters_per_km(&self) -> u64 {
        if let Some(rate) = self.fuel_milliliters_per_km {
            return u64::from(rate);
        }
        let legacy = if self.fuel_liters_per_km > 0 {
            u64::from(self.fuel_liters_per_km)
        } else {
            self.upkeep.oil.max(0) as u64
        };
        legacy.saturating_mul(MILLILITERS_PER_LITER)
    }

    pub fn travel_ticks(&self, km: u32, sea: bool) -> u32 {
        self.travel_ticks_with_speed_bonus(km, sea, 0)
    }

    /// Ticks para percorrer `km` aplicando bônus percentual de velocidade de pesquisa e escala temporal.
    pub fn travel_ticks_with_speed_bonus(&self, km: u32, sea: bool, speed_bonus_pct: u32) -> u32 {
        self.travel_ticks_scaled(km, sea, speed_bonus_pct, 1)
    }

    pub fn travel_ticks_scaled(
        &self,
        km: u32,
        sea: bool,
        speed_bonus_pct: u32,
        time_scale: u32,
    ) -> u32 {
        let base_speed =
            (self.speed_km_per_hour.max(1) as u64 * (100 + speed_bonus_pct as u64) / 100).max(1);
        let eff_speed = if sea {
            (base_speed * self.sea_speed_percent.max(10) as u64 / 100).max(1)
        } else {
            base_speed
        };
        let scaled_km = (km as u64).saturating_mul(time_scale.max(1) as u64);
        scaled_km.div_ceil(eff_speed).clamp(1, u32::MAX as u64) as u32
    }
}
