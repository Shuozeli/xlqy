/// Original DFM client area. The browser owns a small tool-window decoration
/// around this area, not a resizable 590x492 gameplay overlay.
pub const CLIENT_SIZE: [i32; 2] = [435, 366];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssistantWindow {
    /// Source-canvas coordinates of the client origin; starts screen-centered.
    pub position: [i32; 2],
    pub pending_apply: Option<u64>,
    /// Server-authoritative pull: discard unapplied local draft and refresh
    /// directly from the server whenever the Assistant window opens.
    pub show_life_draft: Option<bool>,
}
impl Default for AssistantWindow {
    fn default() -> Self {
        Self {
            position: [182, 117],
            pending_apply: None,
            show_life_draft: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowCommand {
    /// Pull fresh authoritative config, runtime state, and live statistics from
    /// the server whenever the Assistant window opens.
    Sync,
    Apply,
    Reload,
    /// Original Button14: choose an external config.ini; `m_IniFile.Load`
    /// replaces the running settings at once (no Apply needed).
    ImportFile,
    /// Original Button15: save the last applied assistant configuration to an
    /// external config.ini file.
    ExportFile,
    Run(bool),
    /// Global shortcut; the runtime resolves this from server-owned run state.
    ToggleRun,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowEvent {
    MoveTo {
        x: i32,
        y: i32,
    },
    Command(WindowCommand),
    ImportedFile {
        show_life: bool,
    },
    /// Stored 生命显示 from the session's first server configuration
    /// (original Init: GetFromIniFile + ApplyToIniFile).
    SessionLifeDisplay(bool),
    Applying(u64),
    CancelPending,
    Applied {
        request_id: u64,
        success: bool,
    },
}
