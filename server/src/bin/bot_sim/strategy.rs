use game_core::{Command, CommandError, GameState, PlayerId, ProvinceId, UnitId};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Serialize)]
pub struct Strategy {
    orders: BTreeMap<&'static str, u64>,
    rejections: BTreeMap<String, u64>,
    produced: BTreeMap<String, u64>,
    targets: BTreeMap<String, u64>,
    recon_targets: BTreeMap<String, u64>,
    #[serde(skip)]
    previous_owners: Vec<Option<PlayerId>>,
    #[serde(skip)]
    exposed_to_cut: Vec<UnitId>,
    #[serde(skip)]
    counted_supply_losses: BTreeSet<UnitId>,
    enemy_units_losing_supply_after_capture: usize,
    aviation: AviationMetrics,
}

#[derive(Default, Serialize)]
struct AviationMetrics {
    enemy_hp_lost: u64,
    own_hp_lost: u64,
    fuel_reserved_liters: i64,
    fuel_refunded_liters: i64,
    identified_units: usize,
}

impl Strategy {
    pub fn finish_aviation(&mut self, state: &GameState, player: PlayerId) {
        if let Some(report) = state.air_feedback.get(&player) {
            self.aviation = AviationMetrics {
                enemy_hp_lost: report.enemy_hp_lost,
                own_hp_lost: report.own_hp_lost,
                fuel_reserved_liters: report.fuel_reserved_liters,
                fuel_refunded_liters: report.fuel_refunded_liters,
                identified_units: report.identified_units.len(),
            };
        }
    }

    pub fn describe(state: &GameState, order: &Command) -> (&'static str, Option<ProvinceId>) {
        match order {
            Command::Produce { .. } | Command::ProduceUnit { .. } => ("produce", None),
            Command::AttackProvince { target, .. } => ("attack", Some(*target)),
            Command::MoveArmy { .. } => ("move", None),
            Command::FlyToPoint { patrol: true, .. } => ("patrol", None),
            Command::FlyToPoint {
                patrol: false,
                point,
                ..
            } => (
                "recon",
                state
                    .config
                    .air_centers
                    .iter()
                    .find_map(|(&id, center)| (point == center).then_some(id)),
            ),
            Command::LaunchAirMission {
                mission: game_core::model::AirMissionKind::Recon,
                target,
                ..
            } => ("recon", Some(*target)),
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
            let counts = if kind == "recon" {
                &mut self.recon_targets
            } else {
                &mut self.targets
            };
            *counts.entry(province.name.clone()).or_default() += 1;
        }
    }

    pub fn track_supply(&mut self, state: &GameState, boss: PlayerId) {
        self.counted_supply_losses.extend(
            self.exposed_to_cut
                .drain(..)
                .filter(|id| state.units.get(id).is_some_and(|u| u.hp > 0 && !u.supplied)),
        );
        self.enemy_units_losing_supply_after_capture = self.counted_supply_losses.len();

        let mut lost_provinces = BTreeSet::new();
        let slots = state
            .provinces
            .keys()
            .next_back()
            .map_or(0, |id| *id as usize + 1);
        self.previous_owners.resize(slots, None);
        for province in state.provinces.values().filter(|p| !p.is_sea) {
            let previous = std::mem::replace(
                &mut self.previous_owners[province.id as usize],
                province.owner,
            );
            if province.owner == Some(boss) {
                if let Some(owner) = previous.filter(|&owner| !state.are_allied(boss, owner)) {
                    lost_provinces.insert(owner);
                }
            }
        }
        if !lost_provinces.is_empty() {
            self.exposed_to_cut.extend(
                state
                    .units
                    .values()
                    .filter(|u| u.hp > 0 && u.supplied && lost_provinces.contains(&u.owner))
                    .map(|u| u.id),
            );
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
