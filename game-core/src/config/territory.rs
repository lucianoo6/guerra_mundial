use crate::model::{Movement, ProvinceId};
use std::collections::BTreeMap;

pub const ROAD_PROGRESS_SCALE: u32 = 1_000_000;

/// Intervalos da rota terrestre em cada província, medidos no sentido da aresta.
pub type RoadTerritories = BTreeMap<(ProvinceId, ProvinceId), Vec<(u32, u32, ProvinceId)>>;

pub(crate) fn land_position_province(
    roads: &RoadTerritories,
    origin: ProvinceId,
    movement: Option<&Movement>,
) -> Option<ProvinceId> {
    let Some(movement) = movement else {
        return Some(origin);
    };
    let Some(&destination) = movement.path.front() else {
        return Some(origin);
    };
    if movement.ticks_left >= movement.ticks_total {
        return Some(origin);
    }
    if movement.ticks_left == 0 {
        return Some(destination);
    }
    let progress = (u64::from(movement.ticks_total - movement.ticks_left)
        * u64::from(ROAD_PROGRESS_SCALE)
        / u64::from(movement.ticks_total)) as u32;
    roads
        .get(&(origin, destination))?
        .iter()
        .find_map(|&(start, end, province)| {
            (start <= progress && progress < end).then_some(province)
        })
}

impl super::UnitStats {
    pub fn effective_radar_range_km(&self) -> u32 {
        if self.radar_range_km > 0 {
            self.radar_range_km
        } else {
            u32::from(self.vision_range).saturating_mul(112)
        }
    }
}
