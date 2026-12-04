//! Visão filtrada por Fog of War (calculada no servidor) e protocolo de deltas.

use crate::config::GameConfig;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerPublicInfo {
    pub id: PlayerId,
    pub name: String,
    /// Recursos são enviados apenas para o próprio jogador (nunca vaza economia inimiga).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<Resources>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvinceView {
    pub id: ProvinceId,
    pub name: String,
    pub owner: Option<PlayerId>,
    #[serde(default)]
    pub terrain: Terrain,
    pub visible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub income: Option<Resources>,
}

/// Snapshot completo filtrado pela Fog of War de `viewer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerView {
    pub tick: u64,
    pub viewer: PlayerId,
    pub finished: bool,
    pub winner: Option<PlayerId>,
    pub config: GameConfig,
    pub players: BTreeMap<PlayerId, PlayerPublicInfo>,
    pub provinces: BTreeMap<ProvinceId, ProvinceView>,
    /// Apenas unidades em províncias visíveis a `viewer` (rotas inimigas filtradas).
    pub units: BTreeMap<UnitId, Unit>,
    /// Apenas exércitos em províncias visíveis a `viewer` (rotas inimigas filtradas).
    #[serde(default)]
    pub armies: BTreeMap<ArmyId, Army>,
    /// Apenas a fila de produção do próprio `viewer`.
    pub production: Vec<ProductionOrder>,
    pub alliances: BTreeSet<(PlayerId, PlayerId)>,
    pub alliance_proposals: BTreeSet<(PlayerId, PlayerId)>,
}

/// Delta incremental entre dois `PlayerView` consecutivos do mesmo jogador.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateDelta {
    pub tick: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winner: Option<Option<PlayerId>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub my_resources: Option<Resources>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provinces_changed: Vec<ProvinceView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units_upsert: Vec<Unit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units_removed: Vec<UnitId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub armies_upsert: Vec<Army>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub armies_removed: Vec<ArmyId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub production: Option<Vec<ProductionOrder>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alliances: Option<BTreeSet<(PlayerId, PlayerId)>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alliance_proposals: Option<BTreeSet<(PlayerId, PlayerId)>>,
}

fn sanitize_movement(
    mv: Option<&Movement>,
    owner: PlayerId,
    viewer: PlayerId,
    state: &GameState,
    visible_set: &BTreeSet<ProvinceId>,
) -> Option<Movement> {
    let mv = mv?;
    if state.are_allied(owner, viewer) {
        return Some(mv.clone());
    }
    // Para forças hostis visíveis: nunca revela pontos futuros fora da visão.
    // Mantém apenas o próximo passo imediato se ele também estiver visível.
    let mut safe_path = VecDeque::new();
    if let Some(&next_hop) = mv.path.front() {
        if visible_set.contains(&next_hop) {
            safe_path.push_back(next_hop);
        }
    }
    Some(Movement {
        path: safe_path,
        ticks_left: mv.ticks_left,
        ticks_total: mv.ticks_total,
        retreating: mv.retreating,
    })
}

impl GameState {
    /// Calcula o conjunto de províncias visíveis para `viewer` (próprias + aliadas + alcance das unidades).
    pub fn visible_provinces_for(&self, viewer: PlayerId) -> BTreeSet<ProvinceId> {
        let mut friendly = self.allies_of(viewer);
        friendly.insert(viewer);

        let mut max_depth: BTreeMap<ProvinceId, u8> = BTreeMap::new();
        for p in self.provinces.values() {
            if p.owner.is_some_and(|o| friendly.contains(&o)) {
                max_depth
                    .entry(p.id)
                    .and_modify(|d| *d = (*d).max(1))
                    .or_insert(1);
            }
        }
        for u in self.units.values() {
            if friendly.contains(&u.owner) {
                let r = self.config.unit(u.kind).vision_range;
                max_depth
                    .entry(u.location)
                    .and_modify(|d| *d = (*d).max(r))
                    .or_insert(r);
            }
        }

        let mut visible = BTreeSet::new();
        let mut best_rem: BTreeMap<ProvinceId, u8> = BTreeMap::new();
        let mut queue: VecDeque<(ProvinceId, u8)> = VecDeque::new();

        for (pid, depth) in max_depth {
            visible.insert(pid);
            best_rem.insert(pid, depth);
            if depth > 0 {
                queue.push_back((pid, depth));
            }
        }

        while let Some((cur, rem)) = queue.pop_front() {
            if rem == 0 {
                continue;
            }
            let Some(p) = self.provinces.get(&cur) else {
                continue;
            };
            let next_rem = rem - 1;
            for nb in &p.neighbors {
                visible.insert(nb.id);
                if next_rem > 0 && best_rem.get(&nb.id).copied().unwrap_or(0) < next_rem {
                    best_rem.insert(nb.id, next_rem);
                    queue.push_back((nb.id, next_rem));
                }
            }
        }

        visible
    }

    /// Gera a visão completa filtrada por Fog of War para o jogador `viewer`.
    pub fn visible_for(&self, viewer: PlayerId) -> PlayerView {
        let visible_set = self.visible_provinces_for(viewer);

        let players = self
            .players
            .values()
            .map(|pl| {
                (
                    pl.id,
                    PlayerPublicInfo {
                        id: pl.id,
                        name: pl.name.clone(),
                        resources: (pl.id == viewer).then_some(pl.resources),
                    },
                )
            })
            .collect();

        let provinces = self
            .provinces
            .values()
            .map(|p| {
                let vis = visible_set.contains(&p.id);
                (
                    p.id,
                    ProvinceView {
                        id: p.id,
                        name: p.name.clone(),
                        owner: p.owner,
                        terrain: p.terrain,
                        visible: vis,
                        income: vis.then_some(p.income),
                    },
                )
            })
            .collect();

        let units = self
            .units
            .iter()
            .filter(|(_, u)| visible_set.contains(&u.location))
            .map(|(&id, u)| {
                let mut cloned = u.clone();
                cloned.movement =
                    sanitize_movement(u.movement.as_ref(), u.owner, viewer, self, &visible_set);
                (id, cloned)
            })
            .collect();

        let armies = self
            .armies
            .iter()
            .filter(|(_, a)| visible_set.contains(&a.location))
            .map(|(&id, a)| {
                let mut cloned = a.clone();
                cloned.movement =
                    sanitize_movement(a.movement.as_ref(), a.owner, viewer, self, &visible_set);
                (id, cloned)
            })
            .collect();

        let production = self
            .production
            .iter()
            .filter(|o| o.owner == viewer)
            .cloned()
            .collect();

        let alliance_proposals = self
            .alliance_proposals
            .iter()
            .copied()
            .filter(|&(a, b)| a == viewer || b == viewer)
            .collect();

        PlayerView {
            tick: self.tick,
            viewer,
            finished: self.finished,
            winner: self.winner,
            config: self.config.clone(),
            players,
            provinces,
            units,
            armies,
            production,
            alliances: self.alliances.clone(),
            alliance_proposals,
        }
    }
}

impl StateDelta {
    /// Calcula apenas as diferenças entre a visão anterior e a nova visão do mesmo jogador.
    pub fn diff(prev: &PlayerView, next: &PlayerView) -> Self {
        let prev_res = prev.players.get(&prev.viewer).and_then(|p| p.resources);
        let next_res = next.players.get(&next.viewer).and_then(|p| p.resources);
        let my_resources = if prev_res != next_res { next_res } else { None };

        let mut provinces_changed = Vec::new();
        for (pid, np) in &next.provinces {
            if prev.provinces.get(pid) != Some(np) {
                provinces_changed.push(np.clone());
            }
        }

        let mut units_upsert = Vec::new();
        for (uid, nu) in &next.units {
            if prev.units.get(uid) != Some(nu) {
                units_upsert.push(nu.clone());
            }
        }

        let mut units_removed = Vec::new();
        for &uid in prev.units.keys() {
            if !next.units.contains_key(&uid) {
                units_removed.push(uid);
            }
        }

        let mut armies_upsert = Vec::new();
        for (aid, na) in &next.armies {
            if prev.armies.get(aid) != Some(na) {
                armies_upsert.push(na.clone());
            }
        }

        let mut armies_removed = Vec::new();
        for &aid in prev.armies.keys() {
            if !next.armies.contains_key(&aid) {
                armies_removed.push(aid);
            }
        }

        Self {
            tick: next.tick,
            finished: (prev.finished != next.finished).then_some(next.finished),
            winner: (prev.winner != next.winner).then_some(next.winner),
            my_resources,
            provinces_changed,
            units_upsert,
            units_removed,
            armies_upsert,
            armies_removed,
            production: (prev.production != next.production).then(|| next.production.clone()),
            alliances: (prev.alliances != next.alliances).then(|| next.alliances.clone()),
            alliance_proposals: (prev.alliance_proposals != next.alliance_proposals)
                .then(|| next.alliance_proposals.clone()),
        }
    }
}

impl PlayerView {
    /// Aplica um delta incremental sobre a visão anterior.
    pub fn apply_delta(&mut self, delta: &StateDelta) {
        self.tick = delta.tick;
        if let Some(f) = delta.finished {
            self.finished = f;
        }
        if let Some(w) = delta.winner {
            self.winner = w;
        }
        if let Some(res) = delta.my_resources {
            if let Some(pl) = self.players.get_mut(&self.viewer) {
                pl.resources = Some(res);
            }
        }
        for p in &delta.provinces_changed {
            self.provinces.insert(p.id, p.clone());
        }
        for uid in &delta.units_removed {
            self.units.remove(uid);
        }
        for u in &delta.units_upsert {
            self.units.insert(u.id, u.clone());
        }
        for aid in &delta.armies_removed {
            self.armies.remove(aid);
        }
        for a in &delta.armies_upsert {
            self.armies.insert(a.id, a.clone());
        }
        if let Some(ref prod) = delta.production {
            self.production = prod.clone();
        }
        if let Some(ref a) = delta.alliances {
            self.alliances = a.clone();
        }
        if let Some(ref p) = delta.alliance_proposals {
            self.alliance_proposals = p.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{apply, Command};
    use crate::engine::tick;

    #[test]
    fn fog_of_war_oculta_unidades_recursos_e_producao_inimiga() {
        let mut s = GameState::demo();
        apply(
            &mut s,
            2,
            Command::Produce {
                province: 4,
                kind: UnitKind::Infantry,
            },
        )
        .unwrap();

        let v1 = s.visible_for(1);
        assert!(v1.provinces[&1].visible);
        assert!(v1.provinces[&2].visible);
        assert!(!v1.provinces[&3].visible);
        assert!(!v1.provinces[&4].visible);
        assert!(v1.players[&1].resources.is_some());
        assert!(v1.players[&2].resources.is_none());
        assert!(v1.production.is_empty());

        let build = s.config.unit(UnitKind::Infantry).build_ticks;
        for _ in 0..build {
            tick(&mut s);
        }
        let v1_after = s.visible_for(1);
        assert!(!v1_after.units.contains_key(&1));

        s.units.insert(
            99,
            Unit {
                id: 99,
                owner: 1,
                kind: UnitKind::Aircraft,
                hp: 120,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
        let v1_recon = s.visible_for(1);
        assert!(v1_recon.provinces[&4].visible);
        assert!(v1_recon.units.contains_key(&1));
    }

    #[test]
    fn fog_nao_revela_rotas_inimigas_fora_da_visao() {
        let mut s = GameState::demo();
        // Unidade inimiga fora de visão (província 4) marchando para 2.
        let hidden_army = s.spawn_army_for_unit(Unit {
            id: 10,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 4,
            movement: None,
            supplied: true,
        });
        apply(
            &mut s,
            2,
            Command::MoveArmy {
                army: hidden_army,
                to: 2,
            },
        )
        .unwrap();

        // Unidade inimiga visível (província 2) marchando de volta para província 4 (fora de visão).
        let border_army = s.spawn_army_for_unit(Unit {
            id: 11,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        });
        apply(
            &mut s,
            2,
            Command::MoveArmy {
                army: border_army,
                to: 4,
            },
        )
        .unwrap();

        // Unidade própria de J1 marchando para 4 mantém a rota completa.
        let own_army = s.spawn_army_for_unit(Unit {
            id: 12,
            owner: 1,
            kind: UnitKind::Tank,
            hp: 200,
            location: 1,
            movement: None,
            supplied: true,
        });
        apply(
            &mut s,
            1,
            Command::MoveArmy {
                army: own_army,
                to: 4,
            },
        )
        .unwrap();

        let v1 = s.visible_for(1);
        // Unidade/exército fora da visão nem existe no PlayerView de J1.
        assert!(!v1.units.contains_key(&10));
        assert!(!v1.armies.contains_key(&hidden_army));

        // Unidade inimiga na fronteira visível não vaza waypoints em território oculto (3, 4).
        let seen_enemy_mv = v1.armies[&border_army].movement.as_ref().unwrap();
        assert!(seen_enemy_mv.path.is_empty());

        // Exército próprio de J1 recebe rota completa [2, 3, 4] e ticks_total.
        let own_mv = v1.armies[&own_army].movement.as_ref().unwrap();
        assert_eq!(
            own_mv.path.iter().copied().collect::<Vec<_>>(),
            vec![2, 3, 4]
        );
        assert!(own_mv.ticks_total >= 1);
    }

    #[test]
    fn aliancas_compartilham_visao_impedem_combate_e_podem_ser_rompidas() {
        let mut s = GameState::demo();
        s.units.insert(
            1,
            Unit {
                id: 1,
                owner: 1,
                kind: UnitKind::Infantry,
                hp: 100,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
        s.units.insert(
            2,
            Unit {
                id: 2,
                owner: 2,
                kind: UnitKind::Infantry,
                hp: 100,
                location: 2,
                movement: None,
                supplied: true,
            },
        );

        apply(&mut s, 1, Command::ProposeAlliance { target: 2 }).unwrap();
        apply(&mut s, 2, Command::AcceptAlliance { from: 1 }).unwrap();
        assert!(s.are_allied(1, 2));

        assert!(s.visible_for(1).provinces[&4].visible);

        tick(&mut s);
        assert_eq!(s.units[&1].hp, 100);
        assert_eq!(s.units[&2].hp, 100);

        apply(&mut s, 1, Command::BreakAlliance { target: 2 }).unwrap();
        assert!(!s.are_allied(1, 2));
        tick(&mut s);
        assert!(s.units[&1].hp < 100);
        assert!(s.units[&2].hp < 100);
    }

    #[test]
    fn delta_reconstroi_visao_identica_ao_snapshot() {
        let mut s = GameState::demo();
        let mut reconstructed = s.visible_for(1);

        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Tank,
            },
        )
        .unwrap();
        for _ in 0..12 {
            tick(&mut s);
            let actual = s.visible_for(1);
            let delta = StateDelta::diff(&reconstructed, &actual);
            reconstructed.apply_delta(&delta);
            assert_eq!(reconstructed, actual);
        }
    }
}
