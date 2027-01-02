//! Source basic-page assistant settings with server-authoritative behavior.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edit {
    AutoTeam(bool),
    AutoRepair(bool),
    AutoOpenPackage(bool),
    /// Remake-only 自动捕捉 (config schema v13).
    AutoCapture(bool),
    /// Remake-only 自动开宝箱.
    AutoOpenTreasure(bool),
}

/// Original `Assistant.dfm` learning-helper choices. The browser carries this
/// closed enum; it never submits a source script path.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LearningDiscipline {
    #[default]
    Buddhist,
    Confucian,
    Taoist,
    Life,
}

impl LearningDiscipline {
    pub const ALL: [Self; 4] = [Self::Buddhist, Self::Confucian, Self::Taoist, Self::Life];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Buddhist => "学习释家技能",
            Self::Confucian => "学习儒家技能",
            Self::Taoist => "学习道家技能",
            Self::Life => "学习生活技能",
        }
    }

    pub const fn wire(self) -> u8 {
        match self {
            Self::Buddhist => 0,
            Self::Confucian => 1,
            Self::Taoist => 2,
            Self::Life => 3,
        }
    }
}

/// Original `Assistant.dfm` exchange-helper choices.  These values are the
/// complete browser-visible vocabulary; the server owns item names, target
/// coordinates and source script paths.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ExchangeKind {
    #[default]
    ImmortalDew,
    DemonSoul,
    TrialStone,
}

impl ExchangeKind {
    pub const ALL: [Self; 3] = [Self::ImmortalDew, Self::DemonSoul, Self::TrialStone];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ImmortalDew => "自动兑换谪仙露",
            Self::DemonSoul => "自动兑换魔魄",
            Self::TrialStone => "自动兑换试炼石",
        }
    }

    pub const fn wire(self) -> u8 {
        match self {
            Self::ImmortalDew => 0,
            Self::DemonSoul => 1,
            Self::TrialStone => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExchangeCommand {
    Start(ExchangeKind),
    Stop,
}
