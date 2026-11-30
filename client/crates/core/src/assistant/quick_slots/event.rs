use super::AssistantQuickSlot;

/// Local source skill-page edits. They require the assistant editor context,
/// not a standalone gameplay command or a fixed skill catalogue identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssistantSkillEdit {
    Select {
        support: bool,
        index: usize,
        key: AssistantQuickSlot,
    },
    Enabled {
        support: bool,
        index: usize,
        enabled: bool,
    },
    Interval {
        support: bool,
        index: usize,
        seconds: u32,
    },
}
