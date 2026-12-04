use crate::config::GameConfig;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

/// Ordens que um jogador pode dar. Chegam pelo WebSocket em JSON.
/// O `player` NÃO faz parte do comando: é derivado da sessão autenticada no servidor.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Command {
    Produce {
        province: ProvinceId,
        kind: UnitKind,
    },
    Move {
        unit: UnitId,
        to: ProvinceId,
    },
    /// Retirada tática para uma província adjacente sem forças hostis.
    Retreat {
        unit: UnitId,
        to: ProvinceId,
    },
    /// Forma um exército unificado com unidades do jogador na mesma província.
    FormArmy {
        units: Vec<UnitId>,
    },
    /// Divide um exército extraindo um subconjunto de unidades para um novo exército.
    SplitArmy {
        army: ArmyId,
        units: Vec<UnitId>,
    },
    /// Move um exército inteiro junto (na velocidade da unidade mais lenta).
    MoveArmy {
        army: ArmyId,
        to: ProvinceId,
    },
    /// Retirada tática de um exército inteiro para um vizinho seguro.
    RetreatArmy {
        army: ArmyId,
        to: ProvinceId,
    },
    ProposeAlliance {
        target: PlayerId,
    },
    AcceptAlliance {
        from: PlayerId,
    },
    BreakAlliance {
        target: PlayerId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum CommandError {
    GameFinished,
    UnknownPlayer,
    UnknownProvince,
    UnknownUnit,
    UnknownArmy,
    NotYourProvince,
    NotYourUnit,
    NotYourArmy,
    NotEnoughResources,
    NoPath,
    NotAdjacent,
    DestinationHostile,
    InvalidTarget,
    AlreadyAllied,
    NoPendingProposal,
    NotAllied,
    EmptySelection,
    UnitsNotInSameProvince,
    InvalidSplit,
}

fn army_unit_kinds(state: &GameState, unit_ids: &[UnitId]) -> Vec<UnitKind> {
    unit_ids
        .iter()
        .filter_map(|uid| state.units.get(uid).map(|u| u.kind))
        .collect()
}

fn set_army_movement(state: &mut GameState, army_id: ArmyId, mv: Option<Movement>) {
    let members = match state.armies.get_mut(&army_id) {
        Some(a) => {
            a.movement = mv.clone();
            a.units.clone()
        }
        None => return,
    };
    for uid in members {
        if let Some(u) = state.units.get_mut(&uid) {
            u.movement = mv.clone();
        }
    }
}

pub fn apply(state: &mut GameState, player: PlayerId, cmd: Command) -> Result<(), CommandError> {
    if state.finished {
        return Err(CommandError::GameFinished);
    }
    if !state.players.contains_key(&player) {
        return Err(CommandError::UnknownPlayer);
    }
    match cmd {
        Command::Produce { province, kind } => {
            let prov = state
                .provinces
                .get(&province)
                .ok_or(CommandError::UnknownProvince)?;
            if prov.owner != Some(player) {
                return Err(CommandError::NotYourProvince);
            }
            let stats = state.config.unit(kind).clone();
            let pl = state
                .players
                .get_mut(&player)
                .ok_or(CommandError::UnknownPlayer)?;
            if !pl.resources.can_afford(&stats.cost) {
                return Err(CommandError::NotEnoughResources);
            }
            pl.resources.sub(&stats.cost);
            state.production.push(ProductionOrder {
                owner: player,
                province,
                kind,
                ticks_left: stats.build_ticks,
            });
            Ok(())
        }
        Command::Move { unit, to } => {
            if let Some(aid) = state.army_of_unit(unit) {
                return apply(state, player, Command::MoveArmy { army: aid, to });
            }
            if !state.provinces.contains_key(&to) {
                return Err(CommandError::UnknownProvince);
            }
            let (from, kind) = {
                let u = state.units.get(&unit).ok_or(CommandError::UnknownUnit)?;
                if u.owner != player {
                    return Err(CommandError::NotYourUnit);
                }
                (u.location, u.kind)
            };
            let path = find_path(&state.provinces, from, to, kind, &state.config)
                .ok_or(CommandError::NoPath)?;
            let first = *path.front().ok_or(CommandError::NoPath)?;
            let ticks = edge_ticks(&state.provinces, from, first, kind, &state.config)
                .ok_or(CommandError::NoPath)?;
            if let Some(u) = state.units.get_mut(&unit) {
                u.movement = Some(Movement::new(path, ticks, false));
            }
            Ok(())
        }
        Command::Retreat { unit, to } => {
            if let Some(aid) = state.army_of_unit(unit) {
                return apply(state, player, Command::RetreatArmy { army: aid, to });
            }
            if !state.provinces.contains_key(&to) {
                return Err(CommandError::UnknownProvince);
            }
            let (from, kind) = {
                let u = state.units.get(&unit).ok_or(CommandError::UnknownUnit)?;
                if u.owner != player {
                    return Err(CommandError::NotYourUnit);
                }
                (u.location, u.kind)
            };
            let base_ticks = edge_ticks(&state.provinces, from, to, kind, &state.config)
                .ok_or(CommandError::NotAdjacent)?;
            let dest_hostile = state
                .units
                .values()
                .any(|u| u.location == to && !state.are_allied(u.owner, player));
            if dest_hostile {
                return Err(CommandError::DestinationHostile);
            }
            let mut path = VecDeque::new();
            path.push_back(to);
            if let Some(u) = state.units.get_mut(&unit) {
                u.movement = Some(Movement::new(path, (base_ticks / 2).max(1), true));
            }
            Ok(())
        }
        Command::FormArmy { units } => {
            let unique: BTreeSet<UnitId> = units.into_iter().collect();
            if unique.is_empty() {
                return Err(CommandError::EmptySelection);
            }
            let mut common_loc: Option<ProvinceId> = None;
            let mut all_supplied = true;
            for &uid in &unique {
                let u = state.units.get(&uid).ok_or(CommandError::UnknownUnit)?;
                if u.owner != player {
                    return Err(CommandError::NotYourUnit);
                }
                match common_loc {
                    None => common_loc = Some(u.location),
                    Some(loc) if loc != u.location => {
                        return Err(CommandError::UnitsNotInSameProvince);
                    }
                    _ => {}
                }
                if !u.supplied {
                    all_supplied = false;
                }
            }
            let location = common_loc.ok_or(CommandError::EmptySelection)?;

            // Remove as unidades selecionadas de quaisquer exércitos anteriores.
            for army in state.armies.values_mut() {
                army.units.retain(|uid| !unique.contains(uid));
            }
            state.armies.retain(|_, a| !a.units.is_empty());

            let member_vec: Vec<UnitId> = unique.into_iter().collect();
            for &uid in &member_vec {
                if let Some(u) = state.units.get_mut(&uid) {
                    u.movement = None;
                }
            }
            let aid = state.next_army_id.max(1);
            state.next_army_id = aid + 1;
            state.armies.insert(
                aid,
                Army {
                    id: aid,
                    owner: player,
                    location,
                    units: member_vec,
                    movement: None,
                    supplied: all_supplied,
                },
            );
            Ok(())
        }
        Command::SplitArmy { army, units } => {
            let split_set: BTreeSet<UnitId> = units.into_iter().collect();
            if split_set.is_empty() {
                return Err(CommandError::EmptySelection);
            }
            let (location, supplied, remaining) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                let member_set: BTreeSet<UnitId> = a.units.iter().copied().collect();
                if !split_set.is_subset(&member_set) || split_set.len() >= member_set.len() {
                    return Err(CommandError::InvalidSplit);
                }
                let rem: Vec<UnitId> = a
                    .units
                    .iter()
                    .copied()
                    .filter(|uid| !split_set.contains(uid))
                    .collect();
                (a.location, a.supplied, rem)
            };

            if let Some(a) = state.armies.get_mut(&army) {
                a.units = remaining;
            }
            let new_members: Vec<UnitId> = split_set.into_iter().collect();
            for &uid in &new_members {
                if let Some(u) = state.units.get_mut(&uid) {
                    u.movement = None;
                }
            }
            let new_id = state.next_army_id.max(1);
            state.next_army_id = new_id + 1;
            state.armies.insert(
                new_id,
                Army {
                    id: new_id,
                    owner: player,
                    location,
                    units: new_members,
                    movement: None,
                    supplied,
                },
            );
            Ok(())
        }
        Command::MoveArmy { army, to } => {
            if !state.provinces.contains_key(&to) {
                return Err(CommandError::UnknownProvince);
            }
            let (from, kinds) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                let ks = army_unit_kinds(state, &a.units);
                if ks.is_empty() {
                    return Err(CommandError::UnknownArmy);
                }
                (a.location, ks)
            };
            let path = find_army_path(&state.provinces, from, to, &kinds, &state.config)
                .ok_or(CommandError::NoPath)?;
            let first = *path.front().ok_or(CommandError::NoPath)?;
            let ticks = army_edge_ticks(&state.provinces, from, first, &kinds, &state.config)
                .ok_or(CommandError::NoPath)?;
            set_army_movement(state, army, Some(Movement::new(path, ticks, false)));
            Ok(())
        }
        Command::RetreatArmy { army, to } => {
            if !state.provinces.contains_key(&to) {
                return Err(CommandError::UnknownProvince);
            }
            let (from, kinds) = {
                let a = state.armies.get(&army).ok_or(CommandError::UnknownArmy)?;
                if a.owner != player {
                    return Err(CommandError::NotYourArmy);
                }
                let ks = army_unit_kinds(state, &a.units);
                if ks.is_empty() {
                    return Err(CommandError::UnknownArmy);
                }
                (a.location, ks)
            };
            let base_ticks = army_edge_ticks(&state.provinces, from, to, &kinds, &state.config)
                .ok_or(CommandError::NotAdjacent)?;
            let dest_hostile = state
                .units
                .values()
                .any(|u| u.location == to && !state.are_allied(u.owner, player));
            if dest_hostile {
                return Err(CommandError::DestinationHostile);
            }
            let mut path = VecDeque::new();
            path.push_back(to);
            set_army_movement(
                state,
                army,
                Some(Movement::new(path, (base_ticks / 2).max(1), true)),
            );
            Ok(())
        }
        Command::ProposeAlliance { target } => {
            if target == player || !state.players.contains_key(&target) {
                return Err(CommandError::InvalidTarget);
            }
            if state.are_allied(player, target) {
                return Err(CommandError::AlreadyAllied);
            }
            if state.alliance_proposals.remove(&(target, player)) {
                state
                    .alliances
                    .insert(GameState::canonical_pair(player, target));
            } else {
                state.alliance_proposals.insert((player, target));
            }
            Ok(())
        }
        Command::AcceptAlliance { from } => {
            if from == player || !state.players.contains_key(&from) {
                return Err(CommandError::InvalidTarget);
            }
            if !state.alliance_proposals.remove(&(from, player)) {
                return Err(CommandError::NoPendingProposal);
            }
            state.alliance_proposals.remove(&(player, from));
            state
                .alliances
                .insert(GameState::canonical_pair(player, from));
            Ok(())
        }
        Command::BreakAlliance { target } => {
            if target == player || !state.players.contains_key(&target) {
                return Err(CommandError::InvalidTarget);
            }
            let pair = GameState::canonical_pair(player, target);
            let removed_ally = state.alliances.remove(&pair);
            let removed_prop = state.alliance_proposals.remove(&(player, target))
                || state.alliance_proposals.remove(&(target, player));
            if !removed_ally && !removed_prop {
                return Err(CommandError::NotAllied);
            }
            Ok(())
        }
    }
}

/// Ticks necessários para uma unidade atravessar a aresta direta `from -> to`,
/// considerando distância, travessia marítima e terreno do destino (Aviação ignora terreno).
pub fn edge_ticks(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    kind: UnitKind,
    config: &GameConfig,
) -> Option<u32> {
    let p = provinces.get(&from)?;
    let nb = p.neighbor(to)?;
    let dest_terrain = provinces
        .get(&to)
        .map(|dp| dp.terrain)
        .unwrap_or(Terrain::Plains);
    let eff_km = if kind == UnitKind::Aircraft || nb.sea {
        nb.km
    } else {
        let pct = config.terrain(dest_terrain).move_cost_percent.max(50);
        nb.km.saturating_mul(pct).div_ceil(100)
    };
    Some(config.unit(kind).travel_ticks(eff_km, nb.sea))
}

/// Ticks para um exército atravessar `from -> to`: sempre limitado pela unidade mais lenta.
pub fn army_edge_ticks(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    kinds: &[UnitKind],
    config: &GameConfig,
) -> Option<u32> {
    let mut slowest = 0u32;
    for &k in kinds {
        let t = edge_ticks(provinces, from, to, k, config)?;
        if t > slowest {
            slowest = t;
        }
    }
    (slowest > 0).then_some(slowest)
}

/// Caminho mais rápido em ticks (Dijkstra determinístico) para uma unidade.
pub fn find_path(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    kind: UnitKind,
    config: &GameConfig,
) -> Option<VecDeque<ProvinceId>> {
    find_army_path(provinces, from, to, &[kind], config)
}

/// Caminho mais rápido em ticks (Dijkstra determinístico) para um exército.
pub fn find_army_path(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    kinds: &[UnitKind],
    config: &GameConfig,
) -> Option<VecDeque<ProvinceId>> {
    if from == to || kinds.is_empty() {
        return None;
    }
    let mut dist: BTreeMap<ProvinceId, u32> = BTreeMap::new();
    let mut prev: BTreeMap<ProvinceId, ProvinceId> = BTreeMap::new();
    let mut heap: BinaryHeap<Reverse<(u32, ProvinceId)>> = BinaryHeap::new();
    dist.insert(from, 0);
    heap.push(Reverse((0, from)));

    while let Some(Reverse((cost, cur))) = heap.pop() {
        if cur == to {
            let mut path = VecDeque::new();
            let mut c = to;
            while c != from {
                path.push_front(c);
                c = prev[&c];
            }
            return Some(path);
        }
        if cost > dist.get(&cur).copied().unwrap_or(u32::MAX) {
            continue;
        }
        let Some(p) = provinces.get(&cur) else {
            continue;
        };
        for nb in &p.neighbors {
            let Some(step) = army_edge_ticks(provinces, cur, nb.id, kinds, config) else {
                continue;
            };
            let next_cost = cost.saturating_add(step);
            if next_cost < dist.get(&nb.id).copied().unwrap_or(u32::MAX) {
                dist.insert(nb.id, next_cost);
                prev.insert(nb.id, cur);
                heap.push(Reverse((next_cost, nb.id)));
            }
        }
    }
    None
}
