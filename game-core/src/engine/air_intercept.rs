//! Interceptação aérea: caças em patrulha engajam aeronaves hostis em voo.
//!
//! Uma patrulha (`AirMissionKind::Patrol`) parada sobre o alvo procura a
//! aeronave hostil em missão mais próxima dentro de
//! `config.air_intercept_radius_km`. Os dois lados trocam fogo uma vez; a
//! patrulha só volta a interceptar após `config.air_intercept_cooldown_ticks`.
//! Aeronaves furtivas não são detectadas pela patrulha.
//!
//! A missão `Intercept` (ordem "Interceptar" sobre um contato aéreo) engaja
//! também durante o voo e, quando fica sem alvo no raio, persegue o contato
//! hostil detectado pelo radar aéreo mais próximo dentro de
//! `config.air_intercept_pursuit_km`, gastando combustível de órbita.

use super::{army_distance_km, provinces_in_army_range, prune_dead_units_and_empty_armies};
use crate::commands::{air_direct_ticks, set_army_movement, shortest_distance_km};
use crate::model::*;
use std::collections::{BTreeMap, BTreeSet};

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
        .filter(|army| {
            army.air_mission.as_ref().is_some_and(|mission| {
                let on_station_or_intercepting = match mission.kind {
                    AirMissionKind::Patrol => army.movement.is_none(),
                    AirMissionKind::Intercept => true,
                    _ => false,
                };
                on_station_or_intercepting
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
    let engaged: BTreeSet<ArmyId> = engagements.iter().map(|e| e.patrol).collect();
    pursue_contacts(state, &engaged);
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
            super::apply_combat_damage(
                state,
                unit_id,
                damage,
                engagement.province,
                [
                    (engagement.patrol_owner, Some(engagement.patrol)),
                    (engagement.target_owner, None),
                ],
            );
        }
    }
    for engagement in engagements {
        report(state, &engagement);
    }
    prune_dead_units_and_empty_armies(state);
}

/// Interceptadores em órbita sem alvo no raio voam até o contato aéreo hostil
/// detectado mais próximo (dentro de `air_intercept_pursuit_km`).
fn pursue_contacts(state: &mut GameState, engaged: &BTreeSet<ArmyId>) {
    let pursuit_km = state.config.air_intercept_pursuit_km;
    if pursuit_km == 0 {
        return;
    }
    let hunters: Vec<ArmyId> = state
        .armies
        .values()
        .filter(|army| army.movement.is_none() && !engaged.contains(&army.id))
        .filter(|army| {
            army.air_mission.as_ref().is_some_and(|mission| {
                mission.kind == AirMissionKind::Intercept
                    && !mission.returning
                    && mission.patrol_fuel_ticks > 0
            })
        })
        .map(|army| army.id)
        .collect();
    let mut air_radar: BTreeMap<PlayerId, BTreeSet<ProvinceId>> = BTreeMap::new();
    for hunter_id in hunters {
        let Some(owner) = state.armies.get(&hunter_id).map(|army| army.owner) else {
            continue;
        };
        let radar = air_radar
            .entry(owner)
            .or_insert_with(|| state.radar_coverage_for(owner).air);
        let Some((from, to, members)) =
            nearest_detected_contact(state, hunter_id, radar, pursuit_km)
        else {
            continue;
        };
        let Some(ticks) = air_direct_ticks(state, owner, from, to, &members) else {
            continue;
        };
        let km = shortest_distance_km(&state.provinces, from, to).unwrap_or(0);
        let Some(mission) = state
            .armies
            .get_mut(&hunter_id)
            .and_then(|army| army.air_mission.as_mut())
        else {
            continue;
        };
        if mission.patrol_fuel_ticks <= ticks {
            continue; // sem combustível para a perseguição e a volta
        }
        mission.patrol_fuel_ticks -= ticks;
        mission.target = to;
        set_army_movement(
            state,
            hunter_id,
            Some(Movement::direct(to, ticks.max(1), km)),
        );
    }
}

/// `(origem, destino, membros)` da perseguição ao contato detectado mais próximo.
fn nearest_detected_contact(
    state: &GameState,
    hunter_id: ArmyId,
    air_radar: &BTreeSet<ProvinceId>,
    pursuit_km: u32,
) -> Option<(ProvinceId, ProvinceId, Vec<UnitId>)> {
    let hunter = state.armies.get(&hunter_id)?;
    let (_, destination) = state
        .armies
        .values()
        .filter(|hostile| hostile.air_mission.is_some())
        .filter(|hostile| !state.are_allied(hostile.owner, hunter.owner))
        .filter(|hostile| !state.army_is_stealth(hostile))
        .filter_map(|hostile| {
            // Mira no ponto para onde o contato está indo, não de onde saiu.
            let heading = hostile
                .movement
                .as_ref()
                .and_then(|movement| movement.path.front().copied())
                .unwrap_or(hostile.location);
            let detected = air_radar.contains(&hostile.location) || air_radar.contains(&heading);
            let distance = army_distance_km(state, hunter, hostile)?;
            (detected && distance <= pursuit_km && heading != hunter.location)
                .then_some((distance, heading))
        })
        .min()?;
    Some((hunter.location, destination, hunter.units.clone()))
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
            point: None,
            sortie: None,
            leg_origin: None,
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
            direct_km: None,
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

    fn airbase(s: &mut GameState, province: ProvinceId, kind: BuildingKind) {
        s.provinces.get_mut(&province).unwrap().buildings.insert(
            kind,
            BuildingInstance {
                kind,
                hp: 140,
                max_hp: 140,
            },
        );
    }

    fn hostile_raider_at(s: &mut GameState, at: ProvinceId) -> ArmyId {
        let raider = spawn_aircraft(s, 700, 2, at);
        s.armies.get_mut(&raider).unwrap().air_mission =
            Some(mission(AirMissionKind::Strike, 4, at));
        raider
    }

    fn launch_intercept(
        s: &mut GameState,
        army: ArmyId,
        target: ProvinceId,
    ) -> Result<(), crate::commands::CommandError> {
        crate::commands::apply(
            s,
            1,
            crate::commands::Command::LaunchAirMission {
                army,
                target,
                mission: AirMissionKind::Intercept,
            },
        )
    }

    #[test]
    fn ordem_interceptar_exige_contato_aereo_no_radar() {
        let mut s = GameState::demo();
        s.config.travel_time_scale = 3_600;
        s.players.get_mut(&1).unwrap().fuel_aviation = 100_000;
        airbase(&mut s, 1, BuildingKind::Airbase);
        let fighter = spawn_aircraft(&mut s, 800, 1, 1);

        hostile_raider_at(&mut s, 2);
        assert!(
            launch_intercept(&mut s, fighter, 2).is_err(),
            "sem radar, não há contato"
        );

        airbase(&mut s, 1, BuildingKind::RadarStation); // 450 km cobre a província 2
        assert!(
            launch_intercept(&mut s, fighter, 3).is_err(),
            "nenhum contato em 3"
        );
        launch_intercept(&mut s, fighter, 2).unwrap();
        let army = &s.armies[&fighter];
        assert_eq!(
            army.air_mission.as_ref().unwrap().kind,
            AirMissionKind::Intercept
        );
        assert!(army.air_mission.as_ref().unwrap().patrol_fuel_ticks > 0);
    }

    #[test]
    fn interceptador_persegue_contato_e_engaja_em_voo() {
        let mut s = GameState::demo();
        s.config.air_intercept_pursuit_km = 1000;
        let hunter = spawn_aircraft(&mut s, 800, 1, 1);
        s.armies.get_mut(&hunter).unwrap().air_mission = Some(AirMission {
            patrol_fuel_ticks: 500,
            ..mission(AirMissionKind::Intercept, 1, 1)
        });
        hostile_raider_at(&mut s, 3); // 800 km: fora do raio, dentro do radar da aeronave

        air_patrol_interception(&mut s);
        let army = &s.armies[&hunter];
        let movement = army.movement.as_ref().expect("deve perseguir o contato");
        assert_eq!(movement.path.front(), Some(&3));
        let fuel = army.air_mission.as_ref().unwrap().patrol_fuel_ticks;
        assert!(fuel < 500, "a perseguição gasta combustível de órbita");
        assert_eq!(s.units[&700].hp, 100);

        // A 90% do voo de 800 km (80 km do contato) o interceptador engaja ainda em voo.
        let near = Movement {
            ticks_left: 10,
            ticks_total: 100,
            ..s.armies[&hunter].movement.clone().unwrap()
        };
        s.armies.get_mut(&hunter).unwrap().movement = Some(near.clone());
        s.units.get_mut(&800).unwrap().movement = Some(near);
        air_patrol_interception(&mut s);
        assert!(s.units.get(&700).is_none_or(|u| u.hp < 100));
    }
}
