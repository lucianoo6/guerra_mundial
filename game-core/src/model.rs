use crate::config::GameConfig;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub type ProvinceId = u32;
pub type PlayerId = u32;
pub type UnitId = u64;
pub type ArmyId = u64;
pub type MissileId = u64;

fn default_true() -> bool {
    true
}

fn default_one_u32() -> u32 {
    1
}

fn default_one_u64() -> u64 {
    1
}

fn default_morale_100() -> u8 {
    100
}

fn default_missile_hp() -> i32 {
    50
}

/// Tipo de nó no grafo de navegação estratégica.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum NodeType {
    Land,
    Sea,
    Port,
}

/// Tipo de aresta entre dois nós vizinhos no grafo de navegação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EdgeType {
    Road,
    SeaLane,
    AmphibiousLink,
}

/// Domínio operacional de uma unidade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UnitDomain {
    Land,
    Naval,
    Air,
}

/// Classe de armadura usada na matriz de dano (`ArmorClass`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ArmorClass {
    Soft,
    Hard,
    Air,
    Helicopter,
    Naval,
    Submarine,
    Missile,
}

/// Assinatura de detecção para Fog of War (Visual vs. Radar vs. Sonar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DetectionSignature {
    VisualOnly,
    GroundRadar,
    AirRadar,
    NavalSonar,
}

/// Máquina de estados de embarque/desembarque anfíbio (FSM).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state")]
pub enum AmphibiousState {
    #[default]
    OnLand,
    Embarking {
        progress_ticks: u32,
        total_ticks: u32,
    },
    TransportShip,
    Disembarking {
        progress_ticks: u32,
        total_ticks: u32,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resources {
    pub money: i64,
    pub metal: i64,
    pub oil: i64,
}

impl Resources {
    pub fn add(&mut self, o: Resources) {
        self.money += o.money;
        self.metal += o.metal;
        self.oil += o.oil;
    }

    pub fn can_afford(&self, c: &Resources) -> bool {
        self.money >= c.money && self.metal >= c.metal && self.oil >= c.oil
    }

    pub fn sub(&mut self, c: &Resources) {
        self.money -= c.money;
        self.metal -= c.metal;
        self.oil -= c.oil;
    }

    /// Tenta descontar manutenção. Retorna `false` se algum recurso ficou zerado/insuficiente.
    pub fn sub_upkeep(&mut self, c: &Resources) -> bool {
        let ok = self.can_afford(c);
        self.money = (self.money - c.money).max(0);
        self.metal = (self.metal - c.metal).max(0);
        self.oil = (self.oil - c.oil).max(0);
        ok
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UnitKind {
    Infantry,
    Mechanized,
    Tank,
    Artillery,
    AntiAir,
    Aircraft,
    Navy,
}

impl UnitKind {
    pub fn domain(self) -> UnitDomain {
        match self {
            UnitKind::Navy => UnitDomain::Naval,
            UnitKind::Aircraft => UnitDomain::Air,
            _ => UnitDomain::Land,
        }
    }

    pub fn armor_class(self) -> ArmorClass {
        match self {
            UnitKind::Infantry | UnitKind::Artillery | UnitKind::AntiAir => ArmorClass::Soft,
            UnitKind::Mechanized | UnitKind::Tank => ArmorClass::Hard,
            UnitKind::Aircraft => ArmorClass::Air,
            UnitKind::Navy => ArmorClass::Naval,
        }
    }

    pub fn detection_signature(self) -> DetectionSignature {
        match self {
            UnitKind::Aircraft => DetectionSignature::AirRadar,
            UnitKind::Navy => DetectionSignature::NavalSonar,
            _ => DetectionSignature::GroundRadar,
        }
    }
}

/// Construções estratégicas erguidas em uma província (J5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BuildingKind {
    Barracks,
    Factory,
    Airbase,
    Port,
    SupplyDepot,
    Fortification,
    RadarStation,
}

/// Instância de uma construção existente em uma província (pode sofrer dano em combate).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildingInstance {
    pub kind: BuildingKind,
    pub hp: i32,
    pub max_hp: i32,
}

/// Postura tática de um exército (J4).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum ArmyStance {
    #[default]
    Normal,
    Fortified,
}

/// Tipo de missão aérea (J7 + CoN: Strike, Recon, Patrol, Ferry).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AirMissionKind {
    Strike,
    Recon,
    Patrol,
    Ferry,
    /// Decola contra um contato aéreo hostil: engaja em voo, persegue e orbita.
    Intercept,
}

impl AirMissionKind {
    /// Missões que permanecem em órbita sobre o alvo consumindo `patrol_fuel_ticks`.
    pub fn loiters(self) -> bool {
        matches!(self, AirMissionKind::Patrol | AirMissionKind::Intercept)
    }
}

/// Missão aérea ativa com retorno obrigatório à base de origem (J7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AirMission {
    pub kind: AirMissionKind,
    pub home_base: ProvinceId,
    pub target: ProvinceId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<[i32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sortie: Option<AirSortie>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leg_origin: Option<[i32; 2]>,
    #[serde(default)]
    pub returning: bool,
    /// Ticks restantes de combustível em patrulha aérea.
    #[serde(default)]
    pub patrol_fuel_ticks: u32,
    /// Ticks até a patrulha poder interceptar de novo (0 = pronta).
    #[serde(default)]
    pub intercept_cooldown_ticks: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AirSortie {
    pub launched_at: u64,
    pub ticks: u32,
    pub reserved_liters: i64,
}

/// Tipo de operação de espionagem (J8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SpyMission {
    Intel,
    Sabotage,
}

/// Relatório tático privado de inteligência/espionagem/interceptação (J8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntelReport {
    pub tick: u64,
    pub province: ProvinceId,
    pub category: String,
    pub success: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RangedImpact {
    pub impact_tick: u64,
    pub attacker: PlayerId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attacker_army: Option<ArmyId>,
    pub target_province: ProvinceId,
    pub damage: Vec<(UnitId, i32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual: Option<SalvoVisual>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalvoVisual {
    pub launch_tick: u64,
    pub impact_tick: u64,
    /// Extremidades do trecho e progresso em milésimos na hora do disparo.
    pub from: (ProvinceId, ProvinceId, u16),
    pub to: (ProvinceId, ProvinceId, u16),
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinates: Option<[[i32; 2]; 2]>,
}

/// Míssil tático convencional em voo (J8, interceptável por Antiaérea com HP próprio).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissileFlight {
    pub id: MissileId,
    pub owner: PlayerId,
    pub from: ProvinceId,
    pub target: ProvinceId,
    pub ticks_left: u32,
    #[serde(default = "default_one_u32")]
    pub ticks_total: u32,
    #[serde(default = "default_missile_hp")]
    pub hp: i32,
}

/// Bioma/terreno predominante de uma província (afeta defesa e velocidade terrestre).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum Terrain {
    #[default]
    Plains,
    Forest,
    Jungle,
    Desert,
    Mountain,
    Tundra,
    Sea,
}

/// Ligação entre duas províncias vizinhas, com distância em km entre centroides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Neighbor {
    pub id: ProvinceId,
    pub km: u32,
    #[serde(default)]
    pub sea: bool,
}

impl Neighbor {
    /// Ligações marítimas antigas entre terras devem passar pela malha de zonas do mar.
    pub fn uses_sea_without_zone(&self, from_is_sea: bool, to_is_sea: bool) -> bool {
        self.sea && !from_is_sea && !to_is_sea
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Province {
    pub id: ProvinceId,
    pub name: String,
    pub owner: Option<PlayerId>,
    #[serde(default)]
    pub terrain: Terrain,
    /// Marca províncias oceânicas/zonas marítimas (J7). Não podem ser capturadas.
    #[serde(default)]
    pub is_sea: bool,
    pub neighbors: Vec<Neighbor>,
    pub income: Resources,
    #[serde(default)]
    pub buildings: BTreeMap<BuildingKind, BuildingInstance>,
    /// Moral e estabilidade local da província (0..=100, J8).
    #[serde(default = "default_morale_100")]
    pub morale: u8,
    /// Ticks restantes de ocupação após conquista recente (J8).
    #[serde(default)]
    pub occupation_ticks: u32,
    /// Pontos de vitória desta província (E3: 0 para mar, 1 normal, 5 província-chave/capital).
    #[serde(default = "default_one_u32")]
    pub victory_points: u32,
    /// Indica província-chave estratégica (capital ou polo principal, E3).
    #[serde(default)]
    pub is_key_province: bool,
}

impl Province {
    pub fn neighbor(&self, id: ProvinceId) -> Option<&Neighbor> {
        self.neighbors.iter().find(|n| n.id == id)
    }

    pub fn has_operational_building(&self, kind: BuildingKind) -> bool {
        self.buildings.get(&kind).is_some_and(|b| {
            if b.hp <= 0 {
                return false;
            }
            // Regra de infraestrutura: Base Aérea e Porto ficam inoperantes abaixo de 40% de HP.
            if matches!(kind, BuildingKind::Airbase | BuildingKind::Port) && b.max_hp > 0 {
                b.hp * 100 >= b.max_hp * 40
            } else {
                true
            }
        })
    }

    pub fn node_type(&self, is_coastal: bool) -> NodeType {
        if self.is_sea {
            NodeType::Sea
        } else if is_coastal {
            NodeType::Port
        } else {
            NodeType::Land
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovementStop {
    pub from: ProvinceId,
    pub to: ProvinceId,
    pub progress_per_mille: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Movement {
    pub path: VecDeque<ProvinceId>,
    pub ticks_left: u32,
    /// Duração total (em ticks) da etapa atual, usada para interpolação suave no cliente.
    #[serde(default = "default_one_u32")]
    pub ticks_total: u32,
    #[serde(default)]
    pub retreating: bool,
    /// Ponto intermediário no qual a marcha deve pausar (0..=1000 do trecho).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<MovementStop>,
    /// Comprimento (km) do voo direto quando o destino não é vizinho da origem.
    /// Permite interpolar a posição de aeronaves fora da malha de vizinhos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_km: Option<u32>,
}

impl Movement {
    pub fn new(path: VecDeque<ProvinceId>, ticks: u32, retreating: bool) -> Self {
        let t = ticks.max(1);
        Self {
            path,
            ticks_left: t,
            ticks_total: t,
            retreating,
            stop: None,
            direct_km: None,
        }
    }

    /// Voo direto até `target` (aeronaves), com o comprimento real do trecho.
    pub fn direct(target: ProvinceId, ticks: u32, km: u32) -> Self {
        Self {
            direct_km: Some(km),
            ..Self::new(VecDeque::from([target]), ticks, false)
        }
    }

    /// Comprimento do trecho atual: aresta da malha ou, se não houver, o voo direto.
    pub fn leg_km(
        &self,
        provinces: &BTreeMap<ProvinceId, Province>,
        from: ProvinceId,
    ) -> Option<u32> {
        let next = *self.path.front()?;
        provinces
            .get(&from)
            .and_then(|province| province.neighbor(next))
            .map(|neighbor| neighbor.km)
            .or(self.direct_km)
    }
}

/// Exército: grupo de unidades que se desloca junto (na velocidade da mais lenta),
/// recebe ordens em conjunto e compartilha suprimento/combate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Army {
    pub id: ArmyId,
    pub owner: PlayerId,
    pub location: ProvinceId,
    pub units: Vec<UnitId>,
    pub movement: Option<Movement>,
    /// Última província ocupada, usada como único destino válido de retirada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_location: Option<ProvinceId>,
    #[serde(default = "default_true")]
    pub supplied: bool,
    #[serde(default)]
    pub stance: ArmyStance,
    #[serde(default)]
    pub paused: bool,
    /// Alvo de assalto explícito definido por `AttackProvince` (J4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack_target: Option<ProvinceId>,
    /// Base aérea de origem de um esquadrão aéreo (J7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_base: Option<ProvinceId>,
    /// Missão aérea ativa com retorno obrigatório (J7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub air_mission: Option<AirMission>,
    /// Alvo de ataque aéreo repetido após pouso e reabastecimento.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_air_strike_target: Option<ProvinceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_air_patrol_point: Option<[i32; 2]>,
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    pub patrol_waypoints: VecDeque<[i32; 2]>,
    /// Província costeira alvo de bombardeio naval contínuo (J7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bombard_target: Option<ProvinceId>,
    /// Estado de embarque/desembarque anfíbio (FSM).
    #[serde(default)]
    pub amphibious: AmphibiousState,
    /// Marca cancelamento em progresso durante `Embarking` (reverte `progress_ticks` até 0).
    #[serde(default)]
    pub embark_canceling: bool,
    /// Ticks restantes de reabastecimento em base aérea após missão.
    #[serde(default)]
    pub refuel_ticks_left: u32,
    /// Cooldown restante (ticks) para disparo passivo de defesa antiaérea (AA).
    #[serde(default)]
    pub aa_cooldown: u32,
    /// Recarga restante antes de uma nova salva de artilharia/navio.
    #[serde(default)]
    pub ranged_cooldown_ticks: u32,
    /// Impede que uma divisão manual seja automaticamente fundida novamente.
    #[serde(default)]
    pub keep_separate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    pub id: UnitId,
    pub owner: PlayerId,
    pub kind: UnitKind,
    pub hp: i32,
    pub location: ProvinceId,
    pub movement: Option<Movement>,
    #[serde(default = "default_true")]
    pub supplied: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductionOrder {
    pub owner: PlayerId,
    pub province: ProvinceId,
    pub kind: UnitKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition_id: Option<String>,
    pub ticks_left: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstructionOrder {
    pub owner: PlayerId,
    pub province: ProvinceId,
    pub kind: BuildingKind,
    pub ticks_left: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResearchOrder {
    pub tech_id: String,
    pub ticks_left: u32,
    #[serde(default = "default_one_u32")]
    pub ticks_total: u32,
}

fn default_pct_100() -> u16 {
    100
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceMultipliers {
    #[serde(default = "default_pct_100")]
    pub money_pct: u16,
    #[serde(default = "default_pct_100")]
    pub metal_pct: u16,
    #[serde(default = "default_pct_100")]
    pub oil_pct: u16,
}

impl Default for ResourceMultipliers {
    fn default() -> Self {
        Self {
            money_pct: 100,
            metal_pct: 100,
            oil_pct: 100,
        }
    }
}

fn default_true_bool() -> bool {
    true
}

fn default_pct_100_u8() -> u8 {
    100
}

/// Preferências de refino automático de petróleo bruto de uma nação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefiningSettings {
    /// Refino automático de Gasolina/Diesel (unidades terrestres e navais).
    #[serde(default = "default_true_bool")]
    pub auto_ground: bool,
    /// Refino automático de Querosene de Aviação — QAV (habilitável quando houver aviação/Base Aérea).
    #[serde(default)]
    pub auto_aviation: bool,
    /// Aproveitamento automático de Outros derivados — GLP, asfalto e petroquímicos em receita ($).
    #[serde(default)]
    pub auto_byproducts: bool,
    /// Percentual de intensidade de refino para Gasolina/Diesel (0..=100).
    #[serde(default = "default_pct_100_u8")]
    pub ground_rate_pct: u8,
    /// Percentual de intensidade de refino para Querosene de Aviação (0..=100).
    #[serde(default)]
    pub aviation_rate_pct: u8,
    /// Percentual de intensidade de aproveitamento de Outros derivados (0..=100).
    #[serde(default)]
    pub byproducts_rate_pct: u8,
}

impl Default for RefiningSettings {
    fn default() -> Self {
        Self {
            auto_ground: true,
            auto_aviation: false,
            auto_byproducts: false,
            ground_rate_pct: 100,
            aviation_rate_pct: 0,
            byproducts_rate_pct: 0,
        }
    }
}

/// Resumo das capacidades e taxas efetivas de refino de uma nação (enviado ao cliente).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefiningCapabilities {
    pub can_aviation: bool,
    pub can_byproducts: bool,
    pub liters_per_barrel: u32,
    pub ground_pct: u32,
    pub aviation_pct: u32,
    pub byproducts_pct: u32,
    pub byproduct_bonus_pct: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub id: PlayerId,
    pub name: String,
    pub resources: Resources,
    /// Estoque de Gasolina/Diesel refinados (em litros, consumido por terra e mar).
    #[serde(default)]
    pub fuel_ground: i64,
    /// Estoque de Querosene de Aviação (QAV, em litros, consumido por aeronaves).
    #[serde(default)]
    pub fuel_aviation: i64,
    /// Preferências de refino automático da nação.
    #[serde(default)]
    pub refining: RefiningSettings,
    #[serde(default)]
    pub core_provinces: BTreeSet<ProvinceId>,
    #[serde(default)]
    pub researched_techs: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_research: Option<ResearchOrder>,
    /// Velocidade de pesquisa da nação em percentual (100 = 1.00x; ex.: 117 = +17% mais rápido).
    #[serde(default = "default_pct_100")]
    pub research_speed_pct: u16,
    /// Províncias reveladas temporariamente por reconhecimento aéreo ou espionagem (tick limite).
    #[serde(default)]
    pub recon_reveals: BTreeMap<ProvinceId, u64>,
    /// Relatórios táticos recentes (espionagem, ataques aéreos, mísseis).
    #[serde(default)]
    pub intel_reports: Vec<IntelReport>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameState {
    pub tick: u64,
    pub provinces: BTreeMap<ProvinceId, Province>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub road_junctions: BTreeSet<ProvinceId>,
    pub players: BTreeMap<PlayerId, Player>,
    pub units: BTreeMap<UnitId, Unit>,
    #[serde(default)]
    pub unit_definitions: BTreeMap<UnitId, String>,
    #[serde(default)]
    pub armies: BTreeMap<ArmyId, Army>,
    pub production: Vec<ProductionOrder>,
    #[serde(default)]
    pub constructions: Vec<ConstructionOrder>,
    #[serde(default)]
    pub missiles: Vec<MissileFlight>,
    #[serde(default)]
    pub ranged_impacts: Vec<RangedImpact>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub recovery_blocked_until: BTreeMap<UnitId, u64>,
    pub next_unit_id: UnitId,
    #[serde(default = "default_one_u64")]
    pub next_army_id: ArmyId,
    #[serde(default = "default_one_u64")]
    pub next_missile_id: MissileId,
    #[serde(default)]
    pub config: GameConfig,
    #[serde(default)]
    pub finished: bool,
    #[serde(default)]
    pub winner: Option<PlayerId>,
    /// Meta fixa de Pontos de Vitória para encerrar a campanha (E3). Se `None`, usa `victory_control_percent`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub victory_points_target: Option<u32>,
    /// Pares canônicos `(min, max)` de jogadores aliados.
    #[serde(default)]
    pub alliances: BTreeSet<(PlayerId, PlayerId)>,
    /// Propostas pendentes direcionadas `(remetente, destinatario)`.
    #[serde(default)]
    pub alliance_proposals: BTreeSet<(PlayerId, PlayerId)>,
    /// Semente inicial do PRNG determinístico da partida.
    #[serde(default)]
    pub rng_seed: u64,
    /// Estado interno do PRNG determinístico (xorshift64*).
    #[serde(default)]
    pub rng_state: u64,
}

impl GameState {
    pub fn unit_definition_id(&self, unit_id: UnitId) -> Option<&str> {
        self.unit_definitions.get(&unit_id).map(String::as_str)
    }

    pub fn stats_for_unit(&self, unit: &Unit) -> &crate::config::UnitStats {
        self.config
            .definition_stats(self.unit_definition_id(unit.id), unit.kind)
    }

    pub fn army_of_unit(&self, unit: UnitId) -> Option<ArmyId> {
        self.armies
            .values()
            .find(|a| a.units.contains(&unit))
            .map(|a| a.id)
    }

    pub fn spawn_army_for_unit(&mut self, unit: Unit) -> ArmyId {
        let uid = unit.id;
        let owner = unit.owner;
        let location = unit.location;
        let supplied = unit.supplied;
        let is_air = unit.kind == UnitKind::Aircraft;
        self.units.insert(uid, unit);
        let aid = self.next_army_id.max(1);
        self.next_army_id = aid + 1;
        self.armies.insert(
            aid,
            Army {
                id: aid,
                owner,
                location,
                units: vec![uid],
                movement: None,
                previous_location: None,
                supplied,
                stance: ArmyStance::Normal,
                paused: false,
                attack_target: None,
                home_base: is_air.then_some(location),
                air_mission: None,
                repeat_air_strike_target: None,
                repeat_air_patrol_point: None,
                patrol_waypoints: Default::default(),
                bombard_target: None,
                amphibious: AmphibiousState::OnLand,
                embark_canceling: false,
                refuel_ticks_left: 0,
                aa_cooldown: 0,
                ranged_cooldown_ticks: 0,
                keep_separate: false,
            },
        );
        aid
    }

    /// Classifica a aresta `from -> to` como `Road`, `SeaLane` ou `AmphibiousLink`.
    pub fn edge_type(&self, from: ProvinceId, to: ProvinceId) -> Option<EdgeType> {
        let a = self.provinces.get(&from)?;
        let b = self.provinces.get(&to)?;
        if a.neighbor(to)?.uses_sea_without_zone(a.is_sea, b.is_sea) {
            return None;
        }
        Some(match (a.is_sea, b.is_sea) {
            (true, true) => EdgeType::SeaLane,
            (false, false) => EdgeType::Road,
            _ => EdgeType::AmphibiousLink,
        })
    }

    /// Retorna `true` se `pid` é uma província terrestre com acesso direto a alguma zona marítima.
    pub fn is_coastal(&self, pid: ProvinceId) -> bool {
        let Some(p) = self.provinces.get(&pid) else {
            return false;
        };
        if p.is_sea {
            return false;
        }
        p.neighbors
            .iter()
            .any(|nb| self.provinces.get(&nb.id).is_some_and(|np| np.is_sea))
    }

    /// Soma de Pontos de Vitória controlados por `player` (E3).
    pub fn player_victory_points(&self, player: PlayerId) -> u32 {
        self.provinces
            .values()
            .filter(|p| !p.is_sea && p.owner == Some(player))
            .map(|p| p.victory_points)
            .sum()
    }

    /// Total de Pontos de Vitória disponíveis no mapa (apenas províncias terrestres).
    pub fn total_victory_points(&self) -> u32 {
        self.provinces
            .values()
            .filter(|p| !p.is_sea)
            .map(|p| p.victory_points)
            .sum()
    }

    /// Estabilidade interna do jogador (média da moral das suas províncias terrestres, 0..=100).
    pub fn player_stability(&self, player: PlayerId) -> u8 {
        let mut sum: u64 = 0;
        let mut count: u64 = 0;
        for p in self.provinces.values() {
            if !p.is_sea && p.owner == Some(player) {
                sum += u64::from(p.morale);
                count += 1;
            }
        }
        sum.checked_div(count).unwrap_or(100).min(100) as u8
    }

    /// Adiciona um relatório tático privado ao histórico recente do jogador (máx. 12 entradas).
    pub fn push_intel_report(
        &mut self,
        player: PlayerId,
        province: ProvinceId,
        category: &str,
        success: bool,
        detail: String,
    ) {
        let tick = self.tick;
        if let Some(pl) = self.players.get_mut(&player) {
            pl.intel_reports.push(IntelReport {
                tick,
                province,
                category: category.to_string(),
                success,
                detail,
            });
            if pl.intel_reports.len() > 12 {
                let excess = pl.intel_reports.len() - 12;
                pl.intel_reports.drain(0..excess);
            }
        }
    }

    /// Calcula bônus percentual de ataque de pesquisas concluídas por `owner` para `kind`.
    pub fn tech_attack_bonus_percent(&self, owner: PlayerId, kind: UnitKind) -> u32 {
        let Some(pl) = self.players.get(&owner) else {
            return 0;
        };
        let mut bonus = 0u32;
        for tid in &pl.researched_techs {
            if let Some(td) = self.config.tech(tid) {
                for eff in &td.effects {
                    if let crate::config::TechEffect::UnitAttackBonus { kind: k, percent } = eff {
                        if *k == kind {
                            bonus += *percent;
                        }
                    }
                }
            }
        }
        bonus
    }

    /// Calcula bônus aditivo de defesa de pesquisas concluídas por `owner` para `kind`.
    pub fn tech_defense_bonus(&self, owner: PlayerId, kind: UnitKind) -> i32 {
        let Some(pl) = self.players.get(&owner) else {
            return 0;
        };
        let mut bonus = 0i32;
        for tid in &pl.researched_techs {
            if let Some(td) = self.config.tech(tid) {
                for eff in &td.effects {
                    if let crate::config::TechEffect::UnitDefenseBonus { kind: k, bonus: b } = eff {
                        if *k == kind {
                            bonus += *b;
                        }
                    }
                }
            }
        }
        bonus
    }

    /// Calcula bônus percentual de velocidade de pesquisas concluídas por `owner` para `kind`.
    pub fn tech_speed_bonus_percent(&self, owner: PlayerId, kind: UnitKind) -> u32 {
        let Some(pl) = self.players.get(&owner) else {
            return 0;
        };
        let mut bonus = 0u32;
        for tid in &pl.researched_techs {
            if let Some(td) = self.config.tech(tid) {
                for eff in &td.effects {
                    if let crate::config::TechEffect::UnitSpeedBonus { kind: k, percent } = eff {
                        if *k == kind {
                            bonus += *percent;
                        }
                    }
                }
            }
        }
        bonus
    }

    /// Calcula bônus de alcance de visão de pesquisas concluídas por `owner` para `kind`.
    pub fn tech_vision_bonus(&self, owner: PlayerId, kind: UnitKind) -> u8 {
        let Some(pl) = self.players.get(&owner) else {
            return 0;
        };
        let mut bonus = 0u8;
        for tid in &pl.researched_techs {
            if let Some(td) = self.config.tech(tid) {
                for eff in &td.effects {
                    if let crate::config::TechEffect::UnitVisionBonus { kind: k, bonus: b } = eff {
                        if *k == kind {
                            bonus = bonus.saturating_add(*b);
                        }
                    }
                }
            }
        }
        bonus
    }

    /// Retorna `(ground_bonus_pct, aviation_bonus_pct, byproduct_bonus_pct)` das pesquisas de refino.
    pub fn tech_refining_bonuses(&self, owner: PlayerId) -> (u32, u32, u32) {
        let Some(pl) = self.players.get(&owner) else {
            return (0, 0, 0);
        };
        let mut g = 0u32;
        let mut a = 0u32;
        let mut b = 0u32;
        for tid in &pl.researched_techs {
            if let Some(td) = self.config.tech(tid) {
                for eff in &td.effects {
                    if let crate::config::TechEffect::RefiningEfficiency {
                        ground_bonus_pct,
                        aviation_bonus_pct,
                        byproduct_bonus_pct,
                    } = eff
                    {
                        g = g.saturating_add(*ground_bonus_pct);
                        a = a.saturating_add(*aviation_bonus_pct);
                        b = b.saturating_add(*byproduct_bonus_pct);
                    }
                }
            }
        }
        (g, a, b)
    }

    /// Verdadeiro se a nação possui aviação ativa, na fila de produção ou Base Aérea operacional.
    pub fn player_has_aviation_use(&self, owner: PlayerId) -> bool {
        if self
            .units
            .values()
            .any(|u| u.owner == owner && u.hp > 0 && u.kind == UnitKind::Aircraft)
        {
            return true;
        }
        if self
            .production
            .iter()
            .any(|o| o.owner == owner && o.kind == UnitKind::Aircraft)
        {
            return true;
        }
        self.provinces
            .values()
            .any(|p| p.owner == Some(owner) && p.has_operational_building(BuildingKind::Airbase))
    }

    /// Verdadeiro se a nação possui infraestrutura industrial/logística para aproveitar derivados petroquímicos.
    pub fn player_has_byproduct_use(&self, owner: PlayerId) -> bool {
        if self.constructions.iter().any(|c| c.owner == owner) {
            return true;
        }
        self.provinces.values().any(|p| {
            p.owner == Some(owner)
                && (p.has_operational_building(BuildingKind::Factory)
                    || p.has_operational_building(BuildingKind::SupplyDepot))
        })
    }

    /// Calcula as taxas efetivas e permissões de refino da nação `owner`.
    pub fn refining_capabilities_for(&self, owner: PlayerId) -> RefiningCapabilities {
        let cfg = &self.config.refining;
        let (g_bonus, a_bonus, b_bonus) = self.tech_refining_bonuses(owner);
        let max_total = cfg.max_fuel_yield_pct.clamp(10, 100);
        let raw_g = cfg.ground_fuel_pct.saturating_add(g_bonus);
        let raw_a = cfg.aviation_fuel_pct.saturating_add(a_bonus);
        let (ground_pct, aviation_pct) = if raw_g.saturating_add(raw_a) > max_total {
            let capped_a = raw_a.min(max_total / 3);
            let capped_g = max_total.saturating_sub(capped_a);
            (capped_g, capped_a)
        } else {
            (raw_g, raw_a)
        };
        RefiningCapabilities {
            can_aviation: self.player_has_aviation_use(owner),
            can_byproducts: self.player_has_byproduct_use(owner),
            liters_per_barrel: cfg.liters_per_barrel.max(1),
            ground_pct,
            aviation_pct,
            byproducts_pct: cfg.byproducts_pct,
            byproduct_bonus_pct: b_bonus,
        }
    }

    fn seed_starting_buildings(prov: &mut Province, config: &GameConfig) {
        for kind in [BuildingKind::Barracks, BuildingKind::Factory] {
            let max_hp = config.building(kind).max_hp;
            prov.buildings.insert(
                kind,
                BuildingInstance {
                    kind,
                    hp: max_hp,
                    max_hp,
                },
            );
        }
    }
    pub fn with_seed(mut self, seed: u64) -> Self {
        self.rng_seed = seed;
        self.rng_state = if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        };
        self
    }

    /// Próximo número pseudoaleatório determinístico (sem depender de relógio/SO).
    pub fn next_rand_u64(&mut self) -> u64 {
        if self.rng_state == 0 {
            self.rng_state = if self.rng_seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                self.rng_seed
            };
        }
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    pub fn canonical_pair(a: PlayerId, b: PlayerId) -> (PlayerId, PlayerId) {
        if a <= b {
            (a, b)
        } else {
            (b, a)
        }
    }

    pub fn are_allied(&self, a: PlayerId, b: PlayerId) -> bool {
        a == b || self.alliances.contains(&Self::canonical_pair(a, b))
    }

    pub fn allies_of(&self, player: PlayerId) -> BTreeSet<PlayerId> {
        let mut set = BTreeSet::new();
        for &(a, b) in &self.alliances {
            if a == player {
                set.insert(b);
            } else if b == player {
                set.insert(a);
            }
        }
        set
    }
    /// Mapa de teste: 1 - 2 - 3 - 4 em linha (400 km entre cada par). Jogador 1 em 1, jogador 2 em 4.
    pub fn demo() -> Self {
        let income = Resources {
            money: 50,
            metal: 5,
            oil: 2,
        };
        let nb = |id: u32, km: u32| Neighbor { id, km, sea: false };
        let mut s = GameState::default();
        let mk = |id: u32, name: &str, owner: Option<u32>, n: Vec<Neighbor>| {
            let mut p = Province {
                id,
                name: name.to_string(),
                owner,
                terrain: Terrain::Plains,
                is_sea: false,
                neighbors: n,
                income,
                buildings: BTreeMap::new(),
                morale: 100,
                occupation_ticks: 0,
                victory_points: 1,
                is_key_province: false,
            };
            if owner.is_some() {
                GameState::seed_starting_buildings(&mut p, &s.config);
            }
            p
        };
        for p in [
            mk(1, "Norte", Some(1), vec![nb(2, 400)]),
            mk(2, "Planalto", None, vec![nb(1, 400), nb(3, 400)]),
            mk(3, "Vale", None, vec![nb(2, 400), nb(4, 400)]),
            mk(4, "Sul", Some(2), vec![nb(3, 400)]),
        ] {
            s.provinces.insert(p.id, p);
        }
        for (id, name, core) in [(1, "Jogador 1", 1), (2, "Jogador 2", 4)] {
            s.players.insert(
                id,
                Player {
                    id,
                    name: name.to_string(),
                    resources: Resources {
                        money: 1000,
                        metal: 100,
                        oil: 100_000,
                    },
                    fuel_ground: 72_000,
                    fuel_aviation: 25_000,
                    refining: RefiningSettings::default(),
                    core_provinces: BTreeSet::from([core]),
                    researched_techs: BTreeSet::new(),
                    active_research: None,
                    research_speed_pct: 100,
                    recon_reveals: BTreeMap::new(),
                    intel_reports: Vec::new(),
                },
            );
        }
        s.next_unit_id = 1;
        s.next_army_id = 1;
        s.next_missile_id = 1;
        s
    }
}

// ---------- Dados carregados de arquivos (data/world.json e data/scenario.json) ----------

#[derive(Debug, Clone, Deserialize)]
pub struct WorldProvince {
    pub id: ProvinceId,
    pub name: String,
    pub iso: String,
    /// País ao qual a província pertence (ADM0_A3). Igual a `iso` quando o país não é dividido.
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub terrain: Terrain,
    #[serde(default)]
    pub is_sea: bool,
    pub neighbors: Vec<Neighbor>,
    pub income: Resources,
}

#[derive(Debug, Clone, Deserialize)]
pub struct World {
    pub provinces: Vec<WorldProvince>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScenarioPlayer {
    pub id: PlayerId,
    pub name: String,
    /// Onde o jogador começa. Aceita código de província (ex.: "BR-SP") ou de país inteiro
    /// (ex.: "BRA", que dá todas as províncias daquele país).
    pub provinces: Vec<String>,
    /// ISO explícito da capital (província-chave de 5 VP e ponto de spawn das unidades iniciais).
    #[serde(default)]
    pub capital: Option<String>,
    /// Unidades iniciais criadas como exército na capital do jogador (E1).
    #[serde(default)]
    pub starting_units: Vec<UnitKind>,
    /// IDs de unidades do catálogo criadas na capital ao lado das unidades genéricas.
    #[serde(default)]
    pub starting_unit_models: Vec<String>,
    /// Velocidade de pesquisa da nação em percentual (100 = 1.00x).
    #[serde(default = "default_pct_100")]
    pub research_speed_pct: u16,
    /// Tecnologias iniciais já concluídas pela nação no início da campanha.
    #[serde(default)]
    pub starting_techs: Vec<String>,
    /// Multiplicadores percentuais aplicados à renda das províncias iniciais do país.
    #[serde(default)]
    pub resource_multipliers: Option<ResourceMultipliers>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Scenario {
    pub players: Vec<ScenarioPlayer>,
    /// Meta fixa de Pontos de Vitória da campanha (E3).
    #[serde(default)]
    pub victory_points_target: Option<u32>,
    /// Códigos adicionais de províncias-chave (opcional).
    #[serde(default)]
    pub key_provinces: Vec<String>,
}

impl GameState {
    pub fn from_data(world: &World, scenario: &Scenario) -> Result<Self, String> {
        Self::from_data_with_config(world, scenario, GameConfig::default())
    }

    pub fn from_data_with_config(
        world: &World,
        scenario: &Scenario,
        config: GameConfig,
    ) -> Result<Self, String> {
        let mut s = GameState {
            config,
            victory_points_target: scenario.victory_points_target,
            ..GameState::default()
        };
        s.next_unit_id = 1;
        s.next_army_id = 1;
        s.next_missile_id = 1;
        let key_vp = s.config.key_province_vp.max(1);
        for wp in &world.provinces {
            let is_sea = wp.is_sea || wp.terrain == Terrain::Sea;
            let is_junction = wp.country == "JCT";
            if is_junction {
                s.road_junctions.insert(wp.id);
            }
            let is_key = !is_sea && !is_junction && scenario.key_provinces.iter().any(|c| c == &wp.iso);
            s.provinces.insert(
                wp.id,
                Province {
                    id: wp.id,
                    name: wp.name.clone(),
                    owner: None,
                    terrain: if is_sea { Terrain::Sea } else { wp.terrain },
                    is_sea,
                    neighbors: wp.neighbors.clone(),
                    income: wp.income,
                    buildings: BTreeMap::new(),
                    morale: 100,
                    occupation_ticks: 0,
                    victory_points: if is_sea || is_junction {
                        0
                    } else if is_key {
                        key_vp
                    } else {
                        1
                    },
                    is_key_province: is_key,
                },
            );
        }
        for sp in &scenario.players {
            let mut cores = BTreeSet::new();
            let mut first_prov: Option<ProvinceId> = None;
            let mut explicit_cap: Option<ProvinceId> = None;
            for code in &sp.provinces {
                let matches: Vec<(ProvinceId, &str)> = world
                    .provinces
                    .iter()
                    .filter(|p| !p.is_sea && !s.road_junctions.contains(&p.id) && (&p.iso == code || &p.country == code))
                    .map(|p| (p.id, p.iso.as_str()))
                    .collect();
                if matches.is_empty() {
                    return Err(format!("'{code}' não existe no mapa"));
                }
                for (id, iso) in matches {
                    let prov = s
                        .provinces
                        .get_mut(&id)
                        .ok_or_else(|| format!("província {id} ausente"))?;
                    if prov.owner.is_some() {
                        return Err(format!("'{code}' inclui província que já tem dono"));
                    }
                    prov.owner = Some(sp.id);
                    if let Some(m) = sp.resource_multipliers {
                        let scale = |v: i64, pct: u16| -> i64 {
                            if v <= 0 {
                                0
                            } else {
                                ((v * i64::from(pct.clamp(25, 300)) + 50) / 100).max(1)
                            }
                        };
                        prov.income.money = scale(prov.income.money, m.money_pct);
                        prov.income.metal = scale(prov.income.metal, m.metal_pct);
                        prov.income.oil = scale(prov.income.oil, m.oil_pct);
                    }
                    Self::seed_starting_buildings(prov, &s.config);
                    if first_prov.is_none() {
                        first_prov = Some(id);
                    }
                    if sp.capital.as_deref() == Some(iso) {
                        explicit_cap = Some(id);
                    }
                    cores.insert(id);
                }
            }
            let capital = explicit_cap.or(first_prov);
            if let Some(cap_id) = capital {
                if let Some(prov) = s.provinces.get_mut(&cap_id) {
                    prov.is_key_province = true;
                    prov.victory_points = key_vp;
                }
            }
            let researched_techs: BTreeSet<String> = sp
                .starting_techs
                .iter()
                .filter(|id| s.config.tech(id).is_some())
                .cloned()
                .collect();
            let research_speed_pct = if sp.research_speed_pct == 0 {
                100
            } else {
                sp.research_speed_pct.clamp(50, 250)
            };
            s.players.insert(
                sp.id,
                Player {
                    id: sp.id,
                    name: sp.name.clone(),
                    resources: s.config.starting_resources,
                    fuel_ground: 72_000,
                    fuel_aviation: 25_000,
                    refining: RefiningSettings::default(),
                    core_provinces: cores,
                    researched_techs,
                    active_research: None,
                    research_speed_pct,
                    recon_reveals: BTreeMap::new(),
                    intel_reports: Vec::new(),
                },
            );
            let mut initial_units: Vec<(UnitKind, Option<&str>)> =
                sp.starting_units.iter().map(|&kind| (kind, None)).collect();
            for id in &sp.starting_unit_models {
                let definition = s.config.unit_definitions.get(id).ok_or_else(|| {
                    format!(
                        "{}: modelo inicial de tropa '{id}' não existe no catálogo",
                        sp.name
                    )
                })?;
                initial_units.push((definition.kind, Some(id.as_str())));
            }
            if let Some(cap) = capital.filter(|_| !initial_units.is_empty()) {
                let mut members_by_domain = BTreeMap::<UnitDomain, Vec<UnitId>>::new();
                for (kind, model) in initial_units {
                    let uid = s.next_unit_id;
                    s.next_unit_id += 1;
                    let hp = s.config.definition_stats(model, kind).max_hp;
                    s.units.insert(
                        uid,
                        Unit {
                            id: uid,
                            owner: sp.id,
                            kind,
                            hp,
                            location: cap,
                            movement: None,
                            supplied: true,
                        },
                    );
                    if let Some(model) = model {
                        s.unit_definitions.insert(uid, model.to_string());
                    }
                    members_by_domain
                        .entry(kind.domain())
                        .or_default()
                        .push(uid);
                }
                if members_by_domain.contains_key(&UnitDomain::Air) {
                    let max_hp = s.config.building(BuildingKind::Airbase).max_hp;
                    s.provinces
                        .get_mut(&cap)
                        .unwrap()
                        .buildings
                        .entry(BuildingKind::Airbase)
                        .or_insert(BuildingInstance {
                            kind: BuildingKind::Airbase,
                            hp: max_hp,
                            max_hp,
                        });
                }
                for (domain, units) in members_by_domain {
                    let aid = s.next_army_id.max(1);
                    s.next_army_id = aid + 1;
                    s.armies.insert(
                        aid,
                        Army {
                            id: aid,
                            owner: sp.id,
                            location: cap,
                            units,
                            movement: None,
                            previous_location: None,
                            supplied: true,
                            stance: ArmyStance::Normal,
                            paused: false,
                            attack_target: None,
                            home_base: (domain == UnitDomain::Air).then_some(cap),
                            air_mission: None,
                            repeat_air_strike_target: None,
                            repeat_air_patrol_point: None,
                            patrol_waypoints: Default::default(),
                            bombard_target: None,
                            amphibious: AmphibiousState::OnLand,
                            embark_canceling: false,
                            refuel_ticks_left: 0,
                            aa_cooldown: 0,
                            ranged_cooldown_ticks: 0,
                            keep_separate: false,
                        },
                    );
                }
            }
        }
        s.apply_single_province_head_start();
        Ok(s)
    }

    fn apply_single_province_head_start(&mut self) {
        let cycles = i64::from(self.config.single_province_head_start_hours) * 3600
            / i64::try_from(self.config.income_interval.max(1)).unwrap_or(i64::MAX);
        if cycles == 0 {
            return;
        }

        let (income, upkeep) = crate::engine::province_income_and_unit_upkeep(self);
        let net = |id| {
            let g = income.get(&id).copied().unwrap_or_default();
            let u = upkeep.get(&id).copied().unwrap_or_default();
            [g.money - u.money, g.metal - u.metal, g.oil - u.oil]
        };
        let mut reference = [Vec::new(), Vec::new(), Vec::new()];
        for player in self
            .players
            .values()
            .filter(|player| player.core_provinces.len() > 1)
        {
            for (values, rate) in reference.iter_mut().zip(net(player.id)) {
                values.push(rate);
            }
        }
        if reference[0].is_empty() {
            return;
        }

        let median = reference.map(|mut rates| {
            rates.sort_unstable();
            let mid = rates.len() / 2;
            (rates[(rates.len() - 1) / 2] + rates[mid]) / 2
        });
        for player in self
            .players
            .values_mut()
            .filter(|player| player.core_provinces.len() == 1)
        {
            let [money, metal, oil] = net(player.id);
            let bonus = |reference: i64, rate: i64| {
                reference.saturating_sub(rate).max(0).saturating_mul(cycles)
            };
            player.resources.add(Resources {
                money: bonus(median[0], money),
                metal: bonus(median[1], metal),
                oil: bonus(median[2], oil),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nb(id: ProvinceId, km: u32) -> Neighbor {
        Neighbor { id, km, sea: false }
    }

    fn world() -> World {
        let inc = Resources {
            money: 50,
            metal: 5,
            oil: 2,
        };
        World {
            provinces: vec![
                WorldProvince {
                    id: 1,
                    name: "A".into(),
                    iso: "AAA".into(),
                    country: "AAA".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![nb(2, 300)],
                    income: inc,
                },
                WorldProvince {
                    id: 2,
                    name: "B".into(),
                    iso: "BBB".into(),
                    country: "BBB".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![nb(1, 300)],
                    income: inc,
                },
            ],
        }
    }

    #[test]
    fn cenario_atribui_donos() {
        let sc = Scenario {
            victory_points_target: None,
            key_provinces: vec![],
            players: vec![ScenarioPlayer {
                id: 1,
                name: "J1".into(),
                provinces: vec!["AAA".into()],
                capital: None,
                starting_units: vec![],
                starting_unit_models: Vec::new(),
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            }],
        };
        let s = GameState::from_data(&world(), &sc).unwrap();
        assert_eq!(s.provinces[&1].owner, Some(1));
        assert_eq!(s.provinces[&2].owner, None);
        assert!(s.players[&1].core_provinces.contains(&1));
    }

    #[test]
    fn cenario_por_pais_da_todas_as_provincias_dele() {
        let inc = Resources {
            money: 50,
            metal: 5,
            oil: 2,
        };
        let w = World {
            provinces: vec![
                WorldProvince {
                    id: 1,
                    name: "X-N".into(),
                    iso: "XX-N".into(),
                    country: "XXX".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![nb(2, 200)],
                    income: inc,
                },
                WorldProvince {
                    id: 2,
                    name: "X-S".into(),
                    iso: "XX-S".into(),
                    country: "XXX".into(),
                    terrain: Terrain::Plains,
                    is_sea: false,
                    neighbors: vec![nb(1, 200)],
                    income: inc,
                },
            ],
        };
        let sc = Scenario {
            victory_points_target: None,
            key_provinces: vec![],
            players: vec![ScenarioPlayer {
                id: 1,
                name: "J1".into(),
                provinces: vec!["XXX".into()],
                capital: None,
                starting_units: vec![],
                starting_unit_models: Vec::new(),
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            }],
        };
        let s = GameState::from_data(&w, &sc).unwrap();
        assert_eq!(s.provinces[&1].owner, Some(1));
        assert_eq!(s.provinces[&2].owner, Some(1));

        let mut w = w;
        let mut small = w.provinces[0].clone();
        small.id = 3;
        small.iso = "YYY".into();
        small.country = "YYY".into();
        w.provinces.push(small);
        let mut sc = sc;
        let mut small_player = sc.players[0].clone();
        small_player.id = 2;
        small_player.provinces = vec!["YYY".into()];
        sc.players.push(small_player);
        let config = GameConfig {
            income_interval: 60,
            single_province_head_start_hours: 5,
            ..GameConfig::default()
        };
        let base_resources = config.starting_resources;
        let state = GameState::from_data_with_config(&w, &sc, config).unwrap();
        assert_eq!(state.players[&1].resources, base_resources);
        assert_eq!(
            state.players[&2].resources.money,
            base_resources.money + 50 * 300
        );
        assert_eq!(
            state.players[&2].resources.metal,
            base_resources.metal + 5 * 300
        );
        assert_eq!(
            state.players[&2].resources.oil,
            base_resources.oil + 2_000 * 300
        );
    }

    #[test]
    fn cenario_com_pais_inexistente_da_erro() {
        let sc = Scenario {
            victory_points_target: None,
            key_provinces: vec![],
            players: vec![ScenarioPlayer {
                id: 1,
                name: "J1".into(),
                provinces: vec!["ZZZ".into()],
                capital: None,
                starting_units: vec![],
                starting_unit_models: Vec::new(),
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            }],
        };
        assert!(GameState::from_data(&world(), &sc).is_err());
    }

    #[test]
    fn cenario_cria_modelo_inicial_com_estatisticas_do_catalogo() {
        let sc = Scenario {
            players: vec![ScenarioPlayer {
                id: 1,
                name: "Teste".into(),
                provinces: vec!["AAA".into()],
                capital: None,
                starting_units: vec![UnitKind::Infantry],
                starting_unit_models: vec!["archer".into()],
                research_speed_pct: 100,
                starting_techs: vec![],
                resource_multipliers: None,
            }],
            victory_points_target: None,
            key_provinces: vec![],
        };
        let mut config = GameConfig::default();
        let mut stats = config.unit(UnitKind::Artillery).clone();
        stats.max_hp = 137;
        config.unit_definitions.insert(
            "archer".into(),
            crate::config::UnitDefinition {
                id: "archer".into(),
                name: "Archer".into(),
                kind: UnitKind::Artillery,
                stats,
            },
        );
        let state = GameState::from_data_with_config(&world(), &sc, config).unwrap();
        let archer = state
            .units
            .values()
            .find(|unit| state.unit_definition_id(unit.id) == Some("archer"))
            .unwrap();
        assert_eq!(archer.kind, UnitKind::Artillery);
        assert_eq!(archer.hp, 137);
        assert_eq!(archer.location, 1);
        assert_eq!(state.units.len(), 2);
    }

    #[test]
    fn cenario_aplica_multiplicadores_recursos_techs_iniciais_e_velocidade_pesquisa() {
        let sc = Scenario {
            victory_points_target: None,
            key_provinces: vec![],
            players: vec![ScenarioPlayer {
                id: 1,
                name: "TechNation".into(),
                provinces: vec!["AAA".into()],
                capital: None,
                starting_units: vec![],
                starting_unit_models: Vec::new(),
                research_speed_pct: 125,
                starting_techs: vec!["field_logistics".into(), "inexistente".into()],
                resource_multipliers: Some(ResourceMultipliers {
                    money_pct: 140,
                    metal_pct: 150,
                    oil_pct: 200,
                }),
            }],
        };
        let mut s = GameState::from_data(&world(), &sc).unwrap();
        // Renda base de AAA em world() é (50, 5, 2) -> (70, 8, 4)
        assert_eq!(s.provinces[&1].income.money, 70);
        assert_eq!(s.provinces[&1].income.metal, 8);
        assert_eq!(s.provinces[&1].income.oil, 4);
        assert!(s.players[&1].researched_techs.contains("field_logistics"));
        assert!(!s.players[&1].researched_techs.contains("inexistente"));
        assert_eq!(s.players[&1].research_speed_pct, 125);

        s.players.get_mut(&1).unwrap().resources = Resources {
            money: 5000,
            metal: 5000,
            oil: 5000,
        };
        let base_ticks = s.config.tech("mechanized_doctrine").unwrap().research_ticks;
        crate::apply(
            &mut s,
            1,
            crate::Command::StartResearch {
                tech_id: "mechanized_doctrine".into(),
            },
        )
        .unwrap();
        let order = s.players[&1].active_research.as_ref().unwrap();
        assert_eq!(
            order.ticks_total,
            ((u64::from(base_ticks) * 100 + 62) / 125) as u32
        );
    }
}
