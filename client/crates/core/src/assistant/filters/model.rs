/// Original form order; skinning deliberately has no name-filter group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pickup,
    Combat,
    Gather,
    Mine,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Pickup, Self::Combat, Self::Gather, Self::Mine];

    pub fn activity(self) -> u8 {
        match self {
            Self::Pickup => 0,
            Self::Combat => 4,
            Self::Gather => 2,
            Self::Mine => 3,
        }
    }

    pub fn from_activity(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Pickup),
            4 => Some(Self::Combat),
            2 => Some(Self::Gather),
            3 => Some(Self::Mine),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameFilter {
    pub enabled: bool,
    /// Logical Memo lines, including blanks, duplicates and whitespace.
    pub lines: Vec<String>,
}

impl NameFilter {
    pub fn empty_allowlist(&self) -> bool {
        self.enabled && self.lines.iter().all(|name| name.trim().is_empty())
    }
}

/// Monster grades 自动打怪 may attack, in display order: wire grade and name.
/// The names are keys of the settings file too, so they stay Chinese here and
/// the pages translate them.
pub const MONSTER_GRADES: [(u8, &str); 5] = [
    (1, "白怪"),
    (2, "绿怪"),
    (3, "蓝怪"),
    (4, "紫怪"),
    (5, "金怪"),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub pickup: NameFilter,
    pub combat: NameFilter,
    pub gather: NameFilter,
    pub mine: NameFilter,
    /// Wire grades 自动打怪 leaves alone, ascending. Remake-only; independent
    /// of the name list, and empty by default.
    pub excluded_grades: Vec<u8>,
}

impl Config {
    pub fn attacks_grade(&self, grade: u8) -> bool {
        !self.excluded_grades.contains(&grade)
    }

    /// Every grade is switched off, so 自动打怪 finds nothing to attack.
    pub fn attacks_no_grade(&self) -> bool {
        MONSTER_GRADES
            .iter()
            .all(|(grade, _)| !self.attacks_grade(*grade))
    }

    pub fn get(&self, kind: Kind) -> &NameFilter {
        match kind {
            Kind::Pickup => &self.pickup,
            Kind::Combat => &self.combat,
            Kind::Gather => &self.gather,
            Kind::Mine => &self.mine,
        }
    }

    pub(super) fn get_mut(&mut self, kind: Kind) -> &mut NameFilter {
        match kind {
            Kind::Pickup => &mut self.pickup,
            Kind::Combat => &mut self.combat,
            Kind::Gather => &mut self.gather,
            Kind::Mine => &mut self.mine,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Enabled(Kind, bool),
    Lines(Kind, String),
    /// Whether 自动打怪 attacks monsters of this wire grade (1 白 … 5 金).
    AttackGrade(u8, bool),
    AllGrades,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditError {
    UnsupportedControlCharacter,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Edit(Edit),
    /// Explicitly discard only this group's incompatible legacy draft rules.
    /// Normal Apply/revision acknowledgement is still required to save.
    DiscardLegacy {
        activity: u8,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub combat_enabled: bool,
    pub config: Config,
    pub legacy: Vec<LegacyGroup>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyGroup {
    pub activity: u8,
    pub title: String,
    pub details: Vec<String>,
}
