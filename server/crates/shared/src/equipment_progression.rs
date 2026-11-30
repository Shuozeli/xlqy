//! Equipment progression v2 (2026-11-19 / 2026-11-21):
//! uncapped stackable gem inlays, 洗练 lines, and per-character pity counters.
//!
//! These are durable save types (serde) and the typed values of the
//! `common.fbs` `InlayStack` / `RefineLine` wire tables.

use serde::{Deserialize, Serialize};

/// Seconds in one day.
pub const DAY_SECONDS: u64 = 86_400;

static LOCAL_DAY: std::sync::OnceLock<fn(u64) -> i32> = std::sync::OnceLock::new();

/// Publish the server's local-calendar-day function (Unix seconds → days
/// since 1970-01-01 in server local time). Installed once at startup.
pub fn install_local_day(local_day: fn(u64) -> i32) {
    let _ = LOCAL_DAY.set(local_day);
}

/// Server-local calendar day of `unix_secs` (UTC days before the server
/// installed its local clock, e.g. in unit tests).
pub fn local_day_of_unix(unix_secs: u64) -> i32 {
    match LOCAL_DAY.get() {
        Some(local_day) => local_day(unix_secs),
        None => i32::try_from(unix_secs / DAY_SECONDS).unwrap_or(i32::MAX),
    }
}

/// Single-attribute gem inlay stat (`common.fbs` `InlayStat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum InlayStat {
    Life,
    Thew,
    Mana,
    Strength,
    Agility,
    Constitution,
    Spirit,
    FireDefense,
    LightningDefense,
    IceDefense,
    RestoreLife,
    RestoreThew,
    RestoreMana,
    FetchLife,
    FetchThew,
    FetchMana,
    FireAttack,
    LightningAttack,
    IceAttack,
}

impl InlayStat {
    pub const ALL: [Self; 19] = [
        Self::Life,
        Self::Thew,
        Self::Mana,
        Self::Strength,
        Self::Agility,
        Self::Constitution,
        Self::Spirit,
        Self::FireDefense,
        Self::LightningDefense,
        Self::IceDefense,
        Self::RestoreLife,
        Self::RestoreThew,
        Self::RestoreMana,
        Self::FetchLife,
        Self::FetchThew,
        Self::FetchMana,
        Self::FireAttack,
        Self::LightningAttack,
        Self::IceAttack,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Life => "life",
            Self::Thew => "thew",
            Self::Mana => "mana",
            Self::Strength => "strength",
            Self::Agility => "agility",
            Self::Constitution => "constitution",
            Self::Spirit => "spirit",
            Self::FireDefense => "fire_defense",
            Self::LightningDefense => "lightning_defense",
            Self::IceDefense => "ice_defense",
            Self::RestoreLife => "restore_life",
            Self::RestoreThew => "restore_thew",
            Self::RestoreMana => "restore_mana",
            Self::FetchLife => "fetch_life",
            Self::FetchThew => "fetch_thew",
            Self::FetchMana => "fetch_mana",
            Self::FireAttack => "fire_attack",
            Self::LightningAttack => "lightning_attack",
            Self::IceAttack => "ice_attack",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|stat| stat.key() == key)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Life => crate::tr!("增加生命"),
            Self::Thew => crate::tr!("增加体力"),
            Self::Mana => crate::tr!("增加法力"),
            Self::Strength => crate::tr!("提高力量"),
            Self::Agility => crate::tr!("提高敏捷"),
            Self::Constitution => crate::tr!("提高体质"),
            Self::Spirit => crate::tr!("提高精神"),
            Self::FireDefense => crate::tr!("火系防御"),
            Self::LightningDefense => crate::tr!("电系防御"),
            Self::IceDefense => crate::tr!("冰系防御"),
            Self::RestoreLife => crate::tr!("回复生命"),
            Self::RestoreThew => crate::tr!("回复体力"),
            Self::RestoreMana => crate::tr!("回复法力"),
            Self::FetchLife => crate::tr!("摄取生命"),
            Self::FetchThew => crate::tr!("摄取体力"),
            Self::FetchMana => crate::tr!("摄取法力"),
            Self::FireAttack => crate::tr!("火系攻击"),
            Self::LightningAttack => crate::tr!("电系攻击"),
            Self::IceAttack => crate::tr!("冰系攻击"),
        }
    }

    /// Default additive value per stack (matches the `equipment_inlay` declaration).
    pub const fn default_value_per_stack(self) -> i32 {
        match self {
            Self::Life => 100,
            Self::Thew | Self::Mana => 50,
            Self::Strength | Self::Agility | Self::Constitution | Self::Spirit => 3,
            Self::FireDefense | Self::LightningDefense | Self::IceDefense => 8,
            Self::RestoreLife | Self::RestoreThew | Self::RestoreMana => 3,
            Self::FetchLife | Self::FetchThew | Self::FetchMana => 1,
            Self::FireAttack | Self::LightningAttack | Self::IceAttack => 8,
        }
    }

    /// `common.fbs` value (1-based; 0 is unspecified).
    pub const fn wire(self) -> u8 {
        let mut index = 0;
        while index < Self::ALL.len() {
            if Self::ALL[index] as u8 == self as u8 {
                return index as u8 + 1;
            }
            index += 1;
        }
        0
    }

    pub fn from_wire(value: u8) -> Option<Self> {
        value
            .checked_sub(1)
            .and_then(|index| Self::ALL.get(usize::from(index)).copied())
    }
}

/// One permanently stacked gem inlay attribute on an equipment piece or mount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InlayStack {
    pub stat: InlayStat,
    pub count: u16,
    #[serde(default)]
    pub bonus: i32,
}

impl InlayStack {
    pub fn effective_bonus(self) -> i32 {
        if self.bonus > 0 {
            self.bonus
        } else {
            i32::from(self.count).saturating_mul(self.stat.default_value_per_stack())
        }
    }
}

/// 洗练 attribute (`common.fbs` `RefineStat`). Percent stats scale the
/// character's whole equipment total of that stat; element stats add points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RefineStat {
    PhysicalAttackPercent,
    MagicAttackPercent,
    PhysicalDefensePercent,
    MagicDefensePercent,
    LifePercent,
    ManaPercent,
    ThewPercent,
    AccuracyPercent,
    DodgePercent,
    FireAttack,
    LightningAttack,
    IceAttack,
    PoisonAttack,
    FireDefense,
    LightningDefense,
    IceDefense,
    PoisonDefense,
}

impl RefineStat {
    pub const ALL: [Self; 17] = [
        Self::PhysicalAttackPercent,
        Self::MagicAttackPercent,
        Self::PhysicalDefensePercent,
        Self::MagicDefensePercent,
        Self::LifePercent,
        Self::ManaPercent,
        Self::ThewPercent,
        Self::AccuracyPercent,
        Self::DodgePercent,
        Self::FireAttack,
        Self::LightningAttack,
        Self::IceAttack,
        Self::PoisonAttack,
        Self::FireDefense,
        Self::LightningDefense,
        Self::IceDefense,
        Self::PoisonDefense,
    ];

    /// Declaration / save key.
    pub const fn key(self) -> &'static str {
        match self {
            Self::PhysicalAttackPercent => "physical_attack_percent",
            Self::MagicAttackPercent => "magic_attack_percent",
            Self::PhysicalDefensePercent => "physical_defense_percent",
            Self::MagicDefensePercent => "magic_defense_percent",
            Self::LifePercent => "life_percent",
            Self::ManaPercent => "mana_percent",
            Self::ThewPercent => "thew_percent",
            Self::AccuracyPercent => "accuracy_percent",
            Self::DodgePercent => "dodge_percent",
            Self::FireAttack => "fire_attack",
            Self::LightningAttack => "lightning_attack",
            Self::IceAttack => "ice_attack",
            Self::PoisonAttack => "poison_attack",
            Self::FireDefense => "fire_defense",
            Self::LightningDefense => "lightning_defense",
            Self::IceDefense => "ice_defense",
            Self::PoisonDefense => "poison_defense",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|stat| stat.key() == key)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::PhysicalAttackPercent => crate::tr!("物攻"),
            Self::MagicAttackPercent => crate::tr!("法攻"),
            Self::PhysicalDefensePercent => crate::tr!("物防"),
            Self::MagicDefensePercent => crate::tr!("法防"),
            Self::LifePercent => crate::tr!("生命"),
            Self::ManaPercent => crate::tr!("法力"),
            Self::ThewPercent => crate::tr!("体力"),
            Self::AccuracyPercent => crate::tr!("命中"),
            Self::DodgePercent => crate::tr!("躲避"),
            Self::FireAttack => crate::tr!("火系攻击"),
            Self::LightningAttack => crate::tr!("电系攻击"),
            Self::IceAttack => crate::tr!("冰系攻击"),
            Self::PoisonAttack => crate::tr!("毒系攻击"),
            Self::FireDefense => crate::tr!("火系防御"),
            Self::LightningDefense => crate::tr!("电系防御"),
            Self::IceDefense => crate::tr!("冰系防御"),
            Self::PoisonDefense => crate::tr!("毒系防御"),
        }
    }

    pub const fn is_percent(self) -> bool {
        matches!(
            self,
            Self::PhysicalAttackPercent
                | Self::MagicAttackPercent
                | Self::PhysicalDefensePercent
                | Self::MagicDefensePercent
                | Self::LifePercent
                | Self::ManaPercent
                | Self::ThewPercent
                | Self::AccuracyPercent
                | Self::DodgePercent
        )
    }

    /// `common.fbs` value (1-based; 0 is unspecified).
    pub const fn wire(self) -> u8 {
        let mut index = 0;
        while index < Self::ALL.len() {
            if Self::ALL[index] as u8 == self as u8 {
                return index as u8 + 1;
            }
            index += 1;
        }
        0
    }

    pub fn from_wire(value: u8) -> Option<Self> {
        value
            .checked_sub(1)
            .and_then(|index| Self::ALL.get(usize::from(index)).copied())
    }
}

/// 洗练 quality, ascending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RefineTier {
    White,
    Blue,
    Purple,
    Gold,
}

impl RefineTier {
    pub const ALL: [Self; 4] = [Self::White, Self::Blue, Self::Purple, Self::Gold];

    pub const fn key(self) -> &'static str {
        match self {
            Self::White => "white",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Gold => "gold",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tier| tier.key() == key)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::White => crate::tr!("普通"),
            Self::Blue => crate::tr!("优秀"),
            Self::Purple => crate::tr!("稀有"),
            Self::Gold => crate::tr!("传说"),
        }
    }

    /// `common.fbs` value (1-based; 0 is unspecified).
    pub const fn wire(self) -> u8 {
        self as u8 + 1
    }

    pub fn from_wire(value: u8) -> Option<Self> {
        value
            .checked_sub(1)
            .and_then(|index| Self::ALL.get(usize::from(index)).copied())
    }
}

/// One permanent 洗练 line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefineLine {
    pub stat: RefineStat,
    pub tier: RefineTier,
    pub value: i32,
}

impl RefineLine {
    /// `物攻 +5%（稀有）` / `火系攻击 +30（传说）`.
    pub fn text(&self) -> String {
        let unit = if self.stat.is_percent() { "%" } else { "" };
        format!(
            "{} +{}{unit}（{}）",
            self.stat.label(),
            self.value,
            self.tier.label()
        )
    }
}

/// Per-character progression counters (saved with the character).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentProgress {
    /// 强化保底 points accumulated by failed enhancements since the last
    /// success (decision 15).
    #[serde(default)]
    pub enhance_pity_points: u32,
    /// 洗练 rolls since the last 稀有 (紫) or better line.
    #[serde(default)]
    pub refine_rolls_since_purple: u32,
    /// 洗练 rolls since the last 传说 (金) line.
    #[serde(default)]
    pub refine_rolls_since_gold: u32,
    /// Server-local day of the daily recycle cap counters below.
    #[serde(default)]
    pub recycle_day: i32,
    /// 强化宝石 earned from equipment recycling today.
    #[serde(default)]
    pub recycle_enhance_gems_today: u16,
    /// 洗练石 earned from equipment recycling today.
    #[serde(default)]
    pub recycle_refine_stones_today: u16,
    /// 随机属性宝石 earned from equipment recycling today.
    #[serde(default)]
    pub recycle_inlay_gems_today: u16,
    /// 自动回收 toggle and filter (owner request 2026-11-23).
    #[serde(default, skip_serializing_if = "AutoRecycleSettings::is_default")]
    pub auto_recycle: AutoRecycleSettings,
}

/// Saved format of [`AutoRecycleSettings`].
pub const AUTO_RECYCLE_VERSION: u8 = 1;

/// 自动回收: decompose newly received bag equipment that matches the filter.
/// Versioned durable storage: a reader only trusts `version ==`
/// [`AUTO_RECYCLE_VERSION`]; any other version reads as disabled.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoRecycleSettings {
    #[serde(default)]
    pub version: u8,
    #[serde(default)]
    pub enabled: bool,
    /// Highest required level decomposed; 0 = any level.
    #[serde(default)]
    pub max_level: u8,
    /// bit 0 = 凡器 (class 0) … bit 3 = 仙器 (class 3).
    #[serde(default)]
    pub class_mask: u8,
    /// Bag items whose `source_instance_id` is below this were already in the
    /// bag when the setting was saved or last applied, so they are kept.
    #[serde(default)]
    pub seen_instance_id: u64,
}

impl AutoRecycleSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Enabled and in the current saved format (unknown versions fail closed).
    pub fn active(&self) -> bool {
        self.enabled && self.version == AUTO_RECYCLE_VERSION
    }
}

impl EquipmentProgress {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inlay_stat_wire_values_round_trip() {
        let stats = InlayStat::ALL;
        let decoded = stats.map(|stat| InlayStat::from_wire(stat.wire()));
        assert_eq!(decoded, stats.map(Some));
        assert_eq!(InlayStat::Life.wire(), 1);
        assert_eq!(InlayStat::IceAttack.wire(), 19);
        assert_eq!(InlayStat::from_wire(0), None);
        assert_eq!(InlayStat::from_wire(20), None);
    }

    #[test]
    fn stat_and_tier_wire_values_round_trip() {
        // Arrange
        let stats = RefineStat::ALL;

        // Act
        let decoded = stats.map(|stat| RefineStat::from_wire(stat.wire()));

        // Assert
        assert_eq!(decoded, stats.map(Some));
        assert_eq!(RefineStat::PhysicalAttackPercent.wire(), 1);
        assert_eq!(RefineStat::PoisonDefense.wire(), 17);
        assert_eq!(RefineTier::Gold.wire(), 4);
        assert_eq!(RefineStat::from_wire(0), None);
        assert_eq!(RefineTier::from_wire(5), None);
    }
}
