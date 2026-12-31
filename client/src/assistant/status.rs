#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use serde::Serialize;
use xlqy_app::{AssistantAsked, AssistantNotes, AssistantPending, StatisticsChange};

#[cfg(test)]
mod protection_tests;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistantPhase {
    #[default]
    Idle,
    Searching,
    Pursuing,
    Dismounting,
    SelectingSkill,
    AwaitingAction,
    PreparingCast,
    Recovering,
    Suspended,
    Stopping,
    Meditating,
    Escaping,
    Exchanging,
    Unknown,
}

impl AssistantPhase {
    pub fn from_wire(value: u8) -> Self {
        match value {
            0 => Self::Idle,
            1 => Self::Searching,
            2 => Self::Pursuing,
            3 => Self::Dismounting,
            4 => Self::SelectingSkill,
            5 => Self::AwaitingAction,
            6 => Self::PreparingCast,
            7 => Self::Recovering,
            8 => Self::Suspended,
            9 => Self::Stopping,
            10 => Self::Meditating,
            11 => Self::Escaping,
            12 => Self::Exchanging,
            _ => Self::Unknown,
        }
    }

    /// The wire value (inverse of [`Self::from_wire`]; unknown is 255).
    pub fn wire(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Searching => 1,
            Self::Pursuing => 2,
            Self::Dismounting => 3,
            Self::SelectingSkill => 4,
            Self::AwaitingAction => 5,
            Self::PreparingCast => 6,
            Self::Recovering => 7,
            Self::Suspended => 8,
            Self::Stopping => 9,
            Self::Meditating => 10,
            Self::Escaping => 11,
            Self::Exchanging => 12,
            Self::Unknown => 255,
        }
    }

    pub fn label(self) -> &'static str {
        xlqy_core::assistant::runtime_text::phase_label(self.wire())
    }

    pub fn is_running(self) -> bool {
        !matches!(self, Self::Idle | Self::Unknown)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistantStopReason {
    #[default]
    None,
    UserRequested,
    ManualOverride,
    Dead,
    MapChanged,
    ExclusiveActivity,
    NoControllerPresent,
    NoUsableSkill,
    ProtocolDesync,
    ServerRestart,
    Unknown,
}

impl AssistantStopReason {
    pub fn from_wire(value: u8) -> Self {
        match value {
            0 => Self::None,
            1 => Self::UserRequested,
            2 => Self::ManualOverride,
            3 => Self::Dead,
            4 => Self::MapChanged,
            5 => Self::ExclusiveActivity,
            6 => Self::NoControllerPresent,
            7 => Self::NoUsableSkill,
            8 => Self::ProtocolDesync,
            9 => Self::ServerRestart,
            _ => Self::Unknown,
        }
    }

    pub fn label(self) -> Option<&'static str> {
        let wire = match self {
            Self::None => 0,
            Self::UserRequested => 1,
            Self::ManualOverride => 2,
            Self::Dead => 3,
            Self::MapChanged => 4,
            Self::ExclusiveActivity => 5,
            Self::NoControllerPresent => 6,
            Self::NoUsableSkill => 7,
            Self::ProtocolDesync => 8,
            Self::ServerRestart => 9,
            Self::Unknown => 255,
        };
        xlqy_core::assistant::runtime_text::stop_reason_label(wire)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct AssistantServerStatus {
    pub synchronized: bool,
    pub run_id: u64,
    pub runtime_revision: u64,
    pub config_revision: u64,
    pub started_at_server_ms: Option<u64>,
    pub phase: AssistantPhase,
    pub run_checkbox_checked: bool,
    pub stop_reason: AssistantStopReason,
    pub target_entity_id: String,
    pub current_skill_id: String,
    pub statistics: super::statistics::Published,
    pub statistics_ready: bool,
    pub statistics_pending: Option<u64>,
    /// The change `statistics_pending` makes; nothing for a mere refresh.
    #[serde(skip)]
    pub statistics_change: StatisticsChange,
    pub statistics_request_accepted: bool,
    pub statistics_feedback: String,
    pub last_control_kind: u8,
    pub last_control_reason: String,
    /// The start or stop the player asked for and the server has not
    /// confirmed (`runtime::inbox::follow_session` keeps it current).
    #[serde(skip)]
    pub asked: AssistantAsked,
    /// What the window shows as waiting for the server (kept like `asked`).
    #[serde(skip)]
    pub notes: AssistantNotes,
    #[serde(skip)]
    pub config_editor: super::AssistantConfigEditor,
}

impl AssistantServerStatus {
    pub fn apply_runtime(
        &mut self,
        run_id: u64,
        runtime_revision: u64,
        config_revision: u64,
        phase: u8,
        run_checkbox_checked: bool,
        reason: u8,
        target_entity_id: String,
        current_skill_id: String,
    ) -> bool {
        matches!(
            self.apply_observation(
                xlqy_core::assistant::lifecycle::Source::Snapshot,
                run_id,
                runtime_revision,
                config_revision,
                phase,
                run_checkbox_checked,
                reason,
                target_entity_id,
                current_skill_id,
            ),
            xlqy_core::assistant::lifecycle::Decision::Apply(_)
        )
    }

    /// Unconditionally adopt an authoritative server snapshot returned for an
    /// explicit pull (`C2sAssistantSnapshotRequest`) so client state can never
    /// stay wedged behind the server.
    pub fn apply_authoritative_pull(
        &mut self,
        run_id: u64,
        runtime_revision: u64,
        config_revision: u64,
        phase: u8,
        run_checkbox_checked: bool,
        reason: u8,
        target_entity_id: String,
        current_skill_id: String,
    ) -> bool {
        let phase = AssistantPhase::from_wire(phase);
        if phase == AssistantPhase::Unknown {
            return false;
        }
        if self.run_id != run_id {
            self.started_at_server_ms = None;
        }
        self.synchronized = true;
        self.run_id = run_id;
        self.runtime_revision = runtime_revision;
        self.config_revision = config_revision;
        self.phase = phase;
        self.run_checkbox_checked = run_checkbox_checked;
        self.stop_reason = AssistantStopReason::from_wire(reason);
        self.target_entity_id = target_entity_id;
        self.current_skill_id = current_skill_id;
        self.last_control_kind = 0;
        self.last_control_reason.clear();
        true
    }

    pub fn can_start(&self) -> bool {
        self.synchronized
            && !self.run_checkbox_checked
            && matches!(
                self.phase,
                AssistantPhase::Idle | AssistantPhase::Exchanging
            )
            && self.config_editor.saved_bindings_ready()
    }

    pub fn observe_snapshot_start(&mut self, run_id: u64, started_at_server_ms: Option<u64>) {
        if self.synchronized && self.run_id == run_id {
            self.started_at_server_ms = started_at_server_ms;
        }
    }

    pub fn can_stop(&self) -> bool {
        self.synchronized && self.run_checkbox_checked && self.phase != AssistantPhase::Stopping
    }

    /// The run control reads 停止: running, or a start is under way.
    pub fn shown_running(&self) -> bool {
        match self.asked {
            AssistantAsked::Nothing => self.can_stop(),
            asked => asked == AssistantAsked::Start,
        }
    }

    /// What waits for the server's answer now.
    pub fn pending(&self) -> AssistantPending {
        AssistantPending {
            run: self.asked,
            saving: self.config_editor.saving,
            loading: self.config_editor.syncing,
            statistics: match self.statistics_pending {
                Some(_) => self.statistics_change,
                None => StatisticsChange::None,
            },
        }
    }

    /// The typed save of the editor's current draft.
    pub(crate) fn save_frame(&self, request: u64) -> Vec<u8> {
        let run_id = match self.phase {
            AssistantPhase::Idle => 0,
            _ => self.run_id,
        };
        self.config_editor.encode_save(request, run_id, self.runtime_revision)
    }

    pub fn target_label<'a>(&'a self, resolved_name: Option<&'a str>) -> &'a str {
        resolved_name
            .filter(|name| !name.is_empty())
            .or_else(|| {
                (!self.target_entity_id.is_empty()).then_some(self.target_entity_id.as_str())
            })
            .unwrap_or(xlqy_core::tr!("无"))
    }

    pub fn control_error(&self) -> Option<&str> {
        (self.last_control_kind != 0 && !self.last_control_reason.is_empty())
            .then_some(self.last_control_reason.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_phases_project_to_stable_labels_and_running_state() {
        assert_eq!(AssistantPhase::from_wire(2).label(), "追击目标");
        assert!(AssistantPhase::from_wire(6).is_running());
        assert_eq!(AssistantPhase::from_wire(12).label(), "自动兑换");
        assert!(AssistantPhase::from_wire(12).is_running());
        assert!(!AssistantPhase::from_wire(0).is_running());
        assert_eq!(AssistantPhase::from_wire(255), AssistantPhase::Unknown);
    }

    #[test]
    fn manual_override_is_preserved_after_runtime_returns_idle() {
        let mut status = AssistantServerStatus::default();
        status.config_editor.apply_server(
            xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            1,
            Default::default(),
        );
        status.apply_runtime(7, 3, 1, 0, false, 2, String::new(), String::new());
        assert_eq!(status.phase, AssistantPhase::Idle);
        assert_eq!(status.stop_reason.label(), Some("已由手动操作接管"));
        assert!(status.can_start());
        assert!(!status.can_stop());
    }

    #[test]
    fn controls_fail_closed_until_snapshot_and_config_are_acknowledged() {
        let mut status = AssistantServerStatus::default();
        assert!(!status.can_start());
        status.apply_runtime(0, 0, 0, 0, false, 0, String::new(), String::new());
        assert!(!status.can_start());
        status.config_revision = 1;
        assert!(!status.can_start());
        status.config_editor.apply_server(
            xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            1,
            Default::default(),
        );
        assert!(status.can_start());
        status.phase = AssistantPhase::Searching;
        status.run_checkbox_checked = true;
        assert!(status.can_stop());
    }

    #[test]
    fn snapshot_start_clock_survives_same_run_exchange_and_clears_for_new_run() {
        // Arrange
        let mut status = AssistantServerStatus::default();
        assert!(status.apply_runtime(7, 1, 1, 1, true, 0, String::new(), String::new()));
        status.observe_snapshot_start(7, Some(1_000));

        // Act: exchange is an in-place runtime revision, not a fresh run.
        assert!(status.apply_runtime(7, 2, 1, 12, true, 0, String::new(), String::new()));

        // Assert
        assert_eq!(status.started_at_server_ms, Some(1_000));
        assert!(status.apply_runtime(8, 3, 1, 1, true, 0, String::new(), String::new()));
        assert_eq!(status.started_at_server_ms, None);
        status.observe_snapshot_start(7, Some(9_999));
        assert_eq!(status.started_at_server_ms, None);
    }
}
