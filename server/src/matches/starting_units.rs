use super::{Arc, MatchManager, Scenario};

use crate::scenario_lineups::apply_lineups;
pub(super) use crate::scenario_lineups::country_code;

impl MatchManager {
    pub(super) fn scenario_for_match(&self, key: &str) -> Result<Arc<Scenario>, String> {
        let scenarios = self
            .scenarios
            .read()
            .map_err(|_| "Cenários indisponíveis.")?;
        let selected = scenarios
            .get(key)
            .ok_or_else(|| format!("Cenário desconhecido: '{key}'"))?;
        let Some(world_scenario) = scenarios
            .get("world_50")
            .filter(|world| !Arc::ptr_eq(world, selected))
        else {
            return Ok(Arc::clone(selected));
        };

        // O painel grava no cenário mundial. O código do país vincula as
        // composições mesmo quando os IDs de jogador diferem entre cenários.
        Ok(Arc::new(apply_lineups(
            &self.world,
            selected,
            world_scenario,
        )))
    }
}

impl MatchManager {
    pub(crate) fn boss_countries(&self) -> Result<Vec<crate::admin_bots::BossCountry>, String> {
        let scenarios = self
            .scenarios
            .read()
            .map_err(|_| "Cenários indisponíveis.")?;
        Ok(scenarios
            .iter()
            .flat_map(|(key, scenario)| {
                scenario.players.iter().filter_map(move |player| {
                    Some(crate::admin_bots::BossCountry {
                        scenario: key.clone(),
                        country: country_code(&self.world, player)?.to_owned(),
                        name: player.name.clone(),
                    })
                })
            })
            .collect())
    }
}
