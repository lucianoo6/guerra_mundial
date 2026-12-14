use super::*;
use crate::{
    engine::economy::{location_has_supply, supply_network},
    view::PlayerView,
};

/// Estima a perda de suprimento de forças identificadas usando somente construções reveladas.
pub(super) struct Targets<'a> {
    state: &'a GameState,
    player: PlayerId,
    contested: &'a BTreeSet<ProvinceId>,
    known_buildings: BTreeSet<ProvinceId>,
    enemies: BTreeMap<PlayerId, Vec<ProvinceId>>,
    baseline: BTreeMap<PlayerId, BTreeSet<ProvinceId>>,
    scores: BTreeMap<ProvinceId, i64>,
}

impl<'a> Targets<'a> {
    pub(super) fn new(
        state: &'a GameState,
        player: PlayerId,
        view: Option<&PlayerView>,
        contested: &'a BTreeSet<ProvinceId>,
    ) -> Self {
        let mut enemies = BTreeMap::<_, Vec<_>>::new();
        let mut known_buildings = BTreeSet::new();
        if let Some(view) = view {
            known_buildings.extend(view.provinces.values().filter(|p| p.visible).map(|p| p.id));
            for unit in view.units.values().filter(|u| u.hp > 0 && u.supplied) {
                if !state.are_allied(player, unit.owner) {
                    enemies.entry(unit.owner).or_default().push(unit.location);
                }
            }
        }
        Self {
            state,
            player,
            contested,
            known_buildings,
            enemies,
            baseline: BTreeMap::new(),
            scores: BTreeMap::new(),
        }
    }

    pub(super) fn score(&mut self, target: ProvinceId) -> i64 {
        if let Some(&score) = self.scores.get(&target) {
            return score;
        }
        let Some(owner) = self.state.provinces.get(&target).and_then(|p| p.owner) else {
            return 0;
        };
        let Some(locations) = self.enemies.get(&owner) else {
            return 0;
        };
        let baseline = self.baseline.entry(owner).or_insert_with(|| {
            supply_network(
                self.state,
                owner,
                self.contested,
                Some(&self.known_buildings),
            )
        });
        if !baseline.contains(&target) || self.state.are_allied(self.player, owner) {
            return 0;
        }
        let mut blocked = self.contested.clone();
        blocked.insert(target);
        let after = supply_network(self.state, owner, &blocked, Some(&self.known_buildings));
        let score = locations
            .iter()
            .filter(|&&location| {
                location != target
                    && location_has_supply(&self.state.provinces, baseline, location)
                    && !location_has_supply(&self.state.provinces, &after, location)
            })
            .count() as i64;
        self.scores.insert(target, score);
        score
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chefe_prioriza_corte_apenas_com_perda_estimada_de_suprimento() {
        let mut state = GameState::demo();
        let template = state.provinces[&1].clone();
        state.provinces.clear();
        state.players.get_mut(&2).unwrap().core_provinces = BTreeSet::from([1]);
        for id in 1..=4 {
            let mut province = template.clone();
            province.id = id;
            province.owner = Some(if id == 4 { 1 } else { 2 });
            province.buildings.clear();
            province.neighbors = [id - 1, id + 1]
                .into_iter()
                .filter(|neighbor| (1..=4).contains(neighbor))
                .map(|id| Neighbor {
                    id,
                    km: 10,
                    sea: false,
                })
                .collect();
            state.provinces.insert(id, province);
        }
        let contested = BTreeSet::new();
        let mut targets = Targets::new(&state, 1, None, &contested);
        assert_eq!(targets.score(2), 0);
        targets.enemies.insert(2, vec![4]);
        assert_eq!(targets.score(2), 1);
        assert_eq!(targets.score(4), 0);
    }
}
