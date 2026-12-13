use game_core::{model::ScenarioPlayer, Scenario, World};
use std::collections::BTreeMap;

pub(crate) fn country_code<'a>(world: &'a World, player: &ScenarioPlayer) -> Option<&'a str> {
    let code = player.provinces.first()?;
    world
        .provinces
        .iter()
        .find(|province| province.country == *code || province.iso == *code)
        .map(|province| province.country.as_str())
}

pub(crate) fn apply_lineups(
    world: &World,
    selected: &Scenario,
    world_scenario: &Scenario,
) -> Scenario {
    let lineups: BTreeMap<_, _> = world_scenario
        .players
        .iter()
        .filter_map(|player| Some((country_code(world, player)?, player)))
        .collect();
    let mut scenario = selected.clone();
    for player in &mut scenario.players {
        if let Some(source) = country_code(world, player).and_then(|code| lineups.get(code)) {
            player.starting_units.clone_from(&source.starting_units);
            player
                .starting_unit_models
                .clone_from(&source.starting_unit_models);
        }
    }
    scenario
}
