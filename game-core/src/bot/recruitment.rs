use super::*;
use crate::config::UnitDefinition;

pub(super) fn recruit(
    state: &GameState,
    player: &Player,
    visible: &BTreeMap<UnitId, Unit>,
    frontier: &BTreeSet<ProvinceId>,
    budget: &mut Resources,
    slots: usize,
    commands: &mut Vec<Command>,
) {
    if slots == 0 {
        return;
    }
    let mut composition = BTreeMap::<UnitKind, i128>::new();
    let mut supplied = BTreeSet::new();
    for unit in state
        .units
        .values()
        .filter(|u| u.owner == player.id && u.hp > 0)
    {
        *composition.entry(unit.kind).or_default() += 1;
        if unit.supplied {
            supplied.insert(unit.location);
        }
    }
    for order in state.production.iter().filter(|o| o.owner == player.id) {
        *composition.entry(order.kind).or_default() += 1;
    }
    let mut threats = BTreeMap::<ProvinceId, BTreeMap<UnitKind, i128>>::new();
    for unit in visible
        .values()
        .filter(|u| u.hp > 0 && !state.are_allied(u.owner, player.id))
    {
        *threats
            .entry(unit.location)
            .or_default()
            .entry(unit.kind)
            .or_default() += i128::from(unit.hp);
    }
    let sites: Vec<_> = state
        .provinces
        .values()
        .filter(|p| !p.is_sea && p.owner == Some(player.id))
        .map(|site| {
            let local = std::iter::once(site.id)
                .chain(site.neighbors.iter().map(|n| n.id))
                .filter_map(|id| threats.get(&id))
                .flat_map(|kinds| kinds.iter())
                .fold(
                    BTreeMap::<UnitKind, i128>::new(),
                    |mut counts, (&kind, &hp)| {
                        *counts.entry(kind).or_default() += hp;
                        counts
                    },
                );
            (site, local)
        })
        .collect();

    for _ in 0..slots {
        let mut best = None;
        for (site, local) in &sites {
            for definition in state.config.unit_definitions.values() {
                if !eligible(definition, site, player, budget) {
                    continue;
                }
                let score = score(definition, player, budget, &composition, local);
                let rating = (
                    score,
                    supplied.contains(&site.id),
                    frontier.contains(&site.id),
                    site.is_key_province,
                );
                if best
                    .as_ref()
                    .is_none_or(|(previous, _, _)| rating > *previous)
                {
                    best = Some((rating, site.id, definition));
                }
            }
        }
        let Some((_, province, definition)) = best else {
            break;
        };
        budget.sub(&definition.stats.cost);
        *composition.entry(definition.kind).or_default() += 1;
        commands.push(Command::ProduceUnit {
            province,
            definition_id: definition.id.clone(),
        });
    }
}

fn eligible(
    definition: &UnitDefinition,
    site: &Province,
    player: &Player,
    budget: &Resources,
) -> bool {
    let stats = &definition.stats;
    budget.can_afford(&stats.cost)
        && stats
            .required_tech
            .as_ref()
            .is_none_or(|tech| player.researched_techs.contains(tech))
        && stats
            .required_building
            .is_none_or(|building| site.has_operational_building(building))
        && match definition.kind {
            UnitKind::Aircraft => {
                site.has_operational_building(BuildingKind::Airbase) && player.fuel_aviation > 0
            }
            // O chefe precisa ter uma ordem naval útil antes de investir numa frota.
            UnitKind::Navy => false,
            _ => true,
        }
}

fn score(
    definition: &UnitDefinition,
    player: &Player,
    budget: &Resources,
    composition: &BTreeMap<UnitKind, i128>,
    threats: &BTreeMap<UnitKind, i128>,
) -> i128 {
    let stats = &definition.stats;
    let count = composition.get(&definition.kind).copied().unwrap_or(0);
    let infantry = composition.get(&UnitKind::Infantry).copied().unwrap_or(0);
    let mut effectiveness = i128::from(stats.attack.max(1)) * 100;
    let threat_hp = threats.values().sum::<i128>();
    if threat_hp > 0 {
        effectiveness = threats
            .iter()
            .map(|(&kind, &hp)| {
                let relevant = kind != UnitKind::Aircraft
                    || matches!(definition.kind, UnitKind::AntiAir | UnitKind::Aircraft);
                hp * i128::from(stats.attack.max(1))
                    * i128::from(stats.bonus_against(kind))
                    * i128::from(relevant)
            })
            .sum::<i128>()
            / threat_hp;
    }
    let needs_occupier = definition.kind == UnitKind::Infantry
        && infantry < composition.values().sum::<i128>() - infantry;
    let durability = i128::from(stats.max_hp.max(1)) + i128::from(stats.defense.max(0));
    let strength = effectiveness + durability + i128::from(stats.attack_range_km);
    let funding = resource_pressure(stats.cost, budget) + resource_pressure(stats.upkeep, budget);
    let fuel = if definition.kind == UnitKind::Aircraft {
        player.fuel_aviation
    } else {
        player.fuel_ground
    };
    let consumption = i128::from(stats.movement_fuel_milliliters_per_km());
    let fuel_pressure = consumption * 100 / i128::from(fuel.max(1));
    let pressure = 100 + funding + fuel_pressure;
    let duration = i128::from(stats.build_ticks.max(1));
    strength * 1_000_000 * (1 + i128::from(needs_occupier)) / (pressure * duration * (count + 1))
}

fn resource_pressure(cost: Resources, budget: &Resources) -> i128 {
    [
        (cost.money, budget.money),
        (cost.metal, budget.metal),
        (cost.oil, budget.oil),
    ]
    .into_iter()
    .map(|(spent, available)| i128::from(spent.max(0)) * 100 / i128::from(available.max(1)))
    .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chefe_prefere_modelo_mais_eficiente_contra_alvo_visivel() {
        let state = GameState::demo();
        let player = &state.players[&1];
        let weak = UnitDefinition {
            id: "one".into(),
            name: "One".into(),
            kind: UnitKind::Tank,
            stats: state.config.unit(UnitKind::Tank).clone(),
        };
        let mut best = weak.clone();
        best.stats.bonus_vs.insert(UnitKind::Tank, 300);
        let threats = BTreeMap::from([(UnitKind::Tank, 200)]);
        let units = BTreeMap::new();
        assert!(
            score(&best, player, &player.resources, &units, &threats)
                > score(&weak, player, &player.resources, &units, &threats)
        );
    }
}
