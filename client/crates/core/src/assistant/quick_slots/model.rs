/// Zero-based index into the current authoritative F1..F10 loadout.
///
/// Assistant.cpp passes the combo's ItemIndex to KmSpc::UseSkill. The skill
/// identity is resolved at use time; persisting a copy of that ID is not the
/// source behavior. Wire/storage adapters must validate before construction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AssistantQuickSlot(u8);

impl AssistantQuickSlot {
    pub const ALL: [Self; 10] = [
        Self(0),
        Self(1),
        Self(2),
        Self(3),
        Self(4),
        Self(5),
        Self(6),
        Self(7),
        Self(8),
        Self(9),
    ];

    pub fn from_index(index: u8) -> Option<Self> {
        (index < 10).then_some(Self(index))
    }

    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    pub fn label(self) -> &'static str {
        ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"][self.index()]
    }
}

/// Source GetFromIniFile defaults, not the stale designer Text properties.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AssistantQuickSkillRule {
    pub enabled: bool,
    pub quick_slot: AssistantQuickSlot,
    pub interval_seconds: u32,
}

impl AssistantQuickSkillRule {
    pub fn source_attack_defaults() -> [Self; 6] {
        std::array::from_fn(|index| Self {
            enabled: true,
            quick_slot: AssistantQuickSlot::ALL[index],
            interval_seconds: 3,
        })
    }

    pub fn source_support_defaults() -> [Self; 4] {
        std::array::from_fn(|index| Self {
            enabled: true,
            quick_slot: AssistantQuickSlot::ALL[index + 6],
            interval_seconds: 30,
        })
    }
}
