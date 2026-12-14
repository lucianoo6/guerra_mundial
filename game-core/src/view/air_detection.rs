use super::*;

impl GameState {
    pub(crate) fn aircraft_detection(
        &self,
        friendly_owners: &BTreeSet<PlayerId>,
        observer: Option<PlayerId>,
    ) -> (BTreeSet<UnitId>, BTreeSet<UnitId>) {
        let mut air_sensors = BTreeMap::<[i32; 2], (u32, u32)>::new();
        let mut aircraft_positions = BTreeMap::new();
        if !self.config.air_centers.is_empty() {
            for army in self
                .armies
                .values()
                .filter(|a| a.air_mission.is_some() || a.movement.is_some())
            {
                let Some(position) = army
                    .air_mission
                    .as_ref()
                    .and_then(|mission| crate::commands::air_current_point(self, army, mission))
                    .or_else(|| {
                        radar_position(
                            &self.config.air_centers,
                            army.location,
                            army.movement.as_ref(),
                        )
                    })
                else {
                    continue;
                };
                for id in &army.units {
                    let Some(unit) = self
                        .units
                        .get(id)
                        .filter(|u| u.hp > 0 && u.kind == UnitKind::Aircraft)
                    else {
                        continue;
                    };
                    aircraft_positions.insert(*id, position);
                    if friendly_owners.contains(&army.owner)
                        && observer.is_none_or(|id| id == army.owner)
                    {
                        let range = self
                            .stats_for_unit(unit)
                            .effective_radar_range_km()
                            .saturating_add(
                                u32::from(self.tech_vision_bonus(unit.owner, unit.kind))
                                    * VISION_KM_PER_LEVEL,
                            );
                        let ranges = air_sensors.entry(position).or_default();
                        ranges.0 = ranges.0.max(range);
                        if self.stats_for_unit(unit).low_flight {
                            ranges.1 = ranges.1.max(range);
                        }
                    }
                }
            }
        }
        let mut air_contacts = BTreeSet::new();
        let mut air_identified = BTreeSet::new();
        if !air_sensors.is_empty() {
            for unit in self.units.values().filter(|u| {
                u.hp > 0 && !friendly_owners.contains(&u.owner) && !self.unit_is_stealth(u)
            }) {
                let Some(position) = aircraft_positions.get(&unit.id).copied().or_else(|| {
                    radar_position(
                        &self.config.air_centers,
                        unit.location,
                        unit.movement.as_ref(),
                    )
                }) else {
                    continue;
                };
                for (&center, &(range, low_range)) in &air_sensors {
                    if range == 0
                        || center[1].abs_diff(position[1])
                            > range.saturating_mul(crate::commands::MICRODEG_PER_KM_BOUND)
                    {
                        continue;
                    }
                    let distance = crate::commands::air_point_distance_km(center, position);
                    if distance <= range {
                        if unit.kind == UnitKind::Aircraft
                            || (low_range > 0 && distance <= low_range)
                        {
                            air_identified.insert(unit.id);
                            break;
                        }
                        air_contacts.insert(unit.id);
                    }
                }
            }
        }

        (air_contacts, air_identified)
    }
}
