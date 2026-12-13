use super::*;
use crate::commands::air_mission_fuel_cost;
use crate::config::MILLILITERS_PER_LITER;

pub(super) fn adjust(state: &GameState, player: &Player, policy: BotPolicy) -> Option<Command> {
    let caps = state.refining_capabilities_for(player.id);
    let (ground_need, aviation_need) = state
        .armies
        .values()
        .filter(|army| army.owner == player.id && army.air_mission.is_none())
        .fold((0_u64, 0_u64), |(ground, aviation), army| {
            let (army_ground, army_air) = demand(state, army);
            (
                ground.saturating_add(army_ground),
                aviation.saturating_add(army_air),
            )
        });
    let crude_capacity = u64::from(caps.liters_per_barrel)
        .saturating_mul(u64::from(state.config.refining.barrels_per_cycle.max(1)));
    let ground_rate = fill_rate(
        ground_need,
        player.fuel_ground,
        policy.ground_reserve_pct,
        crude_capacity.saturating_mul(u64::from(caps.ground_pct)) / 100,
    );
    let aviation_rate = if caps.can_aviation {
        fill_rate(
            aviation_need,
            player.fuel_aviation,
            policy.aviation_reserve_pct,
            crude_capacity.saturating_mul(u64::from(caps.aviation_pct)) / 100,
        )
    } else {
        0
    };
    let byproduct_rate = if caps.can_byproducts && ground_rate == 0 && aviation_rate == 0 {
        policy.refine_revenue_pct as u8
    } else {
        0
    };
    let old = &player.refining;
    if (
        old.auto_ground,
        old.auto_aviation,
        old.auto_byproducts,
        old.ground_rate_pct,
        old.aviation_rate_pct,
        old.byproducts_rate_pct,
    ) == (
        ground_rate > 0,
        aviation_rate > 0,
        byproduct_rate > 0,
        ground_rate,
        aviation_rate,
        byproduct_rate,
    ) {
        return None;
    }
    Some(Command::SetRefining {
        auto_ground: ground_rate > 0,
        auto_aviation: aviation_rate > 0,
        auto_byproducts: byproduct_rate > 0,
        ground_rate_pct: Some(ground_rate),
        aviation_rate_pct: Some(aviation_rate),
        byproducts_rate_pct: Some(byproduct_rate),
    })
}

fn fill_rate(need: u64, stock: i64, reserve_pct: i32, capacity: u64) -> u8 {
    if capacity == 0 {
        return 0;
    }
    let target = u128::from(need) * reserve_pct as u128 / 100;
    let deficit = target.saturating_sub(stock.max(0) as u128);
    // Degraus de 10% evitam pequenas oscilações a cada passo de deslocamento.
    let steps = (deficit * 10).div_ceil(u128::from(capacity));
    (steps.min(10) * 10) as u8
}

fn demand(state: &GameState, army: &Army) -> (u64, u64) {
    let is_air = army.units.iter().any(|id| {
        state
            .units
            .get(id)
            .is_some_and(|unit| unit.kind == UnitKind::Aircraft)
    });
    if is_air && army.movement.is_none() {
        let operational_base = state.provinces.get(&army.location).is_some_and(|p| {
            p.owner
                .is_some_and(|owner| state.are_allied(army.owner, owner))
                && p.has_operational_building(BuildingKind::Airbase)
        });
        if !operational_base {
            return (0, 0);
        }
        // Na ausência de um destino, reserva uma patrulha local por grupo estacionado.
        return (
            0,
            air_mission_fuel_cost(
                state,
                &army.units,
                1,
                AirMissionKind::Patrol,
                state.config.air_sortie_ticks,
            )
            .max(0) as u64,
        );
    }
    let Some(movement) = army.movement.as_ref().filter(|_| !army.paused) else {
        return (0, 0);
    };
    let rate = army
        .units
        .iter()
        .filter_map(|id| state.units.get(id))
        .map(|unit| {
            state
                .stats_for_unit(unit)
                .movement_fuel_milliliters_per_km()
        })
        .fold(0_u64, u64::saturating_add);
    let total_ticks = u64::from(movement.ticks_total.max(1));
    let current_leg = u64::from(
        movement
            .leg_km(&state.provinces, army.location)
            .unwrap_or(0),
    );
    let mut remaining_ml = current_leg
        .saturating_mul(rate)
        .saturating_mul(u64::from(movement.ticks_left))
        .div_ceil(total_ticks);
    for (from, to) in movement.path.iter().zip(movement.path.iter().skip(1)) {
        if let Some(edge) = state.provinces.get(from).and_then(|p| p.neighbor(*to)) {
            remaining_ml = remaining_ml.saturating_add(u64::from(edge.km).saturating_mul(rate));
        }
    }
    let liters = remaining_ml.div_ceil(MILLILITERS_PER_LITER);
    if is_air {
        (0, liters)
    } else {
        (liters, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taxa_reage_ao_deficit_de_combustivel() {
        assert_eq!(fill_rate(100, 125, 125, 100), 0);
        assert_eq!(fill_rate(100, 100, 125, 100), 30);
        assert_eq!(fill_rate(100, 0, 125, 100), 100);
        assert_eq!(fill_rate(100, 0, 125, 0), 0);
    }
}
