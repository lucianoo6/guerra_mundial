use game_core::{Command, CommandError, GameState, PlayerId, ProvinceId, UnitId};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Default, Serialize)]
pub struct Strategy {
    orders: BTreeMap<&'static str, u64>,
    rejections: BTreeMap<String, u64>,
    produced: BTreeMap<String, u64>,
    targets: BTreeMap<String, u64>,
}

impl Strategy {
    pub fn describe(order: &Command) -> (&'static str, Option<ProvinceId>) {
        match order {
            Command::Produce { .. } | Command::ProduceUnit { .. } => ("produce", None),
            Command::AttackProvince { target, .. } => ("attack", Some(*target)),
            Command::MoveArmy { .. } => ("move", None),
            Command::FlyToPoint { patrol: true, .. } => ("patrol", None),
            Command::LaunchAirMission {
                mission: game_core::model::AirMissionKind::Ferry,
                ..
            } => ("ferry", None),
            Command::FormArmy { .. } => ("merge", None),
            Command::FortifyArmy { .. } => ("fortify", None),
            Command::RetreatArmy { .. } => ("retreat", None),
            Command::Construct { .. } => ("build", None),
            Command::StartResearch { .. } => ("research", None),
            Command::SetRefining { .. } => ("refine", None),
            _ => ("other", None),
        }
    }

    pub fn record_order(
        &mut self,
        state: &GameState,
        (kind, target): (&'static str, Option<ProvinceId>),
    ) {
        *self.orders.entry(kind).or_default() += 1;
        if let Some(province) = target.and_then(|id| state.provinces.get(&id)) {
            *self.targets.entry(province.name.clone()).or_default() += 1;
        }
    }

    pub fn record_rejection(&mut self, kind: &'static str, error: CommandError) {
        *self
            .rejections
            .entry(format!("{kind}:{error:?}"))
            .or_default() += 1;
    }

    pub fn record_births(&mut self, state: &GameState, owner: PlayerId, next_unit: UnitId) {
        for (id, unit) in state.units.range(next_unit..) {
            if unit.owner != owner {
                continue;
            }
            let name = state
                .unit_definitions
                .get(id)
                .and_then(|key| state.config.unit_definitions.get(key))
                .map_or_else(|| format!("{:?}", unit.kind), |model| model.name.clone());
            *self.produced.entry(name).or_default() += 1;
        }
    }
}
