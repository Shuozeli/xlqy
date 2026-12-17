/// Which 欧冶子 operation the window shows (equipment progression v2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EquipmentUpgradeMode {
    /// 升级装备: the next tier of the same line.
    #[default]
    Upgrade,
    /// 锻造神器: 仙器 → 神器 of the same template.
    ForgeArtifact,
}

impl EquipmentUpgradeMode {
    pub fn title(self) -> &'static str {
        match self {
            Self::Upgrade => crate::tr!("装备升级"),
            Self::ForgeArtifact => crate::tr!("锻造神器"),
        }
    }
}

/// Typed reject reasons, in the order the server checks them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EquipmentUpgradeReject {
    #[default]
    None,
    NotOpen,
    WrongClass,
    CraftSlotCount,
    NotUpgradable,
    GemShort,
    Stale,
    /// 升级所需金钱不足
    GoldShort,
    /// 升级所需元神不足
    NumenShort,
    /// 只有仙器装备和坐骑可以锻造成神器
    NotForgeable,
    /// 坐骑升级: 坐骑灵羽不足N个
    MaterialShort,
}

/// One compared value; attack/defense follow `KsItem::m_Attack[0..1]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipmentUpgradeStat {
    PhysicalAttack,
    MagicAttack,
    PhysicalDefense,
    MagicDefense,
    Accuracy,
    Dodge,
    Life,
    Thew,
    Mana,
    Durability,
    RequiredLevel,
}

impl EquipmentUpgradeStat {
    pub fn label(self) -> &'static str {
        match self {
            Self::PhysicalAttack => crate::tr!("物攻"),
            Self::MagicAttack => crate::tr!("法攻"),
            Self::PhysicalDefense => crate::tr!("物防"),
            Self::MagicDefense => crate::tr!("法防"),
            Self::Accuracy => crate::tr!("命中"),
            Self::Dodge => crate::tr!("躲避"),
            Self::Life => crate::tr!("生命"),
            Self::Thew => crate::tr!("体力"),
            Self::Mana => crate::tr!("法力"),
            Self::Durability => crate::tr!("耐久"),
            Self::RequiredLevel => crate::tr!("需求等级"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquipmentUpgradeItem {
    pub template_id: String,
    pub name: String,
    pub line_id: String,
    pub tier: u8,
    /// Source `m_Class` (3 仙器, 4 神器); 0 when the server did not say.
    pub item_class: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EquipmentUpgradeStatChange {
    pub stat: EquipmentUpgradeStat,
    pub before: i32,
    pub after: i32,
}

/// One 强化 step of the server's table; its index is the current star.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnhanceRow {
    pub gold_factor: i32,
    pub numen_factor: i32,
    pub gems: u16,
    pub success_percent: u8,
    /// Stars a failure really costs, without 强化灵符.
    pub failure_regress: u8,
}

/// The 强化 rules the server works with and today's 每日必成.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnhanceTable {
    pub rows: Vec<EnhanceRow>,
    /// 元神 = factor x level x class / this, rounded up.
    pub numen_divisor: i32,
    /// A failure never goes below this star; 0 = it may.
    pub no_setback_star: u8,
    /// 每日必成 counts for pieces below this star; 0 = there is none.
    pub sure_below_star: u8,
    /// Today's 每日必成 of this character is unused.
    pub sure_available: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquipmentUpgradePreview {
    pub reject: EquipmentUpgradeReject,
    /// Original wording of the reject reason; empty when upgradable.
    pub message: String,
    pub current: Option<EquipmentUpgradeItem>,
    pub target: Option<EquipmentUpgradeItem>,
    pub gem: String,
    pub gem_count: u16,
    /// Largest usable backpack stack (the source counts one stack only).
    pub gem_available: u16,
    pub stats: Vec<EquipmentUpgradeStatChange>,
    /// 炼化/强化 cost gap between the target and the current template.
    pub gold_cost: u64,
    pub gold_available: u64,
    pub numen_cost: i32,
    pub numen_available: i32,
    pub mode: EquipmentUpgradeMode,
    /// 坐骑升级's second material (坐骑灵羽); empty for other lines.
    pub material: String,
    pub material_count: u16,
    /// All usable backpack stacks of `material`.
    pub material_available: u16,
    /// The 强化 rules in force; absent from a server older than 2026-12-17.
    pub enhance: Option<EnhanceTable>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquipmentUpgradeResult {
    pub ok: bool,
    pub reject: EquipmentUpgradeReject,
    pub message: String,
    pub item: Option<EquipmentUpgradeItem>,
    pub gem: String,
    pub gem_count: u16,
    pub gold_spent: u64,
    pub numen_spent: i32,
    pub mode: EquipmentUpgradeMode,
}

/// One decoded server reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EquipmentUpgradeReply {
    Preview(EquipmentUpgradePreview),
    Result(EquipmentUpgradeResult),
}

/// One `C2sEquipmentUpgrade` command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EquipmentUpgradeRequest {
    Preview {
        mode: EquipmentUpgradeMode,
    },
    Confirm {
        target_template_id: String,
        mode: EquipmentUpgradeMode,
    },
    Close,
}

/// Connection-local window state kept beside the typed world snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquipmentUpgradeState {
    pub open: bool,
    /// The operation the window shows; the server preview confirms it.
    pub mode: EquipmentUpgradeMode,
    pub preview: Option<EquipmentUpgradePreview>,
    pub last_result: Option<EquipmentUpgradeResult>,
    /// A confirm was sent and its result has not arrived.
    pub pending_confirm: bool,
    /// A result arrived; the server's own follow-up preview is on its way.
    pub awaiting_preview: bool,
    /// An inventory change needs a fresh preview request.
    pub refresh_requested: bool,
}
