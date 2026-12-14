use super::*;

impl MatchManager {
    pub(super) fn restore_current_config(&self, record: &mut MatchRecord) {
        // Tempos de construção são regras de balanceamento do servidor e devem
        // acompanhar a configuração atual também nas partidas restauradas.
        let current_config = self.config.read().unwrap();
        for (kind, stats) in &mut record.state.config.buildings {
            if let Some(current) = current_config.buildings.get(kind) {
                stats.build_ticks = current.build_ticks;
            }
        }
        // Atualiza a árvore sem alterar os IDs já pesquisados.
        record.state.config.techs = current_config.techs.clone();
        record
            .state
            .config
            .missile_sprite_id
            .clone_from(&current_config.missile_sprite_id);
        record.state.config.missile_speed_km_per_hour = current_config.missile_speed_km_per_hour;
        record.state.config.missile_unit_damage = current_config.missile_unit_damage;
        record.state.config.missile_blast_radius_km = current_config.missile_blast_radius_km;
        record.state.config.embark_ticks = current_config.embark_ticks;
        record.state.config.air_sortie_ticks = current_config.air_sortie_ticks;
        record.state.config.aggressive_air_patrol = current_config.aggressive_air_patrol;
        record.state.config.refining.barrels_per_cycle = current_config.refining.barrels_per_cycle;
        record.state.config.air_centers = current_config.air_centers.clone();
        record.state.config.road_territories = Arc::clone(&current_config.road_territories);
        drop(current_config);
    }

    pub fn upsert_missile_stats(&self, id: &str, stats: crate::troops::SpecialStats) {
        let mut config = self.config.write().unwrap();
        if config.missile_sprite_id.as_deref() == Some(id) {
            stats.apply(&mut config);
        }
    }

    pub fn upsert_unit_definition(&self, definition: UnitDefinition) {
        self.config
            .write()
            .unwrap()
            .unit_definitions
            .insert(definition.id.clone(), definition);
    }
}
