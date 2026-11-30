//! Primary attributes (角色窗 力/敏/体/魂 加点).

/// primary attribute (角色窗 力/敏/体/魂 加点)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    Str,
    Cel,
    Body,
    Soul,
}
impl Stat {
    /// index into `UiModel::pending_alloc` and the server field name
    pub fn idx(self) -> usize {
        match self {
            Stat::Str => 0,
            Stat::Cel => 1,
            Stat::Body => 2,
            Stat::Soul => 3,
        }
    }
    pub fn field(self) -> &'static str {
        match self {
            Stat::Str => "strength",
            Stat::Cel => "celerity",
            Stat::Body => "body",
            Stat::Soul => "soul",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Stat::Str => "力",
            Stat::Cel => "敏",
            Stat::Body => "体",
            Stat::Soul => "魂",
        }
    }
}
