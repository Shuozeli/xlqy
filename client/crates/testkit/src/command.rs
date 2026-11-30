//! Typed commands accepted by semantic scenario plans.

use std::fmt;

use xlqy_core::WindowId;

use crate::BindingName;

/// One integer world-space position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WorldPos {
    /// Source world X coordinate.
    pub x: i64,
    /// Source world Y coordinate.
    pub y: i64,
}

impl WorldPos {
    /// Constructs a world position.
    pub const fn new(x: i64, y: i64) -> Self {
        Self { x, y }
    }
}

/// One stable skill identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SkillId(String);

impl SkillId {
    /// Validates a non-empty skill identity.
    pub fn new(value: impl Into<String>) -> Result<Self, CommandError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(CommandError::EmptySkillId);
        }
        Ok(Self(value))
    }

    /// Returns the source skill identity.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A semantic dialogue choice selector.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DialogueChoiceSelector {
    /// Match one option by exact display text.
    ExactText(String),
    /// Match one option containing the supplied display text.
    TextContains(String),
    /// Select the only capability-bound continuation.
    OnlyContinuation,
}

/// A semantic UI action. Raw console strings are not part of the public plan.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum UiCommand {
    /// Change to a zero-based bag page.
    ChangeBagPage(u32),
    /// Ask the server to sort the bag.
    SortBag,
    /// Stage one character attribute allocation.
    StageAttribute(String),
    /// Confirm staged character allocations.
    ConfirmAttributes,
    /// Cancel staged character allocations.
    CancelAttributes,
    /// Click one minimap-adjacent activity shortcut pill by semantic id.
    ClickActivityShortcut(String),
    /// Switch the standalone ActivityHub segmented control to one tab id.
    SelectActivityTab(String),
    /// Claim one daily activity chest milestone tier.
    ClaimDailyChest(u8),
    /// Submit today's monthly welfare sign-in.
    DailySignIn,
    /// Claim one weekly activity chest milestone tier.
    ClaimWeeklyChest(u8),
    /// Claim all unlocked season battle-pass levels.
    ClaimSeasonAll,
    /// Select a difficulty index (`0..=2`) on one dungeon trial card.
    SelectTrialDifficulty {
        /// Zero-based trial card index (`0` = 灵兽谷, `1` = 御风台).
        trial_index: usize,
        /// Difficulty tier (`0` = 普通, `1` = 困难, `2` = 噩梦).
        difficulty: u8,
    },
}

/// All commands supported by the compile-only plan model.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TestCommand {
    /// Begin moving toward a world position.
    WalkTo(WorldPos),
    /// Cast one skill.
    Cast(SkillId),
    /// Talk to an entity selected by a prior binding.
    Talk(BindingName),
    /// Choose one server-provided dialogue capability.
    ChooseDialogue(DialogueChoiceSelector),
    /// Open one fixed UI window.
    OpenWindow(WindowId),
    /// Close one fixed UI window.
    CloseWindow(WindowId),
    /// Dispatch a typed UI command.
    Ui(UiCommand),
    /// Reload the client and begin a new clock segment.
    Reconnect,
}

impl fmt::Display for TestCommand {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WalkTo(position) => write!(formatter, "walk-to({}, {})", position.x, position.y),
            Self::Cast(skill) => write!(formatter, "cast({})", skill.as_str()),
            Self::Talk(binding) => write!(formatter, "talk({binding})"),
            Self::ChooseDialogue(choice) => write!(formatter, "choose-dialogue({choice:?})"),
            Self::OpenWindow(window) => write!(formatter, "open-window({})", window.name()),
            Self::CloseWindow(window) => write!(formatter, "close-window({})", window.name()),
            Self::Ui(command) => write!(formatter, "ui({command:?})"),
            Self::Reconnect => formatter.write_str("reconnect"),
        }
    }
}

/// Typed command construction failures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandError {
    /// A skill identity was empty.
    EmptySkillId,
}

impl fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySkillId => formatter.write_str("skill identity must not be empty"),
        }
    }
}

impl std::error::Error for CommandError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_display_is_semantic_instead_of_console_syntax() {
        assert_eq!(
            TestCommand::WalkTo(WorldPos::new(8_800, 7_500)).to_string(),
            "walk-to(8800, 7500)"
        );
        assert_eq!(
            TestCommand::OpenWindow(WindowId::Inventory).to_string(),
            "open-window(Inventory)"
        );
    }

    #[test]
    fn skill_identity_fails_closed_when_empty() {
        assert_eq!(SkillId::new(""), Err(CommandError::EmptySkillId));
    }
}
