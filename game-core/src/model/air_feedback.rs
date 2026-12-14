use super::*;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AirFeedback {
    pub enemy_hp_lost: u64,
    pub own_hp_lost: u64,
    pub fuel_reserved_liters: i64,
    pub fuel_refunded_liters: i64,
    pub identified_units: BTreeSet<UnitId>,
    pub losses_by_target: BTreeMap<ProvinceId, u64>,
}

impl GameState {
    pub(crate) fn boss_air_feedback(&mut self, player: PlayerId) -> Option<&mut AirFeedback> {
        self.config
            .boss_policies
            .contains_key(&player)
            .then(|| self.air_feedback.entry(player).or_default())
    }

    pub(crate) fn sample_boss_air_detection(&mut self) {
        let players: Vec<_> = self.config.boss_policies.keys().copied().collect();
        let Some(player) = crate::bot::active_bot(self.tick, &players) else {
            return;
        };
        if !self
            .armies
            .values()
            .any(|a| a.owner == player && a.air_mission.is_some())
        {
            return;
        }
        let mut friendly = self.allies_of(player);
        friendly.insert(player);
        let (_, ids) = self.aircraft_detection(&friendly, Some(player));
        if let Some(report) = self.boss_air_feedback(player) {
            report.identified_units.extend(ids);
        }
    }

    pub(crate) fn record_air_damage(
        &mut self,
        unit_id: UnitId,
        hp_lost: u64,
        attacker: Option<(PlayerId, ArmyId)>,
    ) {
        if let Some((player, army)) = attacker {
            if self.config.boss_policies.contains_key(&player)
                && self.armies.get(&army).is_some_and(|a| {
                    a.units.iter().any(|id| {
                        self.units
                            .get(id)
                            .is_some_and(|u| u.kind == UnitKind::Aircraft)
                    })
                })
            {
                if let Some(report) = self.boss_air_feedback(player) {
                    report.enemy_hp_lost = report.enemy_hp_lost.saturating_add(hp_lost);
                }
            }
        }
        let Some(unit) = self
            .units
            .get(&unit_id)
            .filter(|u| u.kind == UnitKind::Aircraft)
        else {
            return;
        };
        let owner = unit.owner;
        if !self.config.boss_policies.contains_key(&owner) {
            return;
        }
        let target = self
            .army_of_unit(unit_id)
            .and_then(|id| self.armies.get(&id))
            .and_then(|a| a.air_mission.as_ref())
            .map(|m| m.target);
        let Some(report) = self.boss_air_feedback(owner) else {
            return;
        };
        report.own_hp_lost = report.own_hp_lost.saturating_add(hp_lost);
        if let Some(target) = target {
            let losses = report.losses_by_target.entry(target).or_default();
            *losses = losses.saturating_add(hp_lost);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registra_dano_de_aeronave_e_perda_da_frota_do_chefe() {
        let mut state = GameState::demo();
        state.config.boss_policies.insert(1, Default::default());
        state.config.boss_policies.insert(2, Default::default());
        let spawn = |state: &mut GameState, id, owner| {
            state.spawn_army_for_unit(Unit {
                id,
                owner,
                kind: UnitKind::Aircraft,
                hp: 100,
                location: 1,
                movement: None,
                supplied: true,
            })
        };
        let army = spawn(&mut state, 100, 1);
        spawn(&mut state, 101, 2);
        state.record_air_damage(101, 20, Some((1, army)));
        assert_eq!(state.air_feedback[&1].enemy_hp_lost, 20);
        assert_eq!(state.air_feedback[&2].own_hp_lost, 20);
    }
}
