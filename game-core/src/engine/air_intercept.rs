//! Interceptação aérea: caças em patrulha engajam aeronaves hostis em voo.
//!
//! Uma patrulha (`AirMissionKind::Patrol`) parada sobre o alvo procura a
//! aeronave hostil em missão mais próxima dentro de
//! `config.air_intercept_radius_km`. Os dois lados trocam fogo uma vez; a
//! patrulha só volta a interceptar após `config.air_intercept_cooldown_ticks`.
//! Aeronaves furtivas não são detectadas pela patrulha.

use super::{army_distance_km, prune_dead_units_and_empty_armies, provinces_in_army_range};
use crate::model::*;

/// Fração (%) do poder aéreo com que o alvo interceptado revida.
const RETURN_FIRE_PERCENT: i64 = 50;

struct Engagement {
    patrol: ArmyId,
    patrol_owner: PlayerId,
    target_owner: PlayerId,
    province: ProvinceId,
    damage: Vec<(UnitId, i32)>,
}

/// Reduz o tempo de recarga de interceptação de todas as missões aéreas.
pub(super) fn tick_intercept_cooldowns(state: &mut GameState) {
    for army in state.armies.values_mut() {
        if let Some(mission) = army.air_mission.as_mut() {
            mission.intercept_cooldown_ticks = mission.intercept_cooldown_ticks.saturating_sub(1);
        }
    }
}

pub(super) fn air_patrol_interception(state: &mut GameState) {
    let radius_km = state.config.air_intercept_radius_km;
    if radius_km == 0 {
        return;
    }
    let ready_patrols: Vec<ArmyId> = state
        .armies
        .values()
        .filter(|army| army.movement.is_none())
        .filter(|army| {
            army.air_mission.as_ref().is_some_and(|mission| {
                mission.kind == AirMissionKind::Patrol
                    && !mission.returning
                    && mission.intercept_cooldown_ticks == 0
            })
        })
        .map(|army| army.id)
        .collect();

    let engagements: Vec<Engagement> = ready_patrols
        .into_iter()
        .filter_map(|patrol| plan_engagement(state, patrol, radius_km))
        .collect();
    if engagements.is_empty() {
        return;
    }

    let cooldown = state.config.air_intercept_cooldown_ticks.max(1);
    for engagement in &engagements {
        if let Some(mission) = state
            .armies
            .get_mut(&engagement.patrol)
            .and_then(|army| army.air_mission.as_mut())
        {
            mission.intercept_cooldown_ticks = cooldown;
        }
        for &(unit_id, damage) in &engagement.damage {
            if let Some(unit) = state.units.get_mut(&unit_id) {
                unit.hp -= damage;
            }
        }
    }
    for engagement in engagements {
        report(state, &engagement);
    }
    prune_dead_units_and_empty_armies(state);
}

/// Escolhe o alvo mais próximo da patrulha e calcula a troca de fogo.
fn plan_engagement(state: &GameState, patrol_id: ArmyId, radius_km: u32) -> Option<Engagement> {
    let patrol = state.armies.get(&patrol_id)?;
    let reachable = provinces_in_army_range(state, patrol, radius_km);
    let (_, target) = state
        .armies
        .values()
        .filter(|hostile| hostile.air_mission.is_some())
        .filter(|hostile| !state.are_allied(hostile.owner, patrol.owner))
        .filter(|hostile| !state.army_is_stealth(hostile))
        .filter(|hostile| {
            reachable.contains(&hostile.location)
                || hostile
                    .movement
                    .as_ref()
                    .and_then(|movement| movement.path.front())
                    .is_some_and(|next| reachable.contains(next))
        })
        .filter_map(|hostile| {
            let distance = army_distance_km(state, patrol, hostile)?;
            (distance <= radius_km).then_some((distance, hostile))
        })
        .min_by_key(|(distance, hostile)| (*distance, hostile.id))?;

    let mut damage = split_damage(state, air_power(state, patrol, 100), target);
    damage.extend(split_damage(
        state,
        air_power(state, target, RETURN_FIRE_PERCENT),
        patrol,
    ));
    Some(Engagement {
        patrol: patrol.id,
        patrol_owner: patrol.owner,
        target_owner: target.owner,
        province: target.location,
        damage,
    })
}

/// Poder ar-ar da força, já com bônus de tecnologia, escalado por `percent`.
fn air_power(state: &GameState, army: &Army, percent: i64) -> i64 {
    let tech_pct = 100 + i64::from(state.tech_attack_bonus_percent(army.owner, UnitKind::Aircraft));
    let raw: i64 = army
        .units
        .iter()
        .filter_map(|uid| state.units.get(uid))
        .filter(|unit| unit.hp > 0)
        .map(|unit| {
            let stats = state.stats_for_unit(unit);
            let bonus = i64::from(stats.bonus_against_armor(unit.kind, ArmorClass::Air));
            i64::from(stats.attack) * bonus / 100
        })
        .sum();
    raw * tech_pct * percent / 10_000
}

/// Divide o poder entre as unidades vivas do alvo, descontando a defesa de cada uma.
fn split_damage(state: &GameState, power: i64, target: &Army) -> Vec<(UnitId, i32)> {
    let alive: Vec<&Unit> = target
        .units
        .iter()
        .filter_map(|uid| state.units.get(uid))
        .filter(|unit| unit.hp > 0)
        .collect();
    if alive.is_empty() || power <= 0 {
        return Vec::new();
    }
    let share = power / alive.len() as i64;
    alive
        .into_iter()
        .map(|unit| {
            let defense = i64::from(state.stats_for_unit(unit).defense);
            (unit.id, (share - defense).max(1) as i32)
        })
        .collect()
}

fn report(state: &mut GameState, engagement: &Engagement) {
    let place = state
        .provinces
        .get(&engagement.province)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| format!("#{}", engagement.province));
    state.push_intel_report(
        engagement.patrol_owner,
        engagement.province,
        "Interceptação Aérea",
        true,
        format!("Caças em patrulha interceptaram aeronaves hostis perto de {place}."),
    );
    state.push_intel_report(
        engagement.target_owner,
        engagement.province,
        "Interceptação Aérea",
        false,
        format!("Nossas aeronaves foram interceptadas por caças inimigos perto de {place}."),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    fn mission(kind: AirMissionKind, home: ProvinceId, target: ProvinceId) -> AirMission {
        AirMission {
            kind,
            home_base: home,
            target,
            returning: false,
            patrol_fuel_ticks: 20,
            intercept_cooldown_ticks: 0,
        }
    }

    fn spawn_aircraft(s: &mut GameState, id: UnitId, owner: PlayerId, at: ProvinceId) -> ArmyId {
        s.spawn_army_for_unit(Unit {
            id,
            owner,
            kind: UnitKind::Aircraft,
            hp: 100,
            location: at,
            movement: None,
            supplied: true,
        })
    }

    /// Patrulha do jogador 1 sobre a província 2 e bombardeiro do jogador 2
    /// saindo da 3 rumo à 2, a `progress`% do trecho de 400 km.
    fn patrol_and_raider(progress: u32) -> (GameState, ArmyId, ArmyId) {
        let mut s = GameState::demo();
        let patrol = spawn_aircraft(&mut s, 500, 1, 2);
        s.armies.get_mut(&patrol).unwrap().air_mission =
            Some(mission(AirMissionKind::Patrol, 1, 2));
        let raider = spawn_aircraft(&mut s, 600, 2, 3);
        let movement = Movement {
            path: VecDeque::from([2]),
            ticks_left: 100 - progress,
            ticks_total: 100,
            retreating: false,
            stop: None,
        };
        let army = s.armies.get_mut(&raider).unwrap();
        army.air_mission = Some(mission(AirMissionKind::Strike, 4, 2));
        army.movement = Some(movement.clone());
        s.units.get_mut(&600).unwrap().movement = Some(movement);
        (s, patrol, raider)
    }

    #[test]
    fn patrulha_intercepta_aeronave_hostil_dentro_do_raio() {
        let (mut s, patrol, _) = patrol_and_raider(50); // 200 km da patrulha
        air_patrol_interception(&mut s);

        let raider_hp = s.units.get(&600).map_or(0, |u| u.hp);
        let patrol_hp = s.units[&500].hp;
        assert!(raider_hp < 100, "o invasor deve sofrer dano");
        assert!(patrol_hp < 100, "o invasor revida");
        assert!(patrol_hp >= raider_hp, "revide é mais fraco que o ataque");
        let cooldown = s.armies[&patrol].air_mission.as_ref().unwrap();
        assert_eq!(
            cooldown.intercept_cooldown_ticks,
            s.config.air_intercept_cooldown_ticks
        );
        for player in [1, 2] {
            assert!(s.players[&player]
                .intel_reports
                .iter()
                .any(|r| r.category == "Interceptação Aérea"));
        }
    }

    #[test]
    fn patrulha_ignora_alvo_fora_do_raio_e_respeita_recarga() {
        let (mut s, patrol, _) = patrol_and_raider(10); // 360 km > 300 km
        air_patrol_interception(&mut s);
        assert_eq!(s.units[&600].hp, 100);

        let (mut s, _, _) = patrol_and_raider(50);
        s.armies
            .get_mut(&patrol)
            .unwrap()
            .air_mission
            .as_mut()
            .unwrap()
            .intercept_cooldown_ticks = 2;
        air_patrol_interception(&mut s);
        assert_eq!(s.units[&600].hp, 100, "patrulha em recarga não dispara");

        tick_intercept_cooldowns(&mut s);
        tick_intercept_cooldowns(&mut s);
        air_patrol_interception(&mut s);
        assert!(s.units.get(&600).is_none_or(|u| u.hp < 100));
    }

    #[test]
    fn patrulha_nao_detecta_aeronave_furtiva_nem_aliada() {
        let (mut s, _, _) = patrol_and_raider(50);
        let stealth_def = s.config.units[&UnitKind::Aircraft].clone();
        s.config.units.insert(
            UnitKind::Aircraft,
            crate::config::UnitStats {
                stealth: true,
                ..stealth_def
            },
        );
        air_patrol_interception(&mut s);
        assert_eq!(s.units[&600].hp, 100);

        let (mut s, _, _) = patrol_and_raider(50);
        s.alliances.insert((1, 2));
        air_patrol_interception(&mut s);
        assert_eq!(s.units[&600].hp, 100);
    }
}
