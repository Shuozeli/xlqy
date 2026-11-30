//! Source team experience and item-pickup modes (组队 独享/共享, 个人/自由/轮流拾取).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeamExpMode {
    #[default]
    Exclusive,
    Shared,
}

impl TeamExpMode {
    pub fn wire(self) -> u8 {
        match self {
            Self::Exclusive => 0,
            Self::Shared => 1,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Exclusive => crate::tr!("独享模式"),
            Self::Shared => crate::tr!("共享模式"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeamItemMode {
    #[default]
    Personal,
    Free,
    RoundRobin,
}

impl TeamItemMode {
    pub fn wire(self) -> u8 {
        match self {
            Self::Personal => 0,
            Self::Free => 1,
            Self::RoundRobin => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Personal => crate::tr!("个人拾取"),
            Self::Free => crate::tr!("自由拾取"),
            Self::RoundRobin => crate::tr!("轮流拾取"),
        }
    }
}
