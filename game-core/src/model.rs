use crate::config::GameConfig;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub type ProvinceId = u32;
pub type PlayerId = u32;
pub type UnitId = u64;
pub type ArmyId = u64;

fn default_true() -> bool {
    true
}

fn default_one_u32() -> u32 {
    1
}

fn default_one_u64() -> u64 {
    1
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
    Tank,
    Artillery,
    Aircraft,
    Navy,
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
}

/// Ligação entre duas províncias vizinhas, com distância em km entre centroides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Neighbor {
    pub id: ProvinceId,
    pub km: u32,
    #[serde(default)]
    pub sea: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Province {
    pub id: ProvinceId,
    pub name: String,
    pub owner: Option<PlayerId>,
    #[serde(default)]
    pub terrain: Terrain,
    pub neighbors: Vec<Neighbor>,
    pub income: Resources,
}

impl Province {
    pub fn neighbor(&self, id: ProvinceId) -> Option<&Neighbor> {
        self.neighbors.iter().find(|n| n.id == id)
    }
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
}

impl Movement {
    pub fn new(path: VecDeque<ProvinceId>, ticks: u32, retreating: bool) -> Self {
        let t = ticks.max(1);
        Self {
            path,
            ticks_left: t,
            ticks_total: t,
            retreating,
        }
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
    #[serde(default = "default_true")]
    pub supplied: bool,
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
    pub ticks_left: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub id: PlayerId,
    pub name: String,
    pub resources: Resources,
    #[serde(default)]
    pub core_provinces: BTreeSet<ProvinceId>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameState {
    pub tick: u64,
    pub provinces: BTreeMap<ProvinceId, Province>,
    pub players: BTreeMap<PlayerId, Player>,
    pub units: BTreeMap<UnitId, Unit>,
    #[serde(default)]
    pub armies: BTreeMap<ArmyId, Army>,
    pub production: Vec<ProductionOrder>,
    pub next_unit_id: UnitId,
    #[serde(default = "default_one_u64")]
    pub next_army_id: ArmyId,
    #[serde(default)]
    pub config: GameConfig,
    #[serde(default)]
    pub finished: bool,
    #[serde(default)]
    pub winner: Option<PlayerId>,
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
                supplied,
            },
        );
        aid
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
        let mk = |id: u32, name: &str, owner: Option<u32>, n: Vec<Neighbor>| Province {
            id,
            name: name.to_string(),
            owner,
            terrain: Terrain::Plains,
            neighbors: n,
            income,
        };
        let mut s = GameState::default();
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
                        oil: 100,
                    },
                    core_provinces: BTreeSet::from([core]),
                },
            );
        }
        s.next_unit_id = 1;
        s.next_army_id = 1;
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
}

#[derive(Debug, Clone, Deserialize)]
pub struct Scenario {
    pub players: Vec<ScenarioPlayer>,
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
            ..GameState::default()
        };
        for wp in &world.provinces {
            s.provinces.insert(
                wp.id,
                Province {
                    id: wp.id,
                    name: wp.name.clone(),
                    owner: None,
                    terrain: wp.terrain,
                    neighbors: wp.neighbors.clone(),
                    income: wp.income,
                },
            );
        }
        for sp in &scenario.players {
            let mut cores = BTreeSet::new();
            for code in &sp.provinces {
                let matches: Vec<ProvinceId> = world
                    .provinces
                    .iter()
                    .filter(|p| &p.iso == code || &p.country == code)
                    .map(|p| p.id)
                    .collect();
                if matches.is_empty() {
                    return Err(format!("'{code}' não existe no mapa"));
                }
                for id in matches {
                    let prov = s
                        .provinces
                        .get_mut(&id)
                        .ok_or_else(|| format!("província {id} ausente"))?;
                    if prov.owner.is_some() {
                        return Err(format!("'{code}' inclui província que já tem dono"));
                    }
                    prov.owner = Some(sp.id);
                    cores.insert(id);
                }
            }
            s.players.insert(
                sp.id,
                Player {
                    id: sp.id,
                    name: sp.name.clone(),
                    resources: Resources {
                        money: 1000,
                        metal: 100,
                        oil: 100,
                    },
                    core_provinces: cores,
                },
            );
        }
        s.next_unit_id = 1;
        s.next_army_id = 1;
        Ok(s)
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
                    neighbors: vec![nb(2, 300)],
                    income: inc,
                },
                WorldProvince {
                    id: 2,
                    name: "B".into(),
                    iso: "BBB".into(),
                    country: "BBB".into(),
                    terrain: Terrain::Plains,
                    neighbors: vec![nb(1, 300)],
                    income: inc,
                },
            ],
        }
    }

    #[test]
    fn cenario_atribui_donos() {
        let sc = Scenario {
            players: vec![ScenarioPlayer {
                id: 1,
                name: "J1".into(),
                provinces: vec!["AAA".into()],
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
                    neighbors: vec![nb(2, 200)],
                    income: inc,
                },
                WorldProvince {
                    id: 2,
                    name: "X-S".into(),
                    iso: "XX-S".into(),
                    country: "XXX".into(),
                    terrain: Terrain::Plains,
                    neighbors: vec![nb(1, 200)],
                    income: inc,
                },
            ],
        };
        let sc = Scenario {
            players: vec![ScenarioPlayer {
                id: 1,
                name: "J1".into(),
                provinces: vec!["XXX".into()],
            }],
        };
        let s = GameState::from_data(&w, &sc).unwrap();
        assert_eq!(s.provinces[&1].owner, Some(1));
        assert_eq!(s.provinces[&2].owner, Some(1));
    }

    #[test]
    fn cenario_com_pais_inexistente_da_erro() {
        let sc = Scenario {
            players: vec![ScenarioPlayer {
                id: 1,
                name: "J1".into(),
                provinces: vec!["ZZZ".into()],
            }],
        };
        assert!(GameState::from_data(&world(), &sc).is_err());
    }
}
