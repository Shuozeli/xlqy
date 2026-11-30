/// Uncapped single-attribute gem inlay stat (`common.fbs` `InlayStat`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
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

    pub const fn wire(self) -> u8 {
        self as u8 + 1
    }

    pub fn from_wire(value: u8) -> Option<Self> {
        value
            .checked_sub(1)
            .and_then(|index| Self::ALL.get(usize::from(index)).copied())
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Life => crate::tr!("增加生命"),
            Self::Thew => crate::tr!("增加体力"),
            Self::Mana => crate::tr!("增加法力"),
            Self::Strength => crate::tr!("增加力量"),
            Self::Agility => crate::tr!("增加敏捷"),
            Self::Constitution => crate::tr!("增加体质"),
            Self::Spirit => crate::tr!("增加精神"),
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
}

/// One permanently stacked gem inlay attribute on an equipment piece or mount.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InlayStack {
    pub stat: InlayStat,
    pub count: u16,
    pub bonus: i32,
}

impl InlayStack {
    /// `火系攻击 +24（镶嵌×3）`.
    pub fn text(&self) -> String {
        crate::tr!("{} +{}（镶嵌×{}）", self.stat.label(), self.bonus, self.count)
    }
}

/// 洗练 attribute (`common.fbs` `RefineStat`, wire value = index + 1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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

    /// `None` for 0 (unspecified) and unknown values.
    pub fn from_wire(value: u8) -> Option<Self> {
        value
            .checked_sub(1)
            .and_then(|index| Self::ALL.get(usize::from(index)).copied())
    }

    pub fn label(self) -> &'static str {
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
        (self as u8) <= (Self::DodgePercent as u8)
    }
}

/// 洗练 quality, ascending.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum RefineTier {
    White,
    Blue,
    Purple,
    Gold,
}

impl RefineTier {
    pub const ALL: [Self; 4] = [Self::White, Self::Blue, Self::Purple, Self::Gold];

    pub fn from_wire(value: u8) -> Option<Self> {
        value
            .checked_sub(1)
            .and_then(|index| Self::ALL.get(usize::from(index)).copied())
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::White => crate::tr!("普通"),
            Self::Blue => crate::tr!("优秀"),
            Self::Purple => crate::tr!("稀有"),
            Self::Gold => crate::tr!("传说"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RefineLine {
    pub stat: RefineStat,
    pub tier: RefineTier,
    pub value: i32,
}

impl RefineLine {
    /// `物攻 +5%（稀有）` / `火系攻击 +30（传说）`.
    pub fn text(&self) -> String {
        let (stat, tier) = (self.stat.label(), self.tier.label());
        if self.stat.is_percent() {
            crate::tr!("{} +{}%（{}）", stat, self.value, tier)
        } else {
            crate::tr!("{} +{}（{}）", stat, self.value, tier)
        }
    }
}
