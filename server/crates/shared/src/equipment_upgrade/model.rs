use serde::{Deserialize, Serialize};

/// What the client asks of the open 欧冶子 upgrade window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EquipmentUpgradeAction {
    /// Recompute the plan for the item in the craft slot.
    Preview,
    /// Apply the plan the preview showed (re-validated by the server).
    Confirm,
    /// The player closed the window.
    Close,
}

/// Which 欧冶子 operation the window shows (appended 2026-11-19).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EquipmentUpgradeMode {
    /// 升级装备: the next tier of the same line.
    #[default]
    Upgrade,
    /// 锻造神器: 仙器 → 神器 of the same template.
    ForgeArtifact,
}

/// Typed reject reasons, in the order the server checks them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EquipmentUpgradeReject {
    #[default]
    None,
    NotOpen,
    WrongClass,
    CraftSlotCount,
    NotUpgradable,
    GemShort,
    Stale,
    GoldShort,
    NumenShort,
    /// 锻造神器: only 仙器 equipment and mounts can be forged.
    NotForgeable,
    /// 坐骑升级: the second material (坐骑灵羽) is short.
    MaterialShort,
}

/// One compared value. Attack/defense indices follow `KsItem::m_Attack[0..1]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipmentUpgradeItem {
    pub template_id: String,
    pub name: String,
    pub line_id: String,
    pub tier: u8,
    /// Source `m_Class` (3 仙器, 4 神器); 0 when unknown.
    pub item_class: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipmentUpgradeStatChange {
    pub stat: EquipmentUpgradeStat,
    pub before: i32,
    pub after: i32,
}

/// One 强化 step; its index in [`EnhanceTable::rows`] is the current star.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnhanceRow {
    pub gold_factor: i32,
    pub numen_factor: i32,
    pub gems: u16,
    pub success_percent: u8,
    /// Stars a failure really costs, without 强化灵符.
    pub failure_regress: u8,
}

/// The 强化 rules in force and the state of today's 每日必成 (appended
/// 2026-12-17; see `equipment_upgrade.fbs`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnhanceTable {
    pub rows: Vec<EnhanceRow>,
    pub numen_divisor: i32,
    pub no_setback_star: u8,
    pub sure_below_star: u8,
    pub sure_available: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    /// 炼化/强化 gap charge (see `equipment_upgrade.fbs`).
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
    /// The 强化 table; every preview of an open window carries it.
    pub enhance: Option<EnhanceTable>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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
