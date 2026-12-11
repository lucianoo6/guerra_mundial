use super::{Arc, BTreeMap, MatchManager, Scenario, World};
use game_core::model::ScenarioPlayer;

pub(super) fn country_code<'a>(world: &'a World, player: &ScenarioPlayer) -> Option<&'a str> {
    let code = player.provinces.first()?;
    world
        .provinces
        .iter()
        .find(|province| province.country == *code || province.iso == *code)
        .map(|province| province.country.as_str())
}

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
        let lineups: BTreeMap<_, _> = world_scenario
            .players
            .iter()
            .filter_map(|player| Some((country_code(&self.world, player)?, player)))
            .collect();
        let mut scenario = selected.as_ref().clone();
        for player in &mut scenario.players {
            if let Some(source) =
                country_code(&self.world, player).and_then(|code| lineups.get(code))
            {
                player.starting_units.clone_from(&source.starting_units);
                player
                    .starting_unit_models
                    .clone_from(&source.starting_unit_models);
            }
        }
        Ok(Arc::new(scenario))
    }
}
