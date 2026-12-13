use super::{Movement, Province, ProvinceId};
use std::collections::{BTreeMap, VecDeque};

impl Movement {
    pub(crate) fn is_between_nodes(&self) -> bool {
        !self.path.is_empty() && self.ticks_left < self.ticks_total
    }

    pub fn new(path: VecDeque<ProvinceId>, ticks: u32, retreating: bool) -> Self {
        let t = ticks.max(1);
        Self {
            path,
            ticks_left: t,
            ticks_total: t,
            retreating,
            stop: None,
            direct_km: None,
        }
    }

    /// Voo direto até `target` (aeronaves), com o comprimento real do trecho.
    pub fn direct(target: ProvinceId, ticks: u32, km: u32) -> Self {
        Self {
            direct_km: Some(km),
            ..Self::new(VecDeque::from([target]), ticks, false)
        }
    }

    /// Comprimento do trecho atual: aresta da malha ou, se não houver, o voo direto.
    pub fn leg_km(
        &self,
        provinces: &BTreeMap<ProvinceId, Province>,
        from: ProvinceId,
    ) -> Option<u32> {
        let next = *self.path.front()?;
        provinces
            .get(&from)
            .and_then(|province| province.neighbor(next))
            .map(|neighbor| neighbor.km)
            .or(self.direct_km)
    }
}

impl super::GameState {
    pub(crate) fn aircraft_is_grounded(&self, unit: &super::Unit) -> bool {
        unit.kind == super::UnitKind::Aircraft
            && self
                .army_of_unit(unit.id)
                .and_then(|id| self.armies.get(&id))
                .map_or(unit.movement.is_none(), |army| {
                    army.air_mission.is_none() && army.movement.is_none()
                })
    }
}

use serde::{Deserialize, Serialize};

/// Tipo de missão aérea (J7 + CoN: Strike, Recon, Patrol, Ferry).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AirMissionKind {
    Strike,
    Bombard,
    Recon,
    Patrol,
    Ferry,
    /// Decola contra um contato aéreo hostil: engaja em voo, persegue e orbita.
    Intercept,
}

impl AirMissionKind {
    /// Missões que permanecem em órbita sobre o alvo consumindo `patrol_fuel_ticks`.
    pub fn loiters(self) -> bool {
        matches!(self, AirMissionKind::Patrol | AirMissionKind::Intercept)
    }
}
