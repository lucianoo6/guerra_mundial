//! Determinismo, hash canônico de estado e sistema de replay (A2).
//! Sem dependências externas: usa SHA-256 puro sobre serialização canônica em ordem `BTreeMap`.

use crate::commands::{apply, Command};
use crate::engine::tick;
use crate::model::*;
use serde::{Deserialize, Serialize};

/// Um comando aceito pelo servidor em determinado tick.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordedCommand {
    pub tick: u64,
    pub player: PlayerId,
    pub command: Command,
}

/// Registro completo necessário para reproduzir uma partida determinística.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchReplay {
    pub seed: u64,
    pub final_tick: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_hash: Option<String>,
    pub commands: Vec<RecordedCommand>,
}

#[derive(Debug, Clone)]
pub struct ReplayOutcome {
    pub final_state: GameState,
    pub final_hash: String,
    pub commands_applied: usize,
    pub matches_expected: Option<bool>,
}

/// Reproduz uma partida a partir do estado inicial e do log de comandos gravados.
pub fn replay(initial: &GameState, log: &MatchReplay) -> Result<ReplayOutcome, String> {
    let mut state = initial.clone().with_seed(log.seed);
    let mut cmds = log.commands.clone();
    cmds.sort_by_key(|c| c.tick);

    let mut idx = 0usize;
    while idx < cmds.len() && cmds[idx].tick < state.tick {
        idx += 1;
    }
    let mut applied = 0usize;

    loop {
        while idx < cmds.len() && cmds[idx].tick == state.tick {
            let rec = &cmds[idx];
            apply(&mut state, rec.player, rec.command.clone()).map_err(|e| {
                format!(
                    "falha ao reaplicar comando no tick {} (jogador {}): {e:?}",
                    rec.tick, rec.player
                )
            })?;
            applied += 1;
            idx += 1;
        }
        if state.tick >= log.final_tick {
            break;
        }
        let before = state.tick;
        tick(&mut state);
        if state.tick == before {
            // Partida encerrou por condição de vitória antes de final_tick.
            break;
        }
    }

    let final_hash = state_hash(&state);
    let matches_expected = log.expected_hash.as_ref().map(|exp| exp == &final_hash);

    Ok(ReplayOutcome {
        final_state: state,
        final_hash,
        commands_applied: applied,
        matches_expected,
    })
}

/// Calcula o hash SHA-256 canônico do `GameState` (independente de plataforma e ordem de inserção).
pub fn state_hash(state: &GameState) -> String {
    let mut buf = Vec::with_capacity(4096);
    push_u64(&mut buf, state.tick);
    push_u64(&mut buf, state.rng_seed);
    push_u64(&mut buf, state.rng_state);
    push_u64(&mut buf, state.next_unit_id);
    push_u64(&mut buf, state.next_army_id);
    push_u64(&mut buf, state.next_missile_id);
    buf.push(u8::from(state.finished));
    push_opt_u32(&mut buf, state.winner);
    push_opt_u32(&mut buf, state.victory_points_target);

    push_u64(&mut buf, state.provinces.len() as u64);
    for p in state.provinces.values() {
        push_u32(&mut buf, p.id);
        push_opt_u32(&mut buf, p.owner);
        buf.push(p.terrain as u8);
        buf.push(u8::from(p.is_sea));
        buf.push(p.morale);
        push_u32(&mut buf, p.occupation_ticks);
        push_u32(&mut buf, p.victory_points);
        buf.push(u8::from(p.is_key_province));
        push_res(&mut buf, p.income);
        push_u64(&mut buf, p.buildings.len() as u64);
        for b in p.buildings.values() {
            buf.push(b.kind as u8);
            push_i32(&mut buf, b.hp);
            push_i32(&mut buf, b.max_hp);
        }
    }

    push_u64(&mut buf, state.players.len() as u64);
    for pl in state.players.values() {
        push_u32(&mut buf, pl.id);
        push_res(&mut buf, pl.resources);
        push_u64(&mut buf, pl.core_provinces.len() as u64);
        for &cid in &pl.core_provinces {
            push_u32(&mut buf, cid);
        }
        push_u64(&mut buf, pl.researched_techs.len() as u64);
        for tid in &pl.researched_techs {
            push_u64(&mut buf, tid.len() as u64);
            buf.extend_from_slice(tid.as_bytes());
        }
        match &pl.active_research {
            None => buf.push(0),
            Some(r) => {
                buf.push(1);
                push_u64(&mut buf, r.tech_id.len() as u64);
                buf.extend_from_slice(r.tech_id.as_bytes());
                push_u32(&mut buf, r.ticks_left);
                push_u32(&mut buf, r.ticks_total);
            }
        }
        push_u64(&mut buf, pl.recon_reveals.len() as u64);
        for (&rpid, &until) in &pl.recon_reveals {
            push_u32(&mut buf, rpid);
            push_u64(&mut buf, until);
        }
        push_u64(&mut buf, pl.intel_reports.len() as u64);
        for rep in &pl.intel_reports {
            push_u64(&mut buf, rep.tick);
            push_u32(&mut buf, rep.province);
            buf.push(u8::from(rep.success));
            push_u64(&mut buf, rep.category.len() as u64);
            buf.extend_from_slice(rep.category.as_bytes());
            push_u64(&mut buf, rep.detail.len() as u64);
            buf.extend_from_slice(rep.detail.as_bytes());
        }
    }

    push_u64(&mut buf, state.units.len() as u64);
    for u in state.units.values() {
        push_u64(&mut buf, u.id);
        push_u32(&mut buf, u.owner);
        buf.push(u.kind as u8);
        push_i32(&mut buf, u.hp);
        push_u32(&mut buf, u.location);
        buf.push(u8::from(u.supplied));
        match state.unit_definition_id(u.id) {
            Some(id) => {
                buf.push(1);
                push_string(&mut buf, id);
            }
            None => buf.push(0),
        }
        match &u.movement {
            None => buf.push(0),
            Some(mv) => {
                buf.push(1);
                push_u32(&mut buf, mv.ticks_left);
                push_u32(&mut buf, mv.ticks_total);
                buf.push(u8::from(mv.retreating));
                push_u64(&mut buf, mv.path.len() as u64);
                for &hop in &mv.path {
                    push_u32(&mut buf, hop);
                }
            }
        }
    }

    push_u64(&mut buf, state.armies.len() as u64);
    for a in state.armies.values() {
        push_u64(&mut buf, a.id);
        push_u32(&mut buf, a.owner);
        push_u32(&mut buf, a.location);
        push_opt_u32(&mut buf, a.previous_location);
        buf.push(u8::from(a.supplied));
        buf.push(a.stance as u8);
        buf.push(u8::from(a.paused));
        push_opt_u32(&mut buf, a.attack_target);
        push_opt_u32(&mut buf, a.home_base);
        push_opt_u32(&mut buf, a.bombard_target);
        push_u32(&mut buf, a.refuel_ticks_left);
        push_u32(&mut buf, a.aa_cooldown);
        push_u32(&mut buf, a.ranged_cooldown_ticks);
        buf.push(u8::from(a.embark_canceling));
        match &a.amphibious {
            AmphibiousState::OnLand => buf.push(0),
            AmphibiousState::Embarking {
                progress_ticks,
                total_ticks,
            } => {
                buf.push(1);
                push_u32(&mut buf, *progress_ticks);
                push_u32(&mut buf, *total_ticks);
            }
            AmphibiousState::TransportShip => buf.push(2),
            AmphibiousState::Disembarking {
                progress_ticks,
                total_ticks,
            } => {
                buf.push(3);
                push_u32(&mut buf, *progress_ticks);
                push_u32(&mut buf, *total_ticks);
            }
        }
        match &a.air_mission {
            None => buf.push(0),
            Some(am) => {
                buf.push(1);
                buf.push(am.kind as u8);
                push_u32(&mut buf, am.home_base);
                push_u32(&mut buf, am.target);
                buf.push(u8::from(am.returning));
                push_u32(&mut buf, am.patrol_fuel_ticks);
            }
        }
        push_u64(&mut buf, a.units.len() as u64);
        for &uid in &a.units {
            push_u64(&mut buf, uid);
        }
        match &a.movement {
            None => buf.push(0),
            Some(mv) => {
                buf.push(1);
                push_u32(&mut buf, mv.ticks_left);
                push_u32(&mut buf, mv.ticks_total);
                buf.push(u8::from(mv.retreating));
                push_u64(&mut buf, mv.path.len() as u64);
                for &hop in &mv.path {
                    push_u32(&mut buf, hop);
                }
            }
        }
    }

    push_u64(&mut buf, state.ranged_impacts.len() as u64);
    push_u64(&mut buf, state.recovery_blocked_until.len() as u64);
    for (&unit, &until) in &state.recovery_blocked_until {
        push_u64(&mut buf, unit);
        push_u64(&mut buf, until);
    }
    for impact in &state.ranged_impacts {
        push_u64(&mut buf, impact.impact_tick);
        push_u32(&mut buf, impact.attacker);
        push_u32(&mut buf, impact.target_province);
        push_u64(&mut buf, impact.damage.len() as u64);
        for &(unit, damage) in &impact.damage {
            push_u64(&mut buf, unit);
            push_i32(&mut buf, damage);
        }
    }

    push_u64(&mut buf, state.production.len() as u64);
    for o in &state.production {
        push_u32(&mut buf, o.owner);
        push_u32(&mut buf, o.province);
        buf.push(o.kind as u8);
        match &o.definition_id {
            Some(id) => {
                buf.push(1);
                push_string(&mut buf, id);
            }
            None => buf.push(0),
        }
        push_u32(&mut buf, o.ticks_left);
    }

    push_u64(&mut buf, state.constructions.len() as u64);
    for c in &state.constructions {
        push_u32(&mut buf, c.owner);
        push_u32(&mut buf, c.province);
        buf.push(c.kind as u8);
        push_u32(&mut buf, c.ticks_left);
    }

    push_u64(&mut buf, state.missiles.len() as u64);
    for m in &state.missiles {
        push_u64(&mut buf, m.id);
        push_u32(&mut buf, m.owner);
        push_u32(&mut buf, m.from);
        push_u32(&mut buf, m.target);
        push_u32(&mut buf, m.ticks_left);
        push_u32(&mut buf, m.ticks_total);
        push_i32(&mut buf, m.hp);
    }

    push_u64(&mut buf, state.alliances.len() as u64);
    for &(a, b) in &state.alliances {
        push_u32(&mut buf, a);
        push_u32(&mut buf, b);
    }

    push_u64(&mut buf, state.alliance_proposals.len() as u64);
    for &(a, b) in &state.alliance_proposals {
        push_u32(&mut buf, a);
        push_u32(&mut buf, b);
    }

    hex_encode(&sha256(&buf))
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u64(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_string(buf: &mut Vec<u8>, value: &str) {
    push_u64(buf, value.len() as u64);
    buf.extend_from_slice(value.as_bytes());
}

fn push_opt_u32(buf: &mut Vec<u8>, v: Option<u32>) {
    match v {
        None => buf.push(0),
        Some(x) => {
            buf.push(1);
            push_u32(buf, x);
        }
    }
}

fn push_res(buf: &mut Vec<u8>, r: Resources) {
    buf.extend_from_slice(&r.money.to_le_bytes());
    buf.extend_from_slice(&r.metal.to_le_bytes());
    buf.extend_from_slice(&r.oil.to_le_bytes());
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simulate_long_match(seed: u64, ticks: u64) -> (GameState, MatchReplay) {
        let mut initial = GameState::demo().with_seed(seed);
        // Desativa vitória por % e amplia renda/recursos para sustentar 2.500 ticks ativos.
        initial.config.victory_control_percent = 100;
        for pl in initial.players.values_mut() {
            pl.resources = Resources {
                money: 50_000,
                metal: 10_000,
                oil: 10_000,
            };
        }
        let mut state = initial.clone();
        let mut rng = seed ^ 0xdead_beef_cafe_babe;
        let mut next = || -> u64 {
            rng ^= rng >> 12;
            rng ^= rng << 25;
            rng ^= rng >> 27;
            rng.wrapping_mul(0x2545_f491_4f6c_dd1d)
        };

        let kinds = [
            UnitKind::Infantry,
            UnitKind::Tank,
            UnitKind::Artillery,
            UnitKind::Aircraft,
            UnitKind::Navy,
        ];
        let mut recorded = Vec::new();

        for _ in 0..ticks {
            if state.finished {
                break;
            }
            if next() % 3 == 0 {
                let player = if next() % 2 == 0 { 1 } else { 2 };
                let owned: Vec<ProvinceId> = state
                    .provinces
                    .values()
                    .filter(|p| p.owner == Some(player))
                    .map(|p| p.id)
                    .collect();
                let uids: Vec<UnitId> = state
                    .units
                    .values()
                    .filter(|u| u.owner == player)
                    .map(|u| u.id)
                    .collect();
                let other = if player == 1 { 2 } else { 1 };

                let cmd = match next() % 5 {
                    0 if !owned.is_empty() => Command::Produce {
                        province: owned[(next() as usize) % owned.len()],
                        kind: kinds[(next() as usize) % kinds.len()],
                    },
                    1 if !uids.is_empty() => Command::Move {
                        unit: uids[(next() as usize) % uids.len()],
                        to: (next() % 4 + 1) as ProvinceId,
                    },
                    2 if !uids.is_empty() => Command::Retreat {
                        unit: uids[(next() as usize) % uids.len()],
                        to: (next() % 4 + 1) as ProvinceId,
                    },
                    3 => Command::ProposeAlliance { target: other },
                    _ => Command::BreakAlliance { target: other },
                };
                if apply(&mut state, player, cmd.clone()).is_ok() {
                    recorded.push(RecordedCommand {
                        tick: state.tick,
                        player,
                        command: cmd,
                    });
                }
            }
            tick(&mut state);
        }

        let hash = state_hash(&state);
        let log = MatchReplay {
            seed,
            final_tick: state.tick,
            expected_hash: Some(hash),
            commands: recorded,
        };
        (initial, log)
    }

    #[test]
    fn determinismo_milhares_de_ticks_e_replay_identicos() {
        let (init1, log1) = simulate_long_match(42_007, 2_500);
        let (_init2, log2) = simulate_long_match(42_007, 2_500);

        assert!(
            log1.commands.len() > 20,
            "esperava dezenas de comandos aceitos"
        );
        assert_eq!(log1.expected_hash, log2.expected_hash);
        assert_eq!(log1.final_tick, log2.final_tick);

        // Reproduz do zero a partir do registro gravado e confere o hash final.
        let outcome = replay(&init1, &log1).unwrap();
        assert_eq!(outcome.matches_expected, Some(true));
        assert_eq!(Some(outcome.final_hash.clone()), log1.expected_hash);
        assert_eq!(outcome.commands_applied, log1.commands.len());

        // Alterar 1 unidade de recurso deve alterar o hash.
        let mut diverged = outcome.final_state.clone();
        diverged.players.get_mut(&1).unwrap().resources.money += 1;
        assert_ne!(state_hash(&diverged), outcome.final_hash);
    }
}
