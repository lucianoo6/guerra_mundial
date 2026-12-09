//! Visão filtrada por Fog of War (calculada no servidor) e protocolo de deltas.

use crate::config::GameConfig;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(crate) const VISION_KM_PER_LEVEL: u32 = 112;
/// Domínios de radar: 0 = Terra, 1 = Mar, 2 = Ar.
const RADAR_DOMAINS: usize = 3;

/// Províncias cobertas pelo radar de um jogador, separadas por domínio.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadarCoverage {
    pub ground: BTreeSet<ProvinceId>,
    pub naval: BTreeSet<ProvinceId>,
    pub air: BTreeSet<ProvinceId>,
}

impl RadarCoverage {
    /// Conjunto que detecta a assinatura; `None` para assinaturas só visuais.
    pub fn for_signature(&self, signature: DetectionSignature) -> Option<&BTreeSet<ProvinceId>> {
        match signature {
            DetectionSignature::GroundRadar => Some(&self.ground),
            DetectionSignature::NavalSonar => Some(&self.naval),
            DetectionSignature::AirRadar => Some(&self.air),
            DetectionSignature::VisualOnly => None,
        }
    }

    /// Máscara `RADAR_COVERAGE_*` da província.
    pub fn mask_at(&self, province: ProvinceId) -> u8 {
        [
            (&self.ground, RADAR_COVERAGE_GROUND),
            (&self.naval, RADAR_COVERAGE_NAVAL),
            (&self.air, RADAR_COVERAGE_AIR),
        ]
        .into_iter()
        .filter(|(set, _)| set.contains(&province))
        .fold(0, |mask, (_, bit)| mask | bit)
    }
}

fn force_position_anchors(
    provinces: &BTreeMap<ProvinceId, Province>,
    location: ProvinceId,
    movement: Option<&Movement>,
) -> Vec<(ProvinceId, u32)> {
    let Some(movement) = movement else {
        return vec![(location, 0)];
    };
    let Some(&next) = movement.path.front() else {
        return vec![(location, 0)];
    };
    let Some(edge_km) = movement.leg_km(provinces, location) else {
        return vec![(location, 0)];
    };
    let total = movement.ticks_total.max(1);
    let elapsed = total.saturating_sub(movement.ticks_left.min(total));
    let traveled = ((u64::from(edge_km) * u64::from(elapsed)) / u64::from(total)) as u32;
    vec![
        (location, traveled),
        (next, edge_km.saturating_sub(traveled)),
    ]
}

mod double_option {
    use serde::{Deserialize, Deserializer};

    pub fn deserialize<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
    where
        T: Deserialize<'de>,
        D: Deserializer<'de>,
    {
        Deserialize::deserialize(deserializer).map(Some)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerPublicInfo {
    pub id: PlayerId,
    pub name: String,
    /// Recursos são enviados apenas para o próprio jogador (nunca vaza economia inimiga).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<Resources>,
    /// Estoque de Gasolina/Diesel refinados em litros (apenas próprio jogador).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuel_ground: Option<i64>,
    /// Estoque de Querosene de Aviação (QAV) em litros (apenas próprio jogador).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuel_aviation: Option<i64>,
    /// Configurações de refino automático (apenas próprio jogador).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refining: Option<RefiningSettings>,
    /// Capacidades e taxas efetivas de refino da nação (apenas próprio jogador).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refining_caps: Option<RefiningCapabilities>,
    /// Tecnologias concluídas (enviadas apenas ao próprio jogador).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub researched_techs: Option<BTreeSet<String>>,
    /// Pesquisa em andamento (enviada apenas ao próprio jogador).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "double_option::deserialize"
    )]
    pub active_research: Option<Option<ResearchOrder>>,
    /// Velocidade de pesquisa da nação em percentual (100 = 1.00x; enviada apenas ao próprio jogador).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub research_speed_pct: Option<u16>,
    /// Estabilidade interna (média de moral, 0..=100; enviada apenas ao próprio jogador).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stability: Option<u8>,
    /// Pontos de Vitória atualmente controlados por este jogador (público para placar E3).
    #[serde(default)]
    pub victory_points: u32,
    /// Primeira província núcleo (capital) do jogador, usada pelo cliente para identificar a bandeira nacional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_province: Option<ProvinceId>,
    /// Relatórios táticos recentes de espionagem/aéreo/mísseis (apenas próprio jogador).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intel_reports: Option<Vec<IntelReport>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvinceView {
    pub id: ProvinceId,
    pub name: String,
    pub owner: Option<PlayerId>,
    #[serde(default)]
    pub terrain: Terrain,
    #[serde(default)]
    pub is_sea: bool,
    #[serde(default)]
    pub coastal: bool,
    #[serde(default)]
    pub victory_points: u32,
    #[serde(default)]
    pub is_key_province: bool,
    pub visible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub income: Option<Resources>,
    /// Construções visíveis nesta província (vazias na Névoa de Guerra).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub buildings: BTreeMap<BuildingKind, BuildingInstance>,
    /// Moral local (0..=100, visível apenas fora da Névoa de Guerra).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub morale: Option<u8>,
    /// Ticks restantes de ocupação (visível apenas fora da Névoa de Guerra).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occupation_ticks: Option<u32>,
    /// Cobertura real de radar do jogador nesta província (bits `RADAR_COVERAGE_*`).
    /// O cliente pinta a área a partir disto, em vez de um círculo aproximado.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub radar: u8,
}

pub const RADAR_COVERAGE_GROUND: u8 = 1;
pub const RADAR_COVERAGE_NAVAL: u8 = 2;
pub const RADAR_COVERAGE_AIR: u8 = 4;

fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

/// Contato de radar não identificado detectado além do alcance visual direto.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RadarContact {
    pub province: ProvinceId,
    pub signature: DetectionSignature,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub air_only: bool,
    /// Próxima província do trecho atual quando o contato está em movimento (sem revelar rota futura).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_province: Option<ProvinceId>,
    /// Progresso atual no trecho `province -> next_province` em milésimos (`0..=1000`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_milli: Option<u16>,
}

/// Snapshot completo filtrado pela Fog of War de `viewer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerView {
    pub tick: u64,
    pub viewer: PlayerId,
    pub finished: bool,
    pub winner: Option<PlayerId>,
    #[serde(default)]
    pub victory_points_goal: u32,
    pub config: GameConfig,
    pub players: BTreeMap<PlayerId, PlayerPublicInfo>,
    pub provinces: BTreeMap<ProvinceId, ProvinceView>,
    /// Apenas unidades em províncias visíveis a `viewer` (rotas inimigas filtradas).
    pub units: BTreeMap<UnitId, Unit>,
    #[serde(default)]
    pub unit_definitions: BTreeMap<UnitId, String>,
    /// Apenas exércitos em províncias visíveis a `viewer` (rotas inimigas filtradas).
    #[serde(default)]
    pub armies: BTreeMap<ArmyId, Army>,
    /// Apenas a fila de produção do próprio `viewer`.
    pub production: Vec<ProductionOrder>,
    /// Apenas a fila de construções do próprio `viewer` (J5).
    #[serde(default)]
    pub constructions: Vec<ConstructionOrder>,
    /// Mísseis táticos em voo visíveis ao `viewer` (próprios ou rumo a província visível).
    #[serde(default)]
    pub missiles: Vec<MissileFlight>,
    #[serde(default)]
    pub salvos: Vec<SalvoVisual>,
    /// Contatos de radar não identificados detectados além do alcance visual direto.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub radar_contacts: Vec<RadarContact>,
    pub alliances: BTreeSet<(PlayerId, PlayerId)>,
    pub alliance_proposals: BTreeSet<(PlayerId, PlayerId)>,
}

/// Delta incremental entre dois `PlayerView` consecutivos do mesmo jogador.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateDelta {
    pub tick: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "double_option::deserialize"
    )]
    pub winner: Option<Option<PlayerId>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub my_resources: Option<Resources>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_fuel_ground: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_fuel_aviation: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_refining: Option<RefiningSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_refining_caps: Option<RefiningCapabilities>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_researched_techs: Option<BTreeSet<String>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "double_option::deserialize"
    )]
    pub my_active_research: Option<Option<ResearchOrder>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_stability: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_intel_reports: Option<Vec<IntelReport>>,
    /// Mapa atualizado de Pontos de Vitória por jogador quando muda (E3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_vps: Option<BTreeMap<PlayerId, u32>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provinces_changed: Vec<ProvinceView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units_upsert: Vec<Unit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units_removed: Vec<UnitId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_definitions: Option<BTreeMap<UnitId, String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub armies_upsert: Vec<Army>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub armies_removed: Vec<ArmyId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub production: Option<Vec<ProductionOrder>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constructions: Option<Vec<ConstructionOrder>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missiles: Option<Vec<MissileFlight>>,
    pub salvos: Option<Vec<SalvoVisual>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radar_contacts: Option<Vec<RadarContact>>,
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
    if safe_path.is_empty() {
        return None;
    }
    Some(Movement {
        path: safe_path,
        ticks_left: mv.ticks_left,
        ticks_total: mv.ticks_total,
        retreating: mv.retreating,
        stop: None,
        direct_km: None,
    })
}

impl GameState {
    /// Retorna verdadeiro se a unidade possui assinatura furtiva (`stealth`).
    pub fn unit_is_stealth(&self, unit: &Unit) -> bool {
        self.stats_for_unit(unit).stealth
    }

    /// Retorna verdadeiro se todas as unidades vivas do exército são furtivas (`stealth`).
    pub fn army_is_stealth(&self, army: &Army) -> bool {
        !army.units.is_empty()
            && army
                .units
                .iter()
                .all(|uid| self.units.get(uid).is_some_and(|u| self.unit_is_stealth(u)))
    }

    /// Calcula o conjunto de províncias visíveis para `viewer` (próprias + aliadas + alcance das unidades).
    pub fn visible_provinces_for(&self, viewer: PlayerId) -> BTreeSet<ProvinceId> {
        let mut friendly = self.allies_of(viewer);
        friendly.insert(viewer);

        let mut max_depth: BTreeMap<ProvinceId, u8> = BTreeMap::new();
        for p in self.provinces.values() {
            if p.owner.is_some_and(|o| friendly.contains(&o)) {
                let mut bonus = 0u8;
                for b in p.buildings.values() {
                    if b.hp > 0 {
                        bonus = bonus.max(self.config.building(b.kind).vision_bonus);
                    }
                }
                let depth = 1u8.saturating_add(bonus);
                max_depth
                    .entry(p.id)
                    .and_modify(|d| *d = (*d).max(depth))
                    .or_insert(depth);
            }
        }
        for u in self.units.values() {
            if friendly.contains(&u.owner) {
                let r = self
                    .stats_for_unit(u)
                    .vision_range
                    .saturating_add(self.tech_vision_bonus(u.owner, u.kind));
                max_depth
                    .entry(u.location)
                    .and_modify(|d| *d = (*d).max(r))
                    .or_insert(r);
            }
        }
        // J7 + J8: revelações temporárias de reconhecimento aéreo e espionagem.
        for &fid in &friendly {
            if let Some(pl) = self.players.get(&fid) {
                for (&pid, &until) in &pl.recon_reveals {
                    if until > self.tick {
                        max_depth
                            .entry(pid)
                            .and_modify(|d| *d = (*d).max(1))
                            .or_insert(1);
                    }
                }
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

    /// Retorna os IDs de unidades hostis vivas em `target` visíveis para `viewer`,
    /// aplicando exatamente as mesmas regras de Fog of War de `visible_for` sem
    /// alocar nem construir o `PlayerView` completo de todas as províncias.
    pub fn visible_hostile_units_at(
        &self,
        viewer: PlayerId,
        target: ProvinceId,
    ) -> BTreeSet<UnitId> {
        let mut friendly_owners = self.allies_of(viewer);
        friendly_owners.insert(viewer);

        let candidates: Vec<&Unit> = self
            .units
            .values()
            .filter(|u| u.location == target && u.hp > 0 && !friendly_owners.contains(&u.owner))
            .collect();
        if candidates.is_empty() {
            return BTreeSet::new();
        }

        let target_owned_by_friendly = self
            .provinces
            .get(&target)
            .and_then(|p| p.owner)
            .is_some_and(|o| friendly_owners.contains(&o));
        let has_friendly_stationary = self.units.values().any(|u| {
            u.location == target && u.movement.is_none() && friendly_owners.contains(&u.owner)
        });
        let has_friendly_aa = self.units.values().any(|u| {
            u.hp > 0
                && u.location == target
                && u.kind == UnitKind::AntiAir
                && friendly_owners.contains(&u.owner)
        });

        let mut visible = BTreeSet::new();
        let mut unresolved: Vec<&Unit> = Vec::new();
        for unit in candidates {
            let engaged = unit.movement.is_none() && has_friendly_stationary;
            if engaged {
                visible.insert(unit.id);
                continue;
            }
            if self.stats_for_unit(unit).stealth {
                if has_friendly_aa {
                    visible.insert(unit.id);
                }
                continue;
            }
            if target_owned_by_friendly {
                visible.insert(unit.id);
                continue;
            }
            if let Some(mv) = unit.movement.as_ref() {
                if let Some(next) = mv.path.front() {
                    let entering_friendly = self
                        .provinces
                        .get(next)
                        .and_then(|p| p.owner)
                        .is_some_and(|o| friendly_owners.contains(&o));
                    if entering_friendly && mv.ticks_left.saturating_mul(2) <= mv.ticks_total {
                        visible.insert(unit.id);
                        continue;
                    }
                }
            }
            unresolved.push(unit);
        }

        if unresolved.is_empty() {
            return visible;
        }

        // Só calcula alcance de visão de unidades + radar se ainda houver alvos não resolvidos.
        let radar = self.radar_coverage_for(viewer);
        let max_pid = self.provinces.keys().next_back().copied().unwrap_or(0) as usize;
        let mut unit_vision_best = vec![0u32; max_pid + 1];
        let mut unit_vision_seen = vec![false; max_pid + 1];
        let mut unit_vision_queue: VecDeque<(ProvinceId, u32)> = VecDeque::new();
        let active_air_units: BTreeSet<UnitId> = self
            .armies
            .values()
            .filter(|army| army.air_mission.is_some() || army.movement.is_some())
            .flat_map(|army| army.units.iter().copied())
            .collect();
        for unit in self.units.values() {
            if !friendly_owners.contains(&unit.owner) {
                continue;
            }
            if unit.kind == UnitKind::Aircraft && !active_air_units.contains(&unit.id) {
                continue;
            }
            let base_sight = if unit.kind == UnitKind::Aircraft {
                u32::from(self.stats_for_unit(unit).vision_range)
                    .saturating_mul(VISION_KM_PER_LEVEL)
            } else {
                self.stats_for_unit(unit).effective_radar_range_km()
            };
            let range = base_sight.saturating_add(
                u32::from(self.tech_vision_bonus(unit.owner, unit.kind))
                    .saturating_mul(VISION_KM_PER_LEVEL),
            );
            for (anchor, distance_to_anchor) in
                force_position_anchors(&self.provinces, unit.location, unit.movement.as_ref())
            {
                let idx = anchor as usize;
                if distance_to_anchor > range || idx >= unit_vision_best.len() {
                    continue;
                }
                let remaining = range - distance_to_anchor;
                if !unit_vision_seen[idx] || unit_vision_best[idx] <= remaining {
                    unit_vision_seen[idx] = true;
                    unit_vision_best[idx] = remaining;
                    unit_vision_queue.push_back((anchor, remaining));
                }
            }
        }
        while let Some((current, remaining_km)) = unit_vision_queue.pop_front() {
            let Some(province) = self.provinces.get(&current) else {
                continue;
            };
            for neighbor in &province.neighbors {
                if neighbor.km > remaining_km {
                    continue;
                }
                let next_remaining = remaining_km - neighbor.km;
                let idx = neighbor.id as usize;
                if idx < unit_vision_best.len()
                    && (!unit_vision_seen[idx] || unit_vision_best[idx] < next_remaining)
                {
                    unit_vision_seen[idx] = true;
                    unit_vision_best[idx] = next_remaining;
                    unit_vision_queue.push_back((neighbor.id, next_remaining));
                }
            }
        }

        for unit in unresolved {
            let anchors =
                force_position_anchors(&self.provinces, unit.location, unit.movement.as_ref());
            let in_unit_vision = anchors.iter().any(|(anchor, distance)| {
                let idx = *anchor as usize;
                idx < unit_vision_best.len()
                    && unit_vision_seen[idx]
                    && unit_vision_best[idx] >= *distance
            });
            if in_unit_vision {
                visible.insert(unit.id);
                continue;
            }
            // Contato de radar (blip) também é alvejável, mas só pelo sensor do
            // domínio certo: o radar antiaéreo não marca tropas terrestres.
            let Some(coverage) = radar.for_signature(unit.kind.detection_signature()) else {
                continue;
            };
            if anchors.iter().any(|(anchor, _)| coverage.contains(anchor)) {
                visible.insert(unit.id);
            }
        }

        visible
    }

    /// Gera a visão completa filtrada por Fog of War para o jogador `viewer`.
    pub fn visible_for(&self, viewer: PlayerId) -> PlayerView {
        let visible_set = self.visible_provinces_for(viewer);
        let exact_air = !self.config.air_centers.is_empty();
        let radar = self.radar_coverage(viewer, !exact_air);
        let mut friendly_owners = self.allies_of(viewer);
        friendly_owners.insert(viewer);

        let mut air_sensors = BTreeMap::<[i32; 2], (u32, u32)>::new();
        let mut aircraft_positions = BTreeMap::new();
        if exact_air {
            for army in self
                .armies
                .values()
                .filter(|a| a.air_mission.is_some() || a.movement.is_some())
            {
                let Some(position) = army
                    .air_mission
                    .as_ref()
                    .and_then(|mission| crate::commands::air_current_point(self, army, mission))
                    .or_else(|| {
                        radar_position(
                            &self.config.air_centers,
                            army.location,
                            army.movement.as_ref(),
                        )
                    })
                else {
                    continue;
                };
                for id in &army.units {
                    let Some(unit) = self
                        .units
                        .get(id)
                        .filter(|u| u.hp > 0 && u.kind == UnitKind::Aircraft)
                    else {
                        continue;
                    };
                    aircraft_positions.insert(*id, position);
                    if friendly_owners.contains(&army.owner) {
                        let range = self
                            .stats_for_unit(unit)
                            .effective_radar_range_km()
                            .saturating_add(
                                u32::from(self.tech_vision_bonus(unit.owner, unit.kind))
                                    * VISION_KM_PER_LEVEL,
                            );
                        let ranges = air_sensors.entry(position).or_default();
                        ranges.0 = ranges.0.max(range);
                        if self.stats_for_unit(unit).low_flight {
                            ranges.1 = ranges.1.max(range);
                        }
                    }
                }
            }
        }
        let mut air_contacts = BTreeSet::new();
        let mut air_identified = BTreeSet::new();
        if !air_sensors.is_empty() {
            for unit in self.units.values().filter(|u| {
                u.hp > 0 && !friendly_owners.contains(&u.owner) && !self.unit_is_stealth(u)
            }) {
                let Some(position) = aircraft_positions.get(&unit.id).copied().or_else(|| {
                    radar_position(
                        &self.config.air_centers,
                        unit.location,
                        unit.movement.as_ref(),
                    )
                }) else {
                    continue;
                };
                for (&center, &(range, low_range)) in &air_sensors {
                    if range == 0 || center[1].abs_diff(position[1]) > range.saturating_mul(9100) {
                        continue;
                    }
                    let distance = crate::commands::air_point_distance_km(center, position);
                    if distance <= range {
                        if unit.kind == UnitKind::Aircraft
                            || (low_range > 0 && distance <= low_range)
                        {
                            air_identified.insert(unit.id);
                            break;
                        }
                        air_contacts.insert(unit.id);
                    }
                }
            }
        }

        // Visão direta das unidades amigas. Ela é separada da visão territorial
        // para que uma construção ou uma província conhecida não revele, por si
        // só, todas as forças inimigas presentes no local.
        let mut unit_vision_best: BTreeMap<ProvinceId, u32> = BTreeMap::new();
        let mut unit_vision_queue: VecDeque<(ProvinceId, u32)> = VecDeque::new();
        let active_air_units: BTreeSet<UnitId> = self
            .armies
            .values()
            .filter(|army| army.air_mission.is_some() || army.movement.is_some())
            .flat_map(|army| army.units.iter().copied())
            .collect();
        for unit in self.units.values() {
            if !friendly_owners.contains(&unit.owner) {
                continue;
            }
            if unit.kind == UnitKind::Aircraft
                && (exact_air || !active_air_units.contains(&unit.id))
            {
                continue;
            }
            let base_sight = if unit.kind == UnitKind::Aircraft {
                u32::from(self.stats_for_unit(unit).vision_range)
                    .saturating_mul(VISION_KM_PER_LEVEL)
            } else {
                self.stats_for_unit(unit).effective_radar_range_km()
            };
            let range = base_sight.saturating_add(
                u32::from(self.tech_vision_bonus(unit.owner, unit.kind))
                    .saturating_mul(VISION_KM_PER_LEVEL),
            );
            for (anchor, distance_to_anchor) in
                force_position_anchors(&self.provinces, unit.location, unit.movement.as_ref())
            {
                if distance_to_anchor > range {
                    continue;
                }
                let remaining = range - distance_to_anchor;
                if unit_vision_best.get(&anchor).copied().unwrap_or(0) <= remaining {
                    unit_vision_best.insert(anchor, remaining);
                    unit_vision_queue.push_back((anchor, remaining));
                }
            }
        }
        while let Some((current, remaining_km)) = unit_vision_queue.pop_front() {
            let Some(province) = self.provinces.get(&current) else {
                continue;
            };
            for neighbor in &province.neighbors {
                if neighbor.km > remaining_km {
                    continue;
                }
                let next_remaining = remaining_km - neighbor.km;
                if unit_vision_best.get(&neighbor.id).copied().unwrap_or(0) < next_remaining {
                    unit_vision_best.insert(neighbor.id, next_remaining);
                    unit_vision_queue.push_back((neighbor.id, next_remaining));
                }
            }
        }
        let friendly_aa_provinces: BTreeSet<ProvinceId> = self
            .units
            .values()
            .filter(|u| {
                u.hp > 0 && u.kind == UnitKind::AntiAir && friendly_owners.contains(&u.owner)
            })
            .map(|u| u.location)
            .collect();
        let friendly_stationary_provinces: BTreeSet<_> = self
            .units
            .values()
            .filter(|unit| {
                unit.hp > 0
                    && unit.movement.is_none()
                    && friendly_owners.contains(&unit.owner)
                    && !active_air_units.contains(&unit.id)
            })
            .map(|unit| unit.location)
            .collect();
        let force_is_visible = |owner: PlayerId,
                                location: ProvinceId,
                                movement: Option<&Movement>,
                                is_stealth: bool| {
            if self.are_allied(owner, viewer) {
                return true;
            }
            // O combate tem prioridade sobre a névoa. Apenas forças realmente
            // paradas juntas contam; atravessar a mesma província não revela tudo.
            let engaged_with_friendly =
                movement.is_none() && friendly_stationary_provinces.contains(&location);
            if engaged_with_friendly {
                return true;
            }
            // Unidades furtivas (ex.: B-2 Spirit) permanecem invisíveis a radares,
            // fronteiras e visão normal; só são detectadas em combate direto ou por
            // defesa antiaérea na mesma província (curtíssima distância).
            if is_stealth {
                return friendly_aa_provinces.contains(&location);
            }
            if self
                .provinces
                .get(&location)
                .and_then(|province| province.owner)
                .is_some_and(|province_owner| friendly_owners.contains(&province_owner))
            {
                return true;
            }

            // Em território hostil ou desconhecido, a força é identificada visualmente
            // quando entra no alcance visual real de alguma unidade amiga ou sob reconhecimento ativo.
            let force_anchors = force_position_anchors(&self.provinces, location, movement);
            if force_anchors.iter().any(|(anchor, distance)| {
                unit_vision_best
                    .get(anchor)
                    .is_some_and(|remaining| *remaining >= *distance)
            }) {
                return true;
            }
            // Reconhecimento aéreo/espionagem ativo identifica forças na província alvo.
            let recon_active = friendly_owners.iter().any(|fid| {
                self.players
                    .get(fid)
                    .and_then(|pl| pl.recon_reveals.get(&location))
                    .is_some_and(|until| *until > self.tick)
            });
            if recon_active {
                return true;
            }

            // Durante uma invasão, revela a força assim que a animação cruza
            // a metade da aresta (a fronteira), antes de chegar ao ponto de conquista.
            let Some(movement) = movement else {
                return false;
            };
            let Some(next) = movement.path.front() else {
                return false;
            };
            let entering_friendly_territory = self
                .provinces
                .get(next)
                .and_then(|province| province.owner)
                .is_some_and(|province_owner| friendly_owners.contains(&province_owner));
            let crossed_border = movement.ticks_left.saturating_mul(2) <= movement.ticks_total;
            entering_friendly_territory && crossed_border
        };

        let players = self
            .players
            .values()
            .map(|pl| {
                let is_me = pl.id == viewer;
                (
                    pl.id,
                    PlayerPublicInfo {
                        id: pl.id,
                        name: pl.name.clone(),
                        resources: is_me.then_some(pl.resources),
                        fuel_ground: is_me.then_some(pl.fuel_ground),
                        fuel_aviation: is_me.then_some(pl.fuel_aviation),
                        refining: is_me.then_some(pl.refining),
                        refining_caps: is_me.then(|| self.refining_capabilities_for(pl.id)),
                        researched_techs: is_me.then(|| pl.researched_techs.clone()),
                        active_research: is_me.then(|| pl.active_research.clone()),
                        research_speed_pct: is_me.then_some(pl.research_speed_pct),
                        stability: is_me.then(|| self.player_stability(pl.id)),
                        victory_points: self.player_victory_points(pl.id),
                        home_province: pl.core_provinces.iter().next().copied(),
                        intel_reports: is_me.then(|| pl.intel_reports.clone()),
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
                        is_sea: p.is_sea,
                        coastal: self.is_coastal(p.id),
                        victory_points: p.victory_points,
                        is_key_province: p.is_key_province,
                        visible: vis,
                        income: vis.then_some(p.income),
                        buildings: if vis {
                            p.buildings.clone()
                        } else {
                            BTreeMap::new()
                        },
                        morale: (vis && !p.is_sea).then_some(p.morale),
                        occupation_ticks: (vis && !p.is_sea).then_some(p.occupation_ticks),
                        radar: radar.mask_at(p.id),
                    },
                )
            })
            .collect();

        let units: BTreeMap<UnitId, Unit> = self
            .units
            .iter()
            .filter(|(_, u)| {
                air_identified.contains(&u.id)
                    || force_is_visible(
                        u.owner,
                        u.location,
                        u.movement.as_ref(),
                        self.unit_is_stealth(u),
                    )
            })
            .map(|(&id, u)| {
                let mut cloned = u.clone();
                cloned.movement =
                    sanitize_movement(u.movement.as_ref(), u.owner, viewer, self, &visible_set);
                (id, cloned)
            })
            .collect();

        let unit_definitions = units
            .keys()
            .filter_map(|id| {
                self.unit_definitions
                    .get(id)
                    .map(|value| (*id, value.clone()))
            })
            .collect();

        let armies = self
            .armies
            .iter()
            .filter(|(_, a)| {
                a.units.iter().any(|id| air_identified.contains(id))
                    || force_is_visible(
                        a.owner,
                        a.location,
                        a.movement.as_ref(),
                        self.army_is_stealth(a),
                    )
            })
            .map(|(&id, a)| {
                let mut cloned = a.clone();
                cloned.movement =
                    sanitize_movement(a.movement.as_ref(), a.owner, viewer, self, &visible_set);
                if !self.are_allied(a.owner, viewer) {
                    cloned.attack_target = None;
                    cloned.air_mission = None;
                    cloned.home_base = None;
                    cloned.bombard_target = None;
                    cloned.repeat_air_patrol_point = None;
                    cloned.patrol_waypoints.clear();
                }
                (id, cloned)
            })
            .collect();

        let production = self
            .production
            .iter()
            .filter(|o| o.owner == viewer)
            .cloned()
            .collect();

        let constructions = self
            .constructions
            .iter()
            .filter(|o| o.owner == viewer)
            .cloned()
            .collect();

        let missiles = self
            .missiles
            .iter()
            .filter(|m| self.are_allied(m.owner, viewer) || visible_set.contains(&m.target))
            .map(|m| {
                let mut cloned = m.clone();
                // Não vaza a província de lançamento inimiga se ela estiver na Névoa de Guerra.
                if !self.are_allied(m.owner, viewer) && !visible_set.contains(&m.from) {
                    cloned.from = cloned.target;
                }
                cloned
            })
            .collect();
        let salvos = self
            .ranged_impacts
            .iter()
            .filter(|impact| {
                impact.attacker == viewer
                    && (impact
                        .visual
                        .as_ref()
                        .is_some_and(|v| v.coordinates.is_some())
                        || impact.damage.iter().all(|(id, _)| units.contains_key(id)))
            })
            .filter_map(|impact| impact.visual.clone())
            .filter(|visual| {
                visual.coordinates.is_some()
                    || (visible_set.contains(&visual.to.0) && visible_set.contains(&visual.to.1))
            })
            .collect();

        let alliance_proposals = self
            .alliance_proposals
            .iter()
            .copied()
            .filter(|&(a, b)| a == viewer || b == viewer)
            .collect();

        let total_vp = self.total_victory_points();
        let vp_goal = self.victory_points_target.unwrap_or_else(|| {
            ((total_vp as u64 * self.config.victory_control_percent as u64).div_ceil(100)) as u32
        });

        // Contatos de radar estilo Conflict of Nations:
        // Qualquer unidade hostil NÃO furtiva e NÃO identificada visualmente que entre na cobertura
        // de radar do seu domínio (Ground / Naval / Air) aparece como blip anônimo de assinatura,
        // sem revelar quantidade, tipo exato, HP ou dono.
        let mut radar_contacts_set: BTreeSet<RadarContact> = BTreeSet::new();
        for u in self.units.values() {
            if self.are_allied(u.owner, viewer)
                || self.unit_is_stealth(u)
                || units.contains_key(&u.id)
            {
                continue;
            }
            let sig = u.kind.detection_signature();
            let Some(domain_radar) = radar.for_signature(sig) else {
                continue;
            };
            let radar_location =
                force_position_anchors(&self.provinces, u.location, u.movement.as_ref())
                    .into_iter()
                    .filter(|(anchor, _)| domain_radar.contains(anchor))
                    .min_by_key(|(_, distance)| *distance)
                    .map(|(anchor, _)| anchor);
            if let Some(prov) =
                radar_location.or_else(|| air_contacts.contains(&u.id).then_some(u.location))
            {
                let (contact_prov, next_province, progress_milli) = match u.movement.as_ref() {
                    Some(mv) if !mv.path.is_empty() => {
                        let next = mv.path.front().copied();
                        let total = mv.ticks_total.max(1);
                        let elapsed = total.saturating_sub(mv.ticks_left.min(total));
                        let milli =
                            ((u64::from(elapsed) * 1000) / u64::from(total)).min(1000) as u16;
                        (u.location, next, Some(milli))
                    }
                    _ => (prov, None, None),
                };
                radar_contacts_set.insert(RadarContact {
                    province: contact_prov,
                    signature: sig,
                    air_only: radar_location.is_none(),
                    next_province,
                    progress_milli,
                });
            }
        }
        let radar_contacts: Vec<RadarContact> = radar_contacts_set.into_iter().collect();

        PlayerView {
            tick: self.tick,
            viewer,
            finished: self.finished,
            winner: self.winner,
            victory_points_goal: vp_goal,
            config: self.config.clone(),
            players,
            provinces,
            units,
            unit_definitions,
            armies,
            production,
            constructions,
            missiles,
            salvos,
            radar_contacts,
            alliances: self.alliances.clone(),
            alliance_proposals,
        }
    }

    /// Cobertura de radar de `viewer` nos três domínios, numa única busca pelo grafo.
    /// - `RadarStation`: cobre Terra, Mar e Ar (`config.radar_station_range_km`).
    /// - `Aircraft` (em voo/missão): cobre Terra, Mar e Ar.
    /// - `Navy`: cobre Mar e Ar.
    /// - `AntiAir`: radar de longa distância dedicado a Ar.
    pub fn radar_coverage_for(&self, viewer: PlayerId) -> RadarCoverage {
        self.radar_coverage(viewer, true)
    }

    fn radar_coverage(&self, viewer: PlayerId, include_aircraft: bool) -> RadarCoverage {
        let mut friendly = self.allies_of(viewer);
        friendly.insert(viewer);
        let max_id = self.provinces.keys().next_back().copied().unwrap_or(0) as usize;
        // Alcance restante por província e domínio; `None` = ainda não alcançada.
        let mut best: Vec<[Option<u32>; RADAR_DOMAINS]> = vec![[None; RADAR_DOMAINS]; max_id + 1];
        let mut queue: VecDeque<ProvinceId> = VecDeque::new();
        let offer = |best: &mut Vec<[Option<u32>; RADAR_DOMAINS]>,
                     queue: &mut VecDeque<ProvinceId>,
                     pid: ProvinceId,
                     domain: usize,
                     remaining: u32| {
            let Some(slot) = best.get_mut(pid as usize) else {
                return;
            };
            if slot[domain].is_none_or(|current| current < remaining) {
                slot[domain] = Some(remaining);
                queue.push_back(pid);
            }
        };

        let station_range = self.config.radar_station_range_km;
        for p in self.provinces.values() {
            if p.owner.is_some_and(|o| friendly.contains(&o))
                && p.has_operational_building(BuildingKind::RadarStation)
            {
                for domain in 0..RADAR_DOMAINS {
                    offer(&mut best, &mut queue, p.id, domain, station_range);
                }
            }
        }
        let active_air_units: BTreeSet<UnitId> = self
            .armies
            .values()
            .filter(|army| army.air_mission.is_some() || army.movement.is_some())
            .flat_map(|army| army.units.iter().copied())
            .collect();
        for u in self.units.values() {
            if u.hp <= 0 || !friendly.contains(&u.owner) {
                continue;
            }
            let domains: &[usize] = match u.kind {
                UnitKind::Aircraft if include_aircraft && active_air_units.contains(&u.id) => {
                    &[0, 1, 2]
                }
                UnitKind::Navy => &[1, 2],
                UnitKind::AntiAir => &[2],
                _ => continue,
            };
            // Mesmo bônus de tecnologia (ex.: Radar Network) que o cliente soma ao anel.
            let range_km = self
                .stats_for_unit(u)
                .effective_radar_range_km()
                .saturating_add(
                    u32::from(self.tech_vision_bonus(u.owner, u.kind))
                        .saturating_mul(VISION_KM_PER_LEVEL),
                );
            for (anchor, distance_to_anchor) in
                force_position_anchors(&self.provinces, u.location, u.movement.as_ref())
            {
                if distance_to_anchor > range_km {
                    continue;
                }
                for &domain in domains {
                    offer(
                        &mut best,
                        &mut queue,
                        anchor,
                        domain,
                        range_km - distance_to_anchor,
                    );
                }
            }
        }

        while let Some(cur) = queue.pop_front() {
            let Some(p) = self.provinces.get(&cur) else {
                continue;
            };
            let here = best[cur as usize];
            for nb in &p.neighbors {
                for (domain, remaining) in here.iter().enumerate() {
                    let Some(remaining) = *remaining else {
                        continue;
                    };
                    if nb.km <= remaining {
                        offer(&mut best, &mut queue, nb.id, domain, remaining - nb.km);
                    }
                }
            }
        }

        let mut coverage = RadarCoverage::default();
        for (pid, slot) in best.iter().enumerate() {
            let pid = pid as ProvinceId;
            if slot[0].is_some() {
                coverage.ground.insert(pid);
            }
            if slot[1].is_some() {
                coverage.naval.insert(pid);
            }
            if slot[2].is_some() {
                coverage.air.insert(pid);
            }
        }
        coverage
    }

    /// Províncias cobertas por sensores de radar para uma assinatura específica.
    pub fn radar_provinces_for_signature(
        &self,
        viewer: PlayerId,
        signature: DetectionSignature,
    ) -> BTreeSet<ProvinceId> {
        self.radar_coverage_for(viewer)
            .for_signature(signature)
            .cloned()
            .unwrap_or_default()
    }

    /// Províncias cobertas por sensores de radar (união de todos os domínios).
    pub fn radar_provinces_for(&self, viewer: PlayerId) -> BTreeSet<ProvinceId> {
        let coverage = self.radar_coverage_for(viewer);
        let mut covered = coverage.ground;
        covered.extend(coverage.naval);
        covered.extend(coverage.air);
        covered
    }
}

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
        assert!(!v1_recon.units.contains_key(&1));
    }

    #[test]
    fn unidade_inimiga_aparece_dentro_do_alcance_visual_amigo() {
        let mut s = GameState::demo();
        for province in s.provinces.values_mut() {
            for neighbor in &mut province.neighbors {
                if matches!((province.id, neighbor.id), (2, 3) | (3, 2)) {
                    neighbor.km = 200;
                }
            }
        }
        let friendly = s.spawn_army_for_unit(Unit {
            id: 101,
            owner: 1,
            kind: UnitKind::AntiAir,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        });
        let enemy = s.spawn_army_for_unit(Unit {
            id: 102,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 3,
            movement: None,
            supplied: true,
        });

        let view = s.visible_for(1);
        assert!(view.armies.contains_key(&friendly));
        assert!(view.armies.contains_key(&enemy));
        assert!(view.units.contains_key(&102));
    }

    #[test]
    fn infantaria_nao_revela_inimigo_alem_do_seu_alcance_em_km() {
        let mut s = GameState::demo();
        s.spawn_army_for_unit(Unit {
            id: 103,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let distant_enemy = s.spawn_army_for_unit(Unit {
            id: 104,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 3,
            movement: None,
            supplied: true,
        });

        assert!(!s.visible_for(1).armies.contains_key(&distant_enemy));
    }

    #[test]
    fn invasor_so_revela_defensor_quando_entra_no_raio_visual() {
        let mut s = GameState::demo();
        for province in s.provinces.values_mut() {
            for neighbor in &mut province.neighbors {
                if matches!((province.id, neighbor.id), (1, 2) | (2, 1)) {
                    neighbor.km = 400;
                }
            }
        }
        let friendly = s.spawn_army_for_unit(Unit {
            id: 105,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let enemy = s.spawn_army_for_unit(Unit {
            id: 106,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });
        let far = Movement::new(VecDeque::from([2]), 400, false);
        s.armies.get_mut(&friendly).unwrap().movement = Some(far.clone());
        s.units.get_mut(&105).unwrap().movement = Some(far);
        assert!(!s.visible_for(1).armies.contains_key(&enemy));

        s.armies
            .get_mut(&friendly)
            .unwrap()
            .movement
            .as_mut()
            .unwrap()
            .ticks_left = 100;
        s.units
            .get_mut(&105)
            .unwrap()
            .movement
            .as_mut()
            .unwrap()
            .ticks_left = 100;
        assert!(s.visible_for(1).armies.contains_key(&enemy));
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

        // Unidade inimiga numa província alcançada pela visão direta da tropa de J1.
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

        // A província pode ser conhecida sem que a tropa distante seja identificada.
        assert!(!v1.armies.contains_key(&border_army));

        // Exército próprio de J1 recebe rota completa [2, 3, 4] e ticks_total.
        let own_mv = v1.armies[&own_army].movement.as_ref().unwrap();
        assert_eq!(
            own_mv.path.iter().copied().collect::<Vec<_>>(),
            vec![2, 3, 4]
        );
        assert!(own_mv.ticks_total >= 1);
    }

    #[test]
    fn inimigo_so_aparece_ao_entrar_em_territorio_amigo() {
        let mut s = GameState::demo();
        let enemy = s.spawn_army_for_unit(Unit {
            id: 20,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });

        assert!(!s.visible_for(1).armies.contains_key(&enemy));

        s.armies.get_mut(&enemy).unwrap().location = 1;
        s.units.get_mut(&20).unwrap().location = 1;

        assert!(s.visible_for(1).armies.contains_key(&enemy));
        assert!(s.visible_for(1).units.contains_key(&20));
    }

    #[test]
    fn radar_de_aeronave_em_voo_acompanha_posicao_no_trecho() {
        let mut s = GameState::demo();
        let stats = s.config.units.get_mut(&UnitKind::Aircraft).unwrap();
        stats.radar_range_km = 150;
        stats.vision_range = 0;
        let aircraft = s.spawn_army_for_unit(Unit {
            id: 10_010,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        let movement = Movement {
            path: VecDeque::from([2]),
            ticks_left: 25,
            ticks_total: 100,
            retreating: false,
            stop: None,
            direct_km: None,
        };
        s.armies.get_mut(&aircraft).unwrap().movement = Some(movement.clone());
        s.units.get_mut(&10_010).unwrap().movement = Some(movement);

        let covered = s.radar_provinces_for(1);
        assert!(covered.contains(&2));
        assert!(!covered.contains(&3));
    }

    fn aircraft_flying_from_1_to_2(s: &mut GameState, radar_km: u32) {
        let stats = s.config.units.get_mut(&UnitKind::Aircraft).unwrap();
        stats.radar_range_km = radar_km;
        stats.vision_range = 0;
        let aircraft = s.spawn_army_for_unit(Unit {
            id: 10_020,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });
        // 75% do trecho de 400 km: a aeronave está a 100 km da província 2.
        let movement = Movement {
            path: VecDeque::from([2]),
            ticks_left: 25,
            ticks_total: 100,
            retreating: false,
            stop: None,
            direct_km: None,
        };
        s.armies.get_mut(&aircraft).unwrap().movement = Some(movement.clone());
        s.units.get_mut(&10_020).unwrap().movement = Some(movement);
    }

    #[test]
    fn bonus_de_tecnologia_amplia_cobertura_de_radar_da_aeronave() {
        let mut s = GameState::demo();
        aircraft_flying_from_1_to_2(&mut s, 450);
        let air = DetectionSignature::AirRadar;
        assert!(!s.radar_provinces_for_signature(1, air).contains(&3));

        s.players
            .get_mut(&1)
            .unwrap()
            .researched_techs
            .insert("radar_network".into());

        // 450 + 112 (Rede de Radar) - 100 até a província 2 = 462 km >= 400 até a 3.
        assert!(s.radar_provinces_for_signature(1, air).contains(&3));
    }

    #[test]
    fn visao_envia_cobertura_real_de_radar_por_dominio() {
        let mut s = GameState::demo();
        s.spawn_army_for_unit(Unit {
            id: 10_030,
            owner: 1,
            kind: UnitKind::AntiAir,
            hp: 100,
            location: 1,
            movement: None,
            supplied: true,
        });

        let view = s.visible_for(1);

        // Antiaérea só cobre o domínio aéreo, e só até seus 224 km.
        assert_eq!(view.provinces[&1].radar, RADAR_COVERAGE_AIR);
        assert_eq!(view.provinces[&2].radar, 0);

        aircraft_flying_from_1_to_2(&mut s, 450);
        let view = s.visible_for(1);
        assert_eq!(
            view.provinces[&2].radar,
            RADAR_COVERAGE_GROUND | RADAR_COVERAGE_NAVAL | RADAR_COVERAGE_AIR
        );
        assert_eq!(view.provinces[&3].radar, 0);
    }

    #[test]
    fn invasor_aparece_ao_cruzar_fronteira_antes_do_ponto_de_conquista() {
        let mut s = GameState::demo();
        let enemy = s.spawn_army_for_unit(Unit {
            id: 21,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });
        let mut path = VecDeque::new();
        path.push_back(1);
        let before_border = Movement::new(path, 10, false);
        s.armies.get_mut(&enemy).unwrap().movement = Some(before_border.clone());
        s.units.get_mut(&21).unwrap().movement = Some(before_border);

        assert!(!s.visible_for(1).armies.contains_key(&enemy));

        s.armies
            .get_mut(&enemy)
            .unwrap()
            .movement
            .as_mut()
            .unwrap()
            .ticks_left = 5;
        s.units
            .get_mut(&21)
            .unwrap()
            .movement
            .as_mut()
            .unwrap()
            .ticks_left = 5;

        let after_crossing = s.visible_for(1);
        assert!(after_crossing.armies.contains_key(&enemy));
        assert!(after_crossing.units.contains_key(&21));
        assert_eq!(after_crossing.armies[&enemy].location, 2);
    }

    #[test]
    fn inimigo_em_combate_aparece_mesmo_fora_do_territorio_amigo() {
        let mut s = GameState::demo();
        let friendly = s.spawn_army_for_unit(Unit {
            id: 31,
            owner: 1,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        });
        let enemy = s.spawn_army_for_unit(Unit {
            id: 32,
            owner: 2,
            kind: UnitKind::Infantry,
            hp: 100,
            location: 2,
            movement: None,
            supplied: true,
        });

        let view = s.visible_for(1);
        assert!(view.armies.contains_key(&friendly));
        assert!(view.armies.contains_key(&enemy));
        assert!(view.units.contains_key(&31));
        assert!(view.units.contains_key(&32));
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

    #[test]
    fn unidade_furtiva_oculta_no_radar_e_visao_ate_aa_local() {
        let mut s = GameState::demo();
        let mut stealth_stats = s.config.unit(UnitKind::Aircraft).clone();
        stealth_stats.stealth = true;
        s.config.unit_definitions.insert(
            "b2".into(),
            crate::config::UnitDefinition {
                id: "b2".into(),
                name: "B-2 Spirit".into(),
                kind: UnitKind::Aircraft,
                stats: stealth_stats,
            },
        );
        // RadarStation na província 1 do jogador 1.
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::RadarStation,
            BuildingInstance {
                kind: BuildingKind::RadarStation,
                hp: 100,
                max_hp: 100,
            },
        );
        // B-2 do jogador 2 em voo sobre a província 1 do jogador 1.
        let mv = Movement {
            path: VecDeque::from([2]),
            ticks_left: 5,
            ticks_total: 10,
            retreating: false,
            stop: None,
            direct_km: None,
        };
        s.units.insert(
            99,
            Unit {
                id: 99,
                owner: 2,
                kind: UnitKind::Aircraft,
                hp: 180,
                location: 1,
                movement: Some(mv.clone()),
                supplied: true,
            },
        );
        s.unit_definitions.insert(99, "b2".into());
        s.armies.insert(
            99,
            Army {
                id: 99,
                owner: 2,
                location: 1,
                units: vec![99],
                movement: Some(mv),
                paused: false,
                stance: ArmyStance::Normal,
                attack_target: None,
                air_mission: None,
                home_base: Some(4),
                repeat_air_strike_target: None,
                repeat_air_patrol_point: None,
                patrol_waypoints: Default::default(),
                refuel_ticks_left: 0,
                aa_cooldown: 0,
                ranged_cooldown_ticks: 0,
                bombard_target: None,
                previous_location: None,
                supplied: true,
                amphibious: Default::default(),
                embark_canceling: false,
                keep_separate: false,
            },
        );

        // Jogador 1 não vê o B-2 nem no mapa nem em radar_contacts.
        let v1 = s.visible_for(1);
        assert!(!v1.units.contains_key(&99));
        assert!(!v1.armies.contains_key(&99));
        assert!(v1.radar_contacts.is_empty());

        // Jogador 2 (dono) sempre vê seu próprio B-2.
        let v2 = s.visible_for(2);
        assert!(v2.units.contains_key(&99));
        assert!(v2.armies.contains_key(&99));

        // AntiAir do jogador 1 na mesma província 1 detecta a curtíssima distância.
        s.units.insert(
            100,
            Unit {
                id: 100,
                owner: 1,
                kind: UnitKind::AntiAir,
                hp: 110,
                location: 1,
                movement: None,
                supplied: true,
            },
        );
        let v1_aa = s.visible_for(1);
        assert!(v1_aa.units.contains_key(&99));
        assert!(v1_aa.armies.contains_key(&99));
    }

    #[test]
    fn radar_station_detecta_blip_anonimo_sem_revelar_composicao_estilo_con() {
        let mut s = GameState::demo();
        // RadarStation na província 1 do jogador 1 (alcance padrão 450 km).
        s.provinces.get_mut(&1).unwrap().buildings.insert(
            BuildingKind::RadarStation,
            BuildingInstance {
                kind: BuildingKind::RadarStation,
                hp: 100,
                max_hp: 100,
            },
        );
        // Tanque inimigo na província 2 (300 km de distância: dentro do radar 450 km, fora da visão direta).
        let enemy = s.spawn_army_for_unit(Unit {
            id: 77,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });

        let v1 = s.visible_for(1);
        // Estilo Conflict of Nations: NÃO revela composição/HP do exército, apenas blip anônimo Ground!
        assert!(!v1.armies.contains_key(&enemy));
        assert!(!v1.units.contains_key(&77));
        assert!(v1.radar_contacts.contains(&RadarContact {
            province: 2,
            signature: DetectionSignature::GroundRadar,
            air_only: false,
            next_province: None,
            progress_milli: None,
        }));
    }

    #[test]
    fn aeronave_em_voo_mostra_blip_no_radar_e_so_identifica_na_visao_curta() {
        let mut s = GameState::demo();
        // Aeronave do jogador 1 em patrulha na província 1 (visão visual 224 km, radar 900 km).
        let air_id = s.spawn_army_for_unit(Unit {
            id: 88,
            owner: 1,
            kind: UnitKind::Aircraft,
            hp: 120,
            location: 1,
            movement: None,
            supplied: true,
        });
        s.armies.get_mut(&air_id).unwrap().air_mission = Some(AirMission {
            kind: AirMissionKind::Patrol,
            target: 1,
            home_base: 1,
            returning: false,
            point: None,
            sortie: None,
            leg_origin: None,
            patrol_fuel_ticks: 20,
            intercept_cooldown_ticks: 0,
        });
        // Tanque inimigo na província 2 (300 km: fora da visão visual de 224 km, dentro do radar aéreo de 900 km).
        let enemy = s.spawn_army_for_unit(Unit {
            id: 89,
            owner: 2,
            kind: UnitKind::Tank,
            hp: 200,
            location: 2,
            movement: None,
            supplied: true,
        });

        let v1 = s.visible_for(1);
        assert!(!v1.armies.contains_key(&enemy));
        assert!(!v1.units.contains_key(&89));
        assert!(v1.radar_contacts.contains(&RadarContact {
            province: 2,
            signature: DetectionSignature::GroundRadar,
            air_only: false,
            next_province: None,
            progress_milli: None,
        }));

        s.config.air_centers = BTreeMap::from([(1, [0, 0]), (2, [1_000_000, 0])]);
        let view = s.visible_for(1);
        assert!(!view.units.contains_key(&89));
        assert!(!view.armies.contains_key(&enemy));
        assert!(view
            .radar_contacts
            .iter()
            .any(|contact| contact.air_only && contact.province == 2));

        // Uma patrulha que tem a província como localização não está em combate terrestre.
        s.units.get_mut(&88).unwrap().location = 2;
        s.armies.get_mut(&air_id).unwrap().location = 2;
        let view = s.visible_for(1);
        assert!(!view.units.contains_key(&89));
        assert!(!view.armies.contains_key(&enemy));
        assert!(view.radar_contacts.iter().any(|contact| contact.air_only));

        s.config.air_centers.insert(2, [20_000_000, 0]);
        let view = s.visible_for(1);
        assert!(!view.units.contains_key(&89));
        assert!(view.radar_contacts.is_empty());

        s.config.air_centers.insert(2, [1_000_000, 0]);
        s.config
            .units
            .get_mut(&UnitKind::Aircraft)
            .unwrap()
            .low_flight = true;
        let view = s.visible_for(1);
        assert!(view.units.contains_key(&89));
        assert!(view.armies.contains_key(&enemy));
    }
}

pub(crate) fn radar_position(
    centers: &BTreeMap<ProvinceId, [i32; 2]>,
    location: ProvinceId,
    movement: Option<&Movement>,
) -> Option<[i32; 2]> {
    let from = *centers.get(&location)?;
    let Some(movement) = movement else {
        return Some(from);
    };
    let Some(to) = movement.path.front().and_then(|id| centers.get(id)) else {
        return Some(from);
    };
    let total = movement.ticks_total.max(1);
    let fraction = f64::from(total.saturating_sub(movement.ticks_left)) / f64::from(total);
    Some(crate::commands::interpolate_air_point(from, *to, fraction))
}
