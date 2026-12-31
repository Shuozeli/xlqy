use super::FilterPopupDraft;
use crate::AssistantConfigState;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SkillPickerDraft {
    pub support: bool,
    pub index: usize,
    pub query: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssistantConfigEditor {
    pub initialized: bool,
    pub config_version: u32,
    pub base_revision: u64,
    pub server_revision: u64,
    pub saved: AssistantConfigState,
    pub draft: AssistantConfigState,
    pub dirty: bool,
    pub saving: bool,
    /// True while an explicit server pull (`C2sAssistantSnapshotRequest`) is in
    /// flight after opening or reloading the Assistant window.
    pub syncing: bool,
    pub conflict: bool,
    pub feedback: String,
    pub pending_request_id: Option<u64>,
    pub filter_popup: Option<FilterPopupDraft>,
    pub skill_picker: Option<SkillPickerDraft>,
    /// Stored 生命显示 of the session's first server configuration, pending
    /// delivery to the display flag (see `take_session_life_display`).
    pub session_life_display: Option<bool>,
}
