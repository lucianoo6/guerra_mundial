use crate::config::GameConfig;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, VecDeque};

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
    NotYourProvince,
    NotYourUnit,
    NotEnoughResources,
    NoPath,
    NotAdjacent,
    DestinationHostile,
    InvalidTarget,
    AlreadyAllied,
    NoPendingProposal,
    NotAllied,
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
            let ticks_left = edge_ticks(&state.provinces, from, first, kind, &state.config)
                .ok_or(CommandError::NoPath)?;
            if let Some(u) = state.units.get_mut(&unit) {
                u.movement = Some(Movement {
                    path,
                    ticks_left,
                    retreating: false,
                });
            }
            Ok(())
        }
        Command::Retreat { unit, to } => {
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
            // Não permite recuar para uma província ocupada por unidades inimigas.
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
                u.movement = Some(Movement {
                    path,
                    ticks_left: (base_ticks / 2).max(1),
                    retreating: true,
                });
            }
            Ok(())
        }
        Command::ProposeAlliance { target } => {
            if target == player || !state.players.contains_key(&target) {
                return Err(CommandError::InvalidTarget);
            }
            if state.are_allied(player, target) {
                return Err(CommandError::AlreadyAllied);
            }
            // Se já existe proposta inversa, aceita automaticamente.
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

/// Caminho mais rápido em ticks (Dijkstra determinístico). Não inclui a província de origem.
pub fn find_path(
    provinces: &BTreeMap<ProvinceId, Province>,
    from: ProvinceId,
    to: ProvinceId,
    kind: UnitKind,
    config: &GameConfig,
) -> Option<VecDeque<ProvinceId>> {
    if from == to {
        return None;
    }
    let stats = config.unit(kind);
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
            let dest_terrain = provinces
                .get(&nb.id)
                .map(|dp| dp.terrain)
                .unwrap_or(Terrain::Plains);
            let eff_km = if kind == UnitKind::Aircraft || nb.sea {
                nb.km
            } else {
                let pct = config.terrain(dest_terrain).move_cost_percent.max(50);
                nb.km.saturating_mul(pct).div_ceil(100)
            };
            let next_cost = cost.saturating_add(stats.travel_ticks(eff_km, nb.sea));
            if next_cost < dist.get(&nb.id).copied().unwrap_or(u32::MAX) {
                dist.insert(nb.id, next_cost);
                prev.insert(nb.id, cur);
                heap.push(Reverse((next_cost, nb.id)));
            }
        }
    }
    None
}
