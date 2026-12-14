use super::*;

/// Míssil tático convencional em voo (J8, interceptável por Antiaérea com HP próprio).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissileFlight {
    pub id: MissileId,
    pub owner: PlayerId,
    pub from: ProvinceId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch_position: Option<[i32; 2]>,
    pub target: ProvinceId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_army: Option<ArmyId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_position: Option<[i32; 2]>,
    pub ticks_left: u32,
    #[serde(default = "default_one_u32")]
    pub ticks_total: u32,
    #[serde(default = "default_missile_hp")]
    pub hp: i32,
}

impl MissileFlight {
    pub(crate) fn redact_guidance(&mut self) {
        self.launch_position = None;
        self.target_army = None;
        self.target_position = None;
    }
}
