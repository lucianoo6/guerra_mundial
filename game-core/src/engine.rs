use crate::commands::edge_ticks;
use crate::model::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Intervalo padrão de renda (também configurável via `GameConfig::income_interval`).
pub const INCOME_INTERVAL: u64 = 10;

/// Avança o mundo em 1 tick.
/// Ordem: economia/suprimento, produção, movimento, combate, conquista, condição de vitória.
pub fn tick(state: &mut GameState) {
    if state.finished {
        return;
    }
    state.tick += 1;
    economy_and_supply(state);
    production(state);
    movement(state);
    combat(state);
    capture(state);
    check_victory(state);
}

fn has_hostiles(state: &GameState, owners: &BTreeSet<PlayerId>) -> bool {
    for &a in owners {
        for &b in owners {
            if !state.are_allied(a, b) {
                return true;
            }
        }
    }
    false
}

fn contested_provinces(state: &GameState) -> BTreeSet<ProvinceId> {
    let mut owners_by_prov: BTreeMap<ProvinceId, BTreeSet<PlayerId>> = BTreeMap::new();
    for u in state.units.values() {
        owners_by_prov
            .entry(u.location)
            .or_default()
            .insert(u.owner);
    }
    owners_by_prov
        .into_iter()
        .filter(|(_, owners)| has_hostiles(state, owners))
        .map(|(pid, _)| pid)
        .collect()
}

/// Conjunto de províncias com linha de suprimento ativa para o jogador.
fn supplied_provinces(
    state: &GameState,
    player: PlayerId,
    contested: &BTreeSet<ProvinceId>,
) -> BTreeSet<ProvinceId> {
    let mut seeds: Vec<ProvinceId> = state
        .players
        .get(&player)
        .map(|pl| {
            pl.core_provinces
                .iter()
                .copied()
                .filter(|pid| {
                    !contested.contains(pid)
                        && state
                            .provinces
                            .get(pid)
                            .is_some_and(|p| p.owner == Some(player))
                })
                .collect()
        })
        .unwrap_or_default();

    // Fallback caso o jogador tenha perdido todas as províncias iniciais.
    if seeds.is_empty() {
        seeds = state
            .provinces
            .values()
            .filter(|p| p.owner == Some(player) && !contested.contains(&p.id))
            .map(|p| p.id)
            .collect();
    }

    let mut reached = BTreeSet::new();
    let mut queue = VecDeque::new();
    for s in seeds {
        if reached.insert(s) {
            queue.push_back(s);
        }
    }
    while let Some(cur) = queue.pop_front() {
        let Some(p) = state.provinces.get(&cur) else {
            continue;
        };
        for nb in &p.neighbors {
            if reached.contains(&nb.id) || contested.contains(&nb.id) {
                continue;
            }
            if state
                .provinces
                .get(&nb.id)
                .and_then(|np| np.owner)
                .is_some_and(|o| state.are_allied(player, o))
            {
                reached.insert(nb.id);
                queue.push_back(nb.id);
            }
        }
    }
    reached
}

fn economy_and_supply(state: &mut GameState) {
    let interval = state.config.income_interval.max(1);
    if !state.tick.is_multiple_of(interval) {
        return;
    }

    let mut gains: BTreeMap<PlayerId, Resources> = BTreeMap::new();
    for p in state.provinces.values() {
        if let Some(owner) = p.owner {
            gains.entry(owner).or_default().add(p.income);
        }
    }

    let mut upkeeps: BTreeMap<PlayerId, Resources> = BTreeMap::new();
    for u in state.units.values() {
        let up = state.config.unit(u.kind).upkeep;
        upkeeps.entry(u.owner).or_default().add(up);
    }

    let mut bankrupt: BTreeSet<PlayerId> = BTreeSet::new();
    for (&pid, pl) in state.players.iter_mut() {
        if let Some(g) = gains.get(&pid) {
            pl.resources.add(*g);
        }
        if let Some(up) = upkeeps.get(&pid) {
            if !pl.resources.sub_upkeep(up) {
                bankrupt.insert(pid);
            }
        }
    }

    // Atualiza linha de suprimento e aplica atrito às unidades sem suprimento.
    let contested = contested_provinces(state);
    let mut supply_nets: BTreeMap<PlayerId, BTreeSet<ProvinceId>> = BTreeMap::new();
    for &pid in state.players.keys() {
        supply_nets.insert(pid, supplied_provinces(state, pid, &contested));
    }

    let attrition = state.config.unsupplied_attrition;
    let provinces = &state.provinces;
    for u in state.units.values_mut() {
        if bankrupt.contains(&u.owner) {
            u.supplied = false;
        } else if let Some(net) = supply_nets.get(&u.owner) {
            let in_net = net.contains(&u.location);
            let adj_to_net = provinces
                .get(&u.location)
                .is_some_and(|p| p.neighbors.iter().any(|nb| net.contains(&nb.id)));
            u.supplied = in_net || adj_to_net;
        } else {
            u.supplied = false;
        }
        if !u.supplied && attrition > 0 {
            u.hp -= attrition;
        }
    }
    state.units.retain(|_, u| u.hp > 0);
}

fn production(state: &mut GameState) {
    for o in state.production.iter_mut() {
        o.ticks_left = o.ticks_left.saturating_sub(1);
    }
    let orders = std::mem::take(&mut state.production);
    let (ready, pending): (Vec<_>, Vec<_>) = orders.into_iter().partition(|o| o.ticks_left == 0);
    state.production = pending;
    for o in ready {
        let id = state.next_unit_id;
        state.next_unit_id += 1;
        let max_hp = state.config.unit(o.kind).max_hp;
        state.units.insert(
            id,
            Unit {
                id,
                owner: o.owner,
                kind: o.kind,
                hp: max_hp,
                location: o.province,
                movement: None,
                supplied: true,
            },
        );
    }
}

fn movement(state: &mut GameState) {
    let contested = contested_provinces(state);
    let provinces = &state.provinces;
    let config = &state.config;
    for unit in state.units.values_mut() {
        let Some(mv) = unit.movement.as_mut() else {
            continue;
        };
        // Unidade engajada em combate não marcha normalmente; precisa de ordem de Retirada.
        if contested.contains(&unit.location) && !mv.retreating {
            continue;
        }
        mv.ticks_left = mv.ticks_left.saturating_sub(1);
        if mv.ticks_left > 0 {
            continue;
        }
        match mv.path.pop_front() {
            Some(next) => {
                unit.location = next;
                mv.retreating = false;
                match mv.path.front().copied() {
                    None => unit.movement = None,
                    Some(after) => match edge_ticks(provinces, next, after, unit.kind, config) {
                        Some(t) => mv.ticks_left = t,
                        None => unit.movement = None,
                    },
                }
            }
            None => unit.movement = None,
        }
    }
}

fn combat(state: &mut GameState) {
    let mut by_province: BTreeMap<ProvinceId, Vec<UnitId>> = BTreeMap::new();
    for u in state.units.values() {
        by_province.entry(u.location).or_default().push(u.id);
    }

    let mut damage: Vec<(UnitId, i32)> = Vec::new();
    for (&pid, ids) in &by_province {
        let owners: BTreeSet<PlayerId> = ids.iter().map(|id| state.units[id].owner).collect();
        if !has_hostiles(state, &owners) {
            continue; // só aliados (ou um dono) na província: sem combate
        }
        let terrain_def = state
            .provinces
            .get(&pid)
            .map(|p| state.config.terrain(p.terrain).defense_bonus)
            .unwrap_or(0);

        for &target_id in ids {
            let target = &state.units[&target_id];
            let mut incoming: i32 = 0;
            let mut attacked = false;

            for &att_id in ids {
                let att = &state.units[&att_id];
                if state.are_allied(att.owner, target.owner) {
                    continue;
                }
                attacked = true;
                let enemy_targets = ids
                    .iter()
                    .filter(|id| !state.are_allied(state.units[id].owner, att.owner))
                    .count() as i32;
                let att_stats = state.config.unit(att.kind);
                let bonus = att_stats.bonus_against(target.kind) as i32;
                let supply_pct = if att.supplied {
                    100
                } else {
                    state.config.unsupplied_attack_percent as i32
                };
                let eff_attack = (att_stats.attack * bonus * supply_pct) / 10_000;
                incoming += eff_attack / enemy_targets.max(1);
            }

            if attacked {
                let def = state.config.unit(target.kind).defense + terrain_def;
                damage.push((target_id, (incoming - def).max(1)));
            }
        }
    }

    for (id, d) in damage {
        if let Some(u) = state.units.get_mut(&id) {
            u.hp -= d;
        }
    }
    state.units.retain(|_, u| u.hp > 0);
}

fn capture(state: &mut GameState) {
    let mut owners: BTreeMap<ProvinceId, BTreeSet<PlayerId>> = BTreeMap::new();
    for u in state.units.values() {
        owners.entry(u.location).or_default().insert(u.owner);
    }
    for (pid, set) in owners {
        if has_hostiles(state, &set) {
            continue;
        }
        let Some(&captor) = set.iter().next() else {
            continue;
        };
        let already_ally = state
            .provinces
            .get(&pid)
            .and_then(|p| p.owner)
            .is_some_and(|cur| set.iter().any(|&u_owner| state.are_allied(cur, u_owner)));
        if !already_ally {
            if let Some(p) = state.provinces.get_mut(&pid) {
                p.owner = Some(captor);
            }
        }
    }
}

fn check_victory(state: &mut GameState) {
    let total_provinces = state.provinces.len() as u64;
    if total_provinces == 0 || state.players.is_empty() {
        return;
    }

    let mut owned_counts: BTreeMap<PlayerId, u64> = BTreeMap::new();
    for p in state.provinces.values() {
        if let Some(owner) = p.owner {
            *owned_counts.entry(owner).or_default() += 1;
        }
    }

    // Condição 1: controle territorial >= victory_control_percent%.
    let threshold = state.config.victory_control_percent as u64;
    for (&pid, &count) in &owned_counts {
        if count * 100 >= total_provinces * threshold {
            state.finished = true;
            state.winner = Some(pid);
            return;
        }
    }

    // Condição 2: eliminação de todos os adversários (em partidas com 2+ jogadores).
    if state.players.len() >= 2 {
        let mut active: Vec<PlayerId> = Vec::new();
        for &pid in state.players.keys() {
            let has_prov = owned_counts.get(&pid).copied().unwrap_or(0) > 0;
            let has_unit = state.units.values().any(|u| u.owner == pid);
            if has_prov || has_unit {
                active.push(pid);
            }
        }
        if active.len() == 1 {
            state.finished = true;
            state.winner = Some(active[0]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{apply, Command, CommandError};

    fn run(s: &mut GameState, n: u32) {
        for _ in 0..n {
            tick(s);
        }
    }

    #[test]
    fn renda_e_paga_a_cada_intervalo() {
        let mut s = GameState::demo();
        run(&mut s, INCOME_INTERVAL as u32);
        assert_eq!(s.players[&1].resources.money, 1050);
    }

    #[test]
    fn producao_cria_unidade_e_cobra_custo() {
        let mut s = GameState::demo();
        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        )
        .unwrap();
        assert_eq!(s.players[&1].resources.money, 900);
        let build = s.config.unit(UnitKind::Infantry).build_ticks;
        run(&mut s, build);
        assert_eq!(s.units.len(), 1);
    }

    #[test]
    fn nao_produz_em_provincia_alheia() {
        let mut s = GameState::demo();
        let r = apply(
            &mut s,
            1,
            Command::Produce {
                province: 4,
                kind: UnitKind::Infantry,
            },
        );
        assert_eq!(r, Err(CommandError::NotYourProvince));
    }

    #[test]
    fn unidade_anda_e_conquista() {
        let mut s = GameState::demo();
        apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        )
        .unwrap();
        let build = s.config.unit(UnitKind::Infantry).build_ticks;
        run(&mut s, build);
        apply(&mut s, 1, Command::Move { unit: 1, to: 3 }).unwrap();
        let leg = s.config.unit(UnitKind::Infantry).travel_ticks(400, false);
        run(&mut s, leg * 2);
        assert_eq!(s.units[&1].location, 3);
        assert_eq!(s.provinces[&2].owner, Some(1));
        assert_eq!(s.provinces[&3].owner, Some(1));
    }

    #[test]
    fn unidade_lenta_leva_mais_ticks_que_rapida_na_mesma_rota() {
        let mut s = GameState::demo();
        s.config.victory_control_percent = 100;
        s.units.insert(
            1,
            Unit {
                id: 1,
                owner: 1,
                kind: UnitKind::Infantry,
                hp: s.config.unit(UnitKind::Infantry).max_hp,
                location: 1,
                movement: None,
                supplied: true,
            },
        );
        s.units.insert(
            2,
            Unit {
                id: 2,
                owner: 1,
                kind: UnitKind::Tank,
                hp: s.config.unit(UnitKind::Tank).max_hp,
                location: 1,
                movement: None,
                supplied: true,
            },
        );
        apply(&mut s, 1, Command::Move { unit: 1, to: 3 }).unwrap();
        apply(&mut s, 1, Command::Move { unit: 2, to: 3 }).unwrap();

        // 2 arestas de 400 km: Tanque leva 4 ticks (2+2), Infantaria leva 8 ticks (4+4).
        run(&mut s, 4);
        assert_eq!(s.units[&2].location, 3);
        assert_eq!(s.units[&1].location, 2);

        run(&mut s, 4);
        assert_eq!(s.units[&1].location, 3);
    }

    #[test]
    fn dijkstra_minimiza_tempo_e_nao_numero_de_saltos() {
        let income = Resources::default();
        let nb = |id, km| Neighbor { id, km, sea: false };
        let mut s = GameState::default();
        for (id, neighbors) in [
            (1, vec![nb(3, 1000), nb(2, 150)]),
            (2, vec![nb(1, 150), nb(3, 150)]),
            (3, vec![nb(1, 1000), nb(2, 150)]),
        ] {
            s.provinces.insert(
                id,
                Province {
                    id,
                    name: format!("P{id}"),
                    owner: Some(1),
                    terrain: Terrain::Plains,
                    neighbors,
                    income,
                },
            );
        }
        let path =
            crate::commands::find_path(&s.provinces, 1, 3, UnitKind::Infantry, &s.config).unwrap();
        assert_eq!(path.into_iter().collect::<Vec<_>>(), vec![2, 3]);
    }

    #[test]
    fn combate_causa_dano_aos_dois_lados() {
        let mut s = GameState::demo();
        for (id, owner) in [(1u64, 1u32), (2, 2)] {
            s.units.insert(
                id,
                Unit {
                    id,
                    owner,
                    kind: UnitKind::Infantry,
                    hp: 100,
                    location: 2,
                    movement: None,
                    supplied: true,
                },
            );
        }
        tick(&mut s);
        assert!(s.units[&1].hp < 100);
        assert!(s.units[&2].hp < 100);
    }

    #[test]
    fn contra_ataque_artilharia_causa_mais_dano_em_tanque_que_infantaria() {
        let mut s1 = GameState::demo();
        s1.units.insert(
            1,
            Unit {
                id: 1,
                owner: 1,
                kind: UnitKind::Artillery,
                hp: 90,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
        s1.units.insert(
            2,
            Unit {
                id: 2,
                owner: 2,
                kind: UnitKind::Tank,
                hp: 200,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
        tick(&mut s1);
        let dmg_by_artillery = 200 - s1.units[&2].hp;

        let mut s2 = GameState::demo();
        s2.units.insert(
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
        s2.units.insert(
            2,
            Unit {
                id: 2,
                owner: 2,
                kind: UnitKind::Tank,
                hp: 200,
                location: 2,
                movement: None,
                supplied: true,
            },
        );
        tick(&mut s2);
        let dmg_by_infantry = 200 - s2.units[&2].hp;

        assert!(dmg_by_artillery > dmg_by_infantry * 5);
    }

    #[test]
    fn retirada_desengaja_unidade_em_combate() {
        let mut s = GameState::demo();
        s.units.insert(
            1,
            Unit {
                id: 1,
                owner: 1,
                kind: UnitKind::Tank,
                hp: 200,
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

        // Movimento normal fica bloqueado enquanto há inimigo na província.
        apply(&mut s, 1, Command::Move { unit: 1, to: 1 }).unwrap();
        run(&mut s, 3);
        assert_eq!(s.units[&1].location, 2);

        // Retirada tática para província adjacente segura (1) funciona.
        apply(&mut s, 1, Command::Retreat { unit: 1, to: 1 }).unwrap();
        run(&mut s, 2);
        assert_eq!(s.units[&1].location, 1);
    }

    #[test]
    fn unidade_cercada_perde_suprimento_e_sofre_atrito() {
        let mut s = GameState::demo();
        // Jogador 1 está apenas na província 1; colocamos unidade dele isolada na província 3
        // (sem adjacência a províncias supridas de J1).
        s.units.insert(
            1,
            Unit {
                id: 1,
                owner: 1,
                kind: UnitKind::Infantry,
                hp: 100,
                location: 3,
                movement: None,
                supplied: true,
            },
        );
        // Bloqueia província 2 com inimigo para garantir isolamento.
        s.provinces.get_mut(&2).unwrap().owner = Some(2);
        run(&mut s, INCOME_INTERVAL as u32);
        assert!(!s.units[&1].supplied);
        assert!(s.units[&1].hp < 100);
    }

    #[test]
    fn condicao_de_vitoria_encerra_partida_e_bloqueia_comandos() {
        let mut s = GameState::demo();
        // Jogador 1 controla 3 de 4 províncias (75% >= 60%).
        s.provinces.get_mut(&2).unwrap().owner = Some(1);
        s.provinces.get_mut(&3).unwrap().owner = Some(1);
        tick(&mut s);
        assert!(s.finished);
        assert_eq!(s.winner, Some(1));
        let t = s.tick;
        tick(&mut s);
        assert_eq!(s.tick, t); // tick não avança após fim de partida

        let err = apply(
            &mut s,
            1,
            Command::Produce {
                province: 1,
                kind: UnitKind::Infantry,
            },
        );
        assert_eq!(err, Err(CommandError::GameFinished));
    }

    #[test]
    fn terreno_montanha_reduz_velocidade_terrestre_e_da_bonus_de_defesa() {
        let mut s_plains = GameState::demo();
        let mut s_mtn = GameState::demo();
        s_mtn.provinces.get_mut(&2).unwrap().terrain = Terrain::Mountain;

        // Velocidade terrestre: Infantaria leva mais ticks para entrar em Montanha do que em Planície.
        let t_plains = edge_ticks(
            &s_plains.provinces,
            1,
            2,
            UnitKind::Infantry,
            &s_plains.config,
        )
        .unwrap();
        let t_mtn = edge_ticks(&s_mtn.provinces, 1, 2, UnitKind::Infantry, &s_mtn.config).unwrap();
        assert!(t_mtn > t_plains);

        // Aviação ignora penalidade de terreno terrestre.
        let air_plains = edge_ticks(
            &s_plains.provinces,
            1,
            2,
            UnitKind::Aircraft,
            &s_plains.config,
        )
        .unwrap();
        let air_mtn =
            edge_ticks(&s_mtn.provinces, 1, 2, UnitKind::Aircraft, &s_mtn.config).unwrap();
        assert_eq!(air_plains, air_mtn);

        // Combate: bônus de defesa da Montanha reduz o dano sofrido.
        for state in [&mut s_plains, &mut s_mtn] {
            for (id, owner) in [(1u64, 1u32), (2, 2)] {
                state.units.insert(
                    id,
                    Unit {
                        id,
                        owner,
                        kind: UnitKind::Tank,
                        hp: 200,
                        location: 2,
                        movement: None,
                        supplied: true,
                    },
                );
            }
            tick(state);
        }
        assert!(s_mtn.units[&1].hp > s_plains.units[&1].hp);
    }
}
