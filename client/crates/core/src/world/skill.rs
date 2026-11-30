//! Skill catalogue and learned-skill types of the world snapshot.

#[derive(Clone, PartialEq, Debug, Default)]
pub struct SkillEntry {
    pub skill_id: String,
    pub name: String,
    pub level: i64,
    pub cooldown: i64,
    pub exp: i64,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct SkillLevel {
    /// Exact source CHR for preloading the learned summon through entity_visuals.
    pub summon_chr: String,
    pub fight_point_cost: i64,
    pub req_level: i64,
    pub req_numen: i64,
    pub mana: i64,
    pub thew: i64,
    pub life: i64,
    pub dander: i64,
    pub numen: i64,
    pub req_item: String,
    pub cooldown: u16,
    pub duration: u16,
    pub cast_delay: u16,
    pub aoe_range: i64,
    pub max_distance: i64,
    pub projectile_speed: i64,
    pub is_ultimate: bool,
    pub req_skill: String,
    pub req_skill_level: i64,
    pub attack: [i64; 6],
    pub defend: [i64; 6],
    pub bonus_life: i64,
    pub bonus_thew: i64,
    pub bonus_mana: i64,
    pub bonus_accuracy: i64,
    pub bonus_dodge: i64,
    pub effects: Vec<(String, i64)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum SkillActivation {
    #[default]
    Unspecified = 0,
    Active = 1,
    Passive = 2,
    LifeOperation = 3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum SkillFunction {
    #[default]
    Unspecified = 0,
    Basic = 1,
    Enhance = 2,
    Recover = 3,
    Attack = 4,
    Rebound = 5,
    Immunity = 6,
    Lower = 7,
    Relive = 8,
    Turn = 9,
    Append = 10,
    Summon = 11,
    Catch = 12,
    Live = 13,
}

impl SkillFunction {
    pub fn is_offensive(self) -> bool {
        matches!(self, Self::Attack | Self::Lower | Self::Catch)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum SkillTarget {
    #[default]
    Unspecified = 0,
    SelfOrCasterArea = 1,
    Entity = 2,
    PointOrArea = 3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum SkillDelivery {
    #[default]
    Unspecified = 0,
    Owner = 1,
    SingleTrace = 2,
    MultiTrace = 3,
    SingleLock = 4,
    MeleeLockRegion = 5,
    FixedRegion = 6,
    OwnerRegionEightDirection = 7,
    SingleSectorRegionEightDirection = 8,
    RandomMultiVerticalFallRegion = 9,
    RandomMultiSlopeFallRegion = 10,
    DelayedRandomMultiRegion = 11,
    DelayedMultiLineRegion = 12,
    DelayedMultiSectorRegion = 13,
    DelayedPersistentWallRegion = 14,
    LockVerticalFall = 15,
    CircleFly = 16,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SkillAutomation {
    pub profession: String,
    pub school: String,
    pub req_profession: String,
    pub activation: SkillActivation,
    pub function: SkillFunction,
    pub target: SkillTarget,
    pub delivery: SkillDelivery,
    pub attack_range: i64,
    pub move_code: i64,
    pub target_range_x: u16,
    pub target_range_y: u16,
    pub lock_distance: u32,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct SkillDef {
    pub skill_id: String,
    pub name: String,
    pub page: i64,
    pub func: String,
    pub max_level: i64,
    pub unlock_req_level: i64,
    pub unlock_req_numen: i64,
    pub levels: Vec<SkillLevel>,
    pub automation: SkillAutomation,
    pub description: String,
    pub req_profession: String,
    pub wu_xing: String,
}
