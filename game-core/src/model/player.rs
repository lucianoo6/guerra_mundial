use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub id: PlayerId,
    pub name: String,
    pub resources: Resources,
    /// Estoque de Gasolina/Diesel refinados (em litros, consumido por terra e mar).
    #[serde(default)]
    pub fuel_ground: i64,
    /// Estoque de Querosene de Aviação (QAV, em litros, consumido por aeronaves).
    #[serde(default)]
    pub fuel_aviation: i64,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub fuel_ground_credit_ml: u16,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub fuel_aviation_credit_ml: u16,
    #[serde(
        default,
        skip_serializing_if = "crate::config::OrdnanceStock::is_empty"
    )]
    pub ordnance: crate::config::OrdnanceStock,
    /// Preferências de refino automático da nação.
    #[serde(default)]
    pub refining: RefiningSettings,
    #[serde(default)]
    pub core_provinces: BTreeSet<ProvinceId>,
    #[serde(default)]
    pub researched_techs: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_research: Option<ResearchOrder>,
    /// Velocidade de pesquisa da nação em percentual (100 = 1.00x; ex.: 117 = +17% mais rápido).
    #[serde(default = "default_pct_100")]
    pub research_speed_pct: u16,
    /// Províncias reveladas temporariamente por reconhecimento aéreo ou espionagem (tick limite).
    #[serde(default)]
    pub recon_reveals: BTreeMap<ProvinceId, u64>,
    /// Relatórios táticos recentes (espionagem, ataques aéreos, mísseis).
    #[serde(default)]
    pub intel_reports: Vec<IntelReport>,
}

fn is_zero_u16(value: &u16) -> bool {
    *value == 0
}

impl Player {
    pub(crate) fn spend_movement_fuel(&mut self, aircraft: bool, milliliters: u64) -> bool {
        use crate::config::MILLILITERS_PER_LITER;
        let (tank, credit) = if aircraft {
            (&mut self.fuel_aviation, &mut self.fuel_aviation_credit_ml)
        } else {
            (&mut self.fuel_ground, &mut self.fuel_ground_credit_ml)
        };
        let prepaid = u64::from(*credit);
        let liters = milliliters
            .saturating_sub(prepaid)
            .div_ceil(MILLILITERS_PER_LITER);
        if liters > (*tank).max(0) as u64 {
            return false;
        }
        *tank -= liters as i64;
        *credit = (u128::from(prepaid) + u128::from(liters) * u128::from(MILLILITERS_PER_LITER)
            - u128::from(milliliters)) as u16;
        true
    }
}
