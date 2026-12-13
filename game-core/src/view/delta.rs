use super::*;

impl StateDelta {
    /// Calcula apenas as diferenças entre a visão anterior e a nova visão do mesmo jogador.
    pub fn diff(prev: &PlayerView, next: &PlayerView) -> Self {
        let prev_me = prev.players.get(&prev.viewer);
        let next_me = next.players.get(&next.viewer);
        let prev_res = prev_me.and_then(|p| p.resources);
        let next_res = next_me.and_then(|p| p.resources);
        let my_resources = if prev_res != next_res { next_res } else { None };
        let prev_fg = prev_me.and_then(|p| p.fuel_ground);
        let next_fg = next_me.and_then(|p| p.fuel_ground);
        let my_fuel_ground = if prev_fg != next_fg { next_fg } else { None };
        let prev_fa = prev_me.and_then(|p| p.fuel_aviation);
        let next_fa = next_me.and_then(|p| p.fuel_aviation);
        let my_fuel_aviation = if prev_fa != next_fa { next_fa } else { None };
        let my_ordnance = next_me
            .and_then(|p| p.ordnance)
            .filter(|stock| prev_me.and_then(|p| p.ordnance) != Some(*stock));
        let prev_ref = prev_me.and_then(|p| p.refining);
        let next_ref = next_me.and_then(|p| p.refining);
        let my_refining = if prev_ref != next_ref { next_ref } else { None };
        let prev_rc = prev_me.and_then(|p| p.refining_caps);
        let next_rc = next_me.and_then(|p| p.refining_caps);
        let my_refining_caps = if prev_rc != next_rc { next_rc } else { None };

        let prev_techs = prev_me.and_then(|p| p.researched_techs.as_ref());
        let next_techs = next_me.and_then(|p| p.researched_techs.as_ref());
        let my_researched_techs = if prev_techs != next_techs {
            next_techs.cloned()
        } else {
            None
        };

        let prev_active = prev_me.and_then(|p| p.active_research.as_ref());
        let next_active = next_me.and_then(|p| p.active_research.as_ref());
        let my_active_research = if prev_active != next_active {
            next_active.cloned()
        } else {
            None
        };

        let prev_stab = prev_me.and_then(|p| p.stability);
        let next_stab = next_me.and_then(|p| p.stability);
        let my_stability = if prev_stab != next_stab {
            next_stab
        } else {
            None
        };

        let prev_intel = prev_me.and_then(|p| p.intel_reports.as_ref());
        let next_intel = next_me.and_then(|p| p.intel_reports.as_ref());
        let my_intel_reports = if prev_intel != next_intel {
            next_intel.cloned()
        } else {
            None
        };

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

        let prev_vps: BTreeMap<PlayerId, u32> = prev
            .players
            .iter()
            .map(|(&id, p)| (id, p.victory_points))
            .collect();
        let next_vps: BTreeMap<PlayerId, u32> = next
            .players
            .iter()
            .map(|(&id, p)| (id, p.victory_points))
            .collect();
        let player_vps = (prev_vps != next_vps).then_some(next_vps);

        Self {
            tick: next.tick,
            finished: (prev.finished != next.finished).then_some(next.finished),
            winner: (prev.winner != next.winner).then_some(next.winner),
            my_resources,
            my_fuel_ground,
            my_fuel_aviation,
            my_ordnance,
            my_refining,
            my_refining_caps,
            my_researched_techs,
            my_active_research,
            my_stability,
            my_intel_reports,
            player_vps,
            provinces_changed,
            units_upsert,
            units_removed,
            unit_definitions: (prev.unit_definitions != next.unit_definitions)
                .then(|| next.unit_definitions.clone()),
            armies_upsert,
            armies_removed,
            production: (prev.production != next.production).then(|| next.production.clone()),
            constructions: (prev.constructions != next.constructions)
                .then(|| next.constructions.clone()),
            missiles: (prev.missiles != next.missiles).then(|| next.missiles.clone()),
            salvos: (prev.salvos != next.salvos).then(|| next.salvos.clone()),
            radar_contacts: (prev.radar_contacts != next.radar_contacts)
                .then(|| next.radar_contacts.clone()),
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
        if let Some(pl) = self.players.get_mut(&self.viewer) {
            if let Some(res) = delta.my_resources {
                pl.resources = Some(res);
            }
            if let Some(fg) = delta.my_fuel_ground {
                pl.fuel_ground = Some(fg);
            }
            if let Some(fa) = delta.my_fuel_aviation {
                pl.fuel_aviation = Some(fa);
            }
            if let Some(stock) = delta.my_ordnance {
                pl.ordnance = Some(stock);
            }
            if let Some(rf) = delta.my_refining {
                pl.refining = Some(rf);
            }
            if let Some(rc) = delta.my_refining_caps {
                pl.refining_caps = Some(rc);
            }
            if let Some(ref techs) = delta.my_researched_techs {
                pl.researched_techs = Some(techs.clone());
            }
            if let Some(ref act) = delta.my_active_research {
                pl.active_research = Some(act.clone());
            }
            if let Some(stab) = delta.my_stability {
                pl.stability = Some(stab);
            }
            if let Some(ref intel) = delta.my_intel_reports {
                pl.intel_reports = Some(intel.clone());
            }
        }
        if let Some(ref vps) = delta.player_vps {
            for (&pid, &vp) in vps {
                if let Some(pl) = self.players.get_mut(&pid) {
                    pl.victory_points = vp;
                }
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
        if let Some(ref definitions) = delta.unit_definitions {
            self.unit_definitions = definitions.clone();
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
        if let Some(ref cons) = delta.constructions {
            self.constructions = cons.clone();
        }
        if let Some(ref ms) = delta.missiles {
            self.missiles = ms.clone();
        }
        if let Some(ref salvos) = delta.salvos {
            self.salvos = salvos.clone();
        }
        if let Some(ref rc) = delta.radar_contacts {
            self.radar_contacts = rc.clone();
        }
        if let Some(ref a) = delta.alliances {
            self.alliances = a.clone();
        }
        if let Some(ref p) = delta.alliance_proposals {
            self.alliance_proposals = p.clone();
        }
    }
}
