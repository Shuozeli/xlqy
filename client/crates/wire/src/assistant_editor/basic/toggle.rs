//! One flat, text-form-friendly view of the assistant's boolean switches.

use crate::assistant_editor::AssistantConfigEditor;
use xlqy_core::assistant::{basic::Edit, protection};

/// A boolean assistant setting addressable by a stable text key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BasicToggle {
    AutoMount,
    AutoTeam,
    AutoRepair,
    AutoOpenPackage,
    ShowLife,
    AutoCapture,
    AutoOpenTreasure,
}

impl BasicToggle {
    pub const ALL: [Self; 7] = [
        Self::AutoMount,
        Self::AutoTeam,
        Self::AutoRepair,
        Self::AutoOpenPackage,
        Self::ShowLife,
        Self::AutoCapture,
        Self::AutoOpenTreasure,
    ];

    /// Stable key, equal to the `AssistantConfigState` field name.
    pub fn key(self) -> &'static str {
        match self {
            Self::AutoMount => "auto_mount",
            Self::AutoTeam => "auto_team",
            Self::AutoRepair => "auto_repair",
            Self::AutoOpenPackage => "auto_open_package",
            Self::ShowLife => "show_life",
            Self::AutoCapture => "auto_capture",
            Self::AutoOpenTreasure => "auto_open_treasure",
        }
    }

    /// The original form's checkbox caption.
    pub fn label(self) -> &'static str {
        match self {
            Self::AutoMount => xlqy_core::tr!("自动坐骑"),
            Self::AutoTeam => xlqy_core::tr!("自动组队"),
            Self::AutoRepair => xlqy_core::tr!("自动修理"),
            Self::AutoOpenPackage => xlqy_core::tr!("自动开包"),
            Self::ShowLife => xlqy_core::tr!("生命显示"),
            Self::AutoCapture => xlqy_core::tr!("自动捕捉"),
            Self::AutoOpenTreasure => xlqy_core::tr!("自动开宝箱"),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|toggle| toggle.key() == key)
    }
}

impl AssistantConfigEditor {
    /// The draft value of `toggle`.
    pub fn basic_toggle(&self, toggle: BasicToggle) -> bool {
        let draft = &self.draft;
        match toggle {
            BasicToggle::AutoMount => draft.auto_mount,
            BasicToggle::AutoTeam => draft.auto_team,
            BasicToggle::AutoRepair => draft.auto_repair,
            BasicToggle::AutoOpenPackage => draft.auto_open_package,
            BasicToggle::ShowLife => draft.show_life,
            BasicToggle::AutoCapture => draft.auto_capture,
            BasicToggle::AutoOpenTreasure => draft.auto_open_treasure,
        }
    }

    /// Edits one switch in the draft. Ignored unless the editor is editable.
    pub fn set_basic_toggle(&mut self, toggle: BasicToggle, value: bool) {
        match toggle {
            BasicToggle::AutoMount => self.edit_protection(protection::Edit::AutoMount(value)),
            BasicToggle::AutoTeam => self.edit_basic(Edit::AutoTeam(value)),
            BasicToggle::AutoRepair => self.edit_basic(Edit::AutoRepair(value)),
            BasicToggle::AutoOpenPackage => self.edit_basic(Edit::AutoOpenPackage(value)),
            BasicToggle::AutoCapture => self.edit_basic(Edit::AutoCapture(value)),
            BasicToggle::AutoOpenTreasure => self.edit_basic(Edit::AutoOpenTreasure(value)),
            BasicToggle::ShowLife => {
                if self.editable() && self.draft.show_life != value {
                    self.draft.show_life = value;
                    self.mark_dirty();
                }
            }
        }
    }
}
