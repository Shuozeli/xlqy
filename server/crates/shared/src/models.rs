//! models.rs — Rust structs for all game entities.
//!
//! Rules summary: docs/gameplay-overview.md; parity audits: docs/parity-audit/.
//! No xlqy2 code reused.

use crate::shared_part::Shared;
use crate::slot_pages::SlotPages;
use crate::wu_xing::WuXing;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Instant;

// ── Enums ─────────────────────────────────────────────────────────────────────

/// Which client a session logged in with (`ClientKind` in common.fbs).
///
/// `Unspecified` is sent by every client built before the web client. It is
/// shown like `Desktop` but may not take over a live session of the same
/// account. In presence projections it means "not connected / unknown".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ClientKind {
    #[default]
    Unspecified = 0,
    /// Graphical client: 客户端在线.
    Desktop = 1,
    /// Text-only web client: 网页端在线.
    Web = 2,
}

impl ClientKind {
    /// Unknown wire values fail closed to `Unspecified` (no takeover right).
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Desktop,
            2 => Self::Web,
            _ => Self::Unspecified,
        }
    }

    /// The kind a logged-in session is shown as: legacy clients are desktop.
    pub fn presented(self) -> Self {
        match self {
            Self::Web => Self::Web,
            Self::Desktop | Self::Unspecified => Self::Desktop,
        }
    }

    /// Presence indicator text shown to self, friends, guild and team.
    pub fn presence_label(self) -> &'static str {
        match self {
            Self::Web => crate::tr!("网页端在线"),
            Self::Desktop => crate::tr!("客户端在线"),
            Self::Unspecified => crate::tr!("在线"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum Profession {
    #[default]
    None = 0, // 散人
    Buddhist = 1, // 释家 (武道·密宗·禅宗)
    Taoist = 2,   // 道家 (剑术·咒术·符术)
    Scholar = 3,  // 儒家 (冰系·火系·电系)
}

impl Profession {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Buddhist,
            2 => Self::Taoist,
            3 => Self::Scholar,
            _ => Self::None,
        }
    }

    /// Canonical player-facing profession name from the selected XLQY client.
    /// Keep transport and UI projections on these exact labels; combat/story
    /// prose may still use words such as “佛门”, but that is not a profession.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Buddhist => "释家",
            Self::Taoist => "道家",
            Self::Scholar => "儒家",
            Self::None => "",
        }
    }
}

#[cfg(test)]
mod profession_contract_tests {
    use super::Profession;

    #[test]
    fn player_facing_names_match_the_selected_original_client() {
        assert_eq!(Profession::Buddhist.display_name(), "释家");
        assert_eq!(Profession::Taoist.display_name(), "道家");
        assert_eq!(Profession::Scholar.display_name(), "儒家");
        assert_eq!(Profession::None.display_name(), "");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum Gender {
    #[default]
    Male = 0,
    Female = 1,
}

impl Gender {
    pub fn from_u8(v: u8) -> Self {
        if v == 1 {
            Self::Female
        } else {
            Self::Male
        }
    }
}

/// Source Team.cpp controls that were previously absent from the web wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum TeamControlKind {
    #[default]
    Unspecified = 0,
    Create = 1,
    RejectInvite = 2,
    TransferLeader = 3,
    SetExpMode = 4,
    SetItemMode = 5,
    InspectAttributes = 6,
    InspectEquipment = 7,
    InspectCoordinates = 8,
    Apply = 9,
    AcceptApplication = 10,
    RejectApplication = 11,
}

impl TeamControlKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Create,
            2 => Self::RejectInvite,
            3 => Self::TransferLeader,
            4 => Self::SetExpMode,
            5 => Self::SetItemMode,
            6 => Self::InspectAttributes,
            7 => Self::InspectEquipment,
            8 => Self::InspectCoordinates,
            9 => Self::Apply,
            10 => Self::AcceptApplication,
            11 => Self::RejectApplication,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum TeamInspectionKind {
    #[default]
    Unspecified = 0,
    Attributes = 1,
    Equipment = 2,
    Coordinates = 3,
}

impl TeamInspectionKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Attributes,
            2 => Self::Equipment,
            3 => Self::Coordinates,
            _ => Self::Unspecified,
        }
    }
}

/// Shared semantic entity categories. Source interaction objects remain
/// distinct from characters and owned combat entities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum EntityKind {
    #[default]
    Unspecified = 0,
    Player = 1,
    FriendlyNpc = 2,
    TaskObject = 3,
    Enemy = 4,
    Pet = 5,
    Summon = 6,
}

impl EntityKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Player,
            2 => Self::FriendlyNpc,
            3 => Self::TaskObject,
            4 => Self::Enemy,
            5 => Self::Pet,
            6 => Self::Summon,
            _ => Self::Unspecified,
        }
    }
}

/// Runtime animation/motion state, mapped from the original `NPC_*` states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum EntityState {
    #[default]
    Unspecified = 0,
    Stand = 1,
    Run = 2,
    Sit = 3,
    MountedStand = 4,
    MountedRun = 5,
    Jump = 6,
    Attack = 7,
    Dead = 8,
    Dig = 9,
    Gather = 10,
    Trade = 11,
    Channel = 12,
    Magic = 13,
}

impl EntityState {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Stand,
            2 => Self::Run,
            3 => Self::Sit,
            4 => Self::MountedStand,
            5 => Self::MountedRun,
            6 => Self::Jump,
            7 => Self::Attack,
            8 => Self::Dead,
            9 => Self::Dig,
            10 => Self::Gather,
            11 => Self::Trade,
            12 => Self::Channel,
            13 => Self::Magic,
            _ => Self::Unspecified,
        }
    }
}

/// Semantic form of the original `KsNpc::m_Action` / `ACT_*` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum EntityInteraction {
    #[default]
    Unspecified = 0,
    Talk = 1,
    PassiveAttack = 2,
    ActiveAttack = 3,
    Item = 4,
    Dig = 5,
    Gather = 6,
}

impl EntityInteraction {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Talk,
            2 => Self::PassiveAttack,
            3 => Self::ActiveAttack,
            4 => Self::Item,
            5 => Self::Dig,
            6 => Self::Gather,
            _ => Self::Unspecified,
        }
    }

    pub fn from_source_action(v: u8) -> Self {
        match v {
            0 => Self::Talk,
            1 => Self::PassiveAttack,
            2 => Self::ActiveAttack,
            3 => Self::Item,
            4 => Self::Dig,
            5 => Self::Gather,
            _ => Self::Unspecified,
        }
    }
}

/// Typed projection of source `m_Class` for monster name colour/grade.
/// This is intentionally independent from BOSS identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum MonsterGrade {
    #[default]
    Unspecified = 0,
    White = 1,
    Green = 2,
    Blue = 3,
    Purple = 4,
    Gold = 5,
}

impl MonsterGrade {
    pub fn from_source_class(value: u8) -> Self {
        match value {
            0 => Self::White,
            1 => Self::Green,
            2 => Self::Blue,
            3 => Self::Purple,
            4 | 5 => Self::Gold,
            _ => Self::Unspecified,
        }
    }

    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::White,
            2 => Self::Green,
            3 => Self::Blue,
            4 => Self::Purple,
            5 => Self::Gold,
            _ => Self::Unspecified,
        }
    }
}

/// Explicit BOSS identity. It must never be inferred from MonsterGrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum BossKind {
    #[default]
    Unspecified = 0,
    NotBoss = 1,
    Boss = 2,
}

impl BossKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::NotBoss,
            2 => Self::Boss,
            _ => Self::Unspecified,
        }
    }

    pub fn is_boss(self) -> bool {
        self == Self::Boss
    }

    /// The selected assets give true BOSS bodies their own path segment.
    /// Matching a complete segment avoids name/colour heuristics.
    pub fn from_chr_file(chr_file: &str) -> Self {
        if chr_file
            .split(['/', '\\'])
            .any(|segment| segment.eq_ignore_ascii_case("boss"))
        {
            Self::Boss
        } else {
            Self::NotBoss
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum DialogueNodeKind {
    #[default]
    Unspecified = 0,
    Line = 1,
    Choice = 2,
    End = 3,
    Error = 4,
    Input = 5,
    ChoiceTable = 6,
}

impl DialogueNodeKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Line,
            2 => Self::Choice,
            3 => Self::End,
            4 => Self::Error,
            5 => Self::Input,
            6 => Self::ChoiceTable,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum DialoguePortraitKind {
    #[default]
    Unspecified = 0,
    Absent = 1,
    Protagonist = 2,
    Explicit = 3,
}

impl DialoguePortraitKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Absent,
            2 => Self::Protagonist,
            3 => Self::Explicit,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum DialogueResponseKind {
    #[default]
    Unspecified = 0,
    Continue = 1,
    Choose = 2,
    Close = 3,
    SubmitInput = 4,
    Cancel = 5,
}

/// Deprecated: the 知识问答 / 知识竞赛 quiz was removed on 2026-11-19. Kept
/// only so a stray `C2sQuestionCommand` from an old client still decodes and
/// is refused politely; the schema is append-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum QuestionCommandKind {
    #[default]
    Unspecified = 0,
    Start = 1,
    Answer = 2,
    Next = 3,
    Finish = 4,
    AcceptContest = 5,
    DeclineContest = 6,
}

impl QuestionCommandKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Start,
            2 => Self::Answer,
            3 => Self::Next,
            4 => Self::Finish,
            5 => Self::AcceptContest,
            6 => Self::DeclineContest,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum SkillCommandKind {
    #[default]
    Unspecified = 0,
    Upgrade = 1,
    AssignQuick = 2,
    ClearQuick = 3,
    AssistantLearning = 4,
}

impl SkillCommandKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Upgrade,
            2 => Self::AssignQuick,
            3 => Self::ClearQuick,
            4 => Self::AssistantLearning,
            _ => Self::Unspecified,
        }
    }
}

impl DialogueResponseKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Continue,
            2 => Self::Choose,
            3 => Self::Close,
            4 => Self::SubmitInput,
            5 => Self::Cancel,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DialogueChoice {
    pub id: String,
    pub label: String,
    pub columns: Vec<String>,
    pub source_ordinal: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DialogueGlyph {
    pub source_offset: u16,
    pub x: u16,
    pub line: u8,
    pub advance: u8,
    pub font_index: u16,
    pub color_rgb: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DialoguePage {
    pub source_start: u16,
    pub source_end: u16,
    pub plain_text: String,
    pub glyphs: Vec<DialogueGlyph>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DialoguePresentation {
    pub portrait_kind: DialoguePortraitKind,
    pub speaker_text: String,
    pub resolved_portrait: String,
    pub portrait_loaded: bool,
    pub pages: Vec<DialoguePage>,
}

/// Explicit server-owned lifecycle state layered over the selected Windows
/// `任务记录` integer namespace. Source variables/logs remain available to the
/// script VM; this enum makes player-visible transitions unambiguous.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum TaskLifecycleStatus {
    #[default]
    Unspecified = 0,
    Offered = 1,
    Active = 2,
    Declined = 3,
    Abandoned = 4,
    Completed = 5,
    Failed = 6,
}

impl TaskLifecycleStatus {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Offered,
            2 => Self::Active,
            3 => Self::Declined,
            4 => Self::Abandoned,
            5 => Self::Completed,
            6 => Self::Failed,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum TaskCommandKind {
    #[default]
    Unspecified = 0,
    Accept = 1,
    Decline = 2,
    Abandon = 3,
    Repeat = 4,
    Reset = 5,
    Hint = 6,
}

impl TaskCommandKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Accept,
            2 => Self::Decline,
            3 => Self::Abandon,
            4 => Self::Repeat,
            5 => Self::Reset,
            6 => Self::Hint,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TaskLifecycleRecord {
    pub id: String,
    pub title: String,
    pub status: TaskLifecycleStatus,
    pub step: i32,
    pub cycle: u32,
    pub completion_count: u32,
    pub repeatable: bool,
    pub failure_reason: String,
    /// Monotonic player-ledger transition that produced this record version.
    pub revision: u64,
    /// Original TaskLog presentation metadata for the record's current step.
    pub task_type: String,
    pub npc_names: Vec<String>,
    pub requirement_text: String,
    pub description: String,
    pub reward_text: String,
    /// 活动任务 (2026-11-19): accepted at the 活动大使, projected into the
    /// snapshot from `PlayerState::afk` and never stored in `TaskState`. The
    /// task log shows it without a source `任务记录` entry.
    #[serde(default)]
    pub activity: bool,
    /// Map where a 活动任务's objectives are done (location hint and route
    /// target); empty for map-independent goals.
    #[serde(default)]
    pub activity_map: String,
    /// Source `[层次]` parent nodes of the task-log tree (TaskLog.cpp:175-186).
    #[serde(default)]
    pub hierarchy: Vec<String>,
}

/// Server-owned TASK-004 event vocabulary. Source task-log requirements stay
/// variable-or-item projections until a trusted script or gameplay adapter
/// registers one of these concrete subscriptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum TaskObjectiveKind {
    #[default]
    Unspecified = 0,
    Talk = 1,
    Item = 2,
    Kill = 3,
    Travel = 4,
    Interact = 5,
    Gather = 6,
    Timer = 7,
    Escort = 8,
    Party = 9,
    Scripted = 10,
}

impl TaskObjectiveKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Talk,
            2 => Self::Item,
            3 => Self::Kill,
            4 => Self::Travel,
            5 => Self::Interact,
            6 => Self::Gather,
            7 => Self::Timer,
            8 => Self::Escort,
            9 => Self::Party,
            10 => Self::Scripted,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TaskObjectiveRecord {
    pub id: String,
    pub task_id: String,
    pub cycle: u32,
    pub step: i32,
    pub kind: TaskObjectiveKind,
    pub target: String,
    pub required: u32,
    pub progress: u32,
    pub complete: bool,
    /// Monotonic player-ledger transition that last changed this objective.
    pub revision: u64,
}

/// Durable server-owned projection for one selected timed task step.
///
/// The Windows server persists a formatted `GetCurrTime` string and checks
/// elapsed wall-clock time. The selected task panel instead reads a
/// connection-local `T<task>` key, and some scripts use incompatible generic
/// keys. Keeping the authoritative epoch alongside the exact source key lets
/// every transport render a stable deadline across reconnects while exposing
/// when that presentation repairs the selected client defect.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TaskPresentationTimer {
    pub id: String,
    pub task_id: String,
    pub cycle: u32,
    pub step: i32,
    pub duration_seconds: u32,
    pub source_key: String,
    pub started_at_epoch_seconds: i64,
    pub deadline_epoch_seconds: i64,
    pub reliability_deviation: bool,
    /// Monotonic player-ledger transition that last started this timer.
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskState {
    #[serde(default = "default_task_state_schema")]
    pub schema_version: u8,
    #[serde(default)]
    pub transition_seq: u64,
    #[serde(default)]
    pub records: std::collections::BTreeMap<String, TaskLifecycleRecord>,
    /// Exact selected-server `任务记录` values, including the current step.
    #[serde(default)]
    pub source_logs: std::collections::BTreeMap<String, i32>,
    /// Insertion order of the exact selected-server `任务记录` keys. A value
    /// update retains its position; delete removes it; a later reinsert
    /// appends it. The map above remains the exact-value lookup surface.
    #[serde(default)]
    pub source_log_order: Vec<String>,
    /// Durable wall-clock anchors for selected timed task steps. Stale
    /// entries may remain as ledger evidence, but snapshots expose only the
    /// entry matching the active task's current cycle and step.
    #[serde(default)]
    pub presentation_timers: std::collections::BTreeMap<String, TaskPresentationTimer>,
    /// Concrete event subscriptions, each bound to an exact task cycle/step.
    #[serde(default)]
    pub objectives: std::collections::BTreeMap<String, TaskObjectiveRecord>,
    /// Exact selected-server `杀怪记录` namespace. Ownership lives in the
    /// corresponding Kill objective rather than in this source value alone.
    #[serde(default)]
    pub source_kill_counts: std::collections::BTreeMap<String, u32>,
    /// Integer sections in the selected server's per-character `m_TaskVar`
    /// store other than the three canonical namespaces represented above and
    /// by `PlayerState::task_vars`. In particular, source daily activities use
    /// the `Day` section through Get/Add/Set/DelTaskValue.
    #[serde(default)]
    pub source_values: std::collections::BTreeMap<String, std::collections::BTreeMap<String, i32>>,
    /// Local calendar day corresponding to the source character's `m_Date`.
    /// Zero migrates an older web save by adopting the current day on its
    /// first minute tick without discarding retained `Day` counters.
    #[serde(default)]
    pub source_day: i32,
}

const fn default_task_state_schema() -> u8 {
    5
}

impl Default for TaskState {
    fn default() -> Self {
        Self {
            schema_version: default_task_state_schema(),
            transition_seq: 0,
            records: std::collections::BTreeMap::new(),
            source_logs: std::collections::BTreeMap::new(),
            source_log_order: Vec::new(),
            presentation_timers: std::collections::BTreeMap::new(),
            objectives: std::collections::BTreeMap::new(),
            source_kill_counts: std::collections::BTreeMap::new(),
            source_values: std::collections::BTreeMap::new(),
            source_day: 0,
        }
    }
}

impl TaskState {
    /// Deterministically lifts pre-TASK-003 saves without deleting either
    /// compatibility field. Existing `task_<id>` counters become active
    /// records and the historical completed-name list becomes terminal ones.
    pub fn migrate_legacy(
        &mut self,
        task_vars: &std::collections::HashMap<String, i32>,
        task_log: &[String],
    ) -> bool {
        let mut changed = false;
        let mut legacy_source_logs: Vec<_> = task_vars
            .iter()
            .filter_map(|(key, value)| {
                key.strip_prefix("source-task-log:")
                    .filter(|name| !name.is_empty())
                    .map(|name| (name.to_string(), *value))
            })
            .collect();
        legacy_source_logs.sort_by(|left, right| left.0.cmp(&right.0));
        for (name, value) in legacy_source_logs {
            if !self.source_logs.contains_key(&name) {
                self.source_logs.insert(name, value);
                changed = true;
            }
        }
        changed |= self.normalize_source_log_order();
        for id in task_log {
            if id.is_empty() || self.records.contains_key(id) {
                continue;
            }
            self.transition_seq = self.transition_seq.saturating_add(1);
            self.records.insert(
                id.clone(),
                TaskLifecycleRecord {
                    id: id.clone(),
                    title: id.clone(),
                    status: TaskLifecycleStatus::Completed,
                    cycle: 1,
                    completion_count: 1,
                    revision: self.transition_seq,
                    ..TaskLifecycleRecord::default()
                },
            );
            changed = true;
        }
        let source_active: Vec<_> = self
            .source_log_order
            .iter()
            .filter_map(|id| self.source_logs.get(id).map(|step| (id.clone(), *step)))
            .collect();
        for (id, step) in source_active {
            if id.is_empty() || self.records.contains_key(&id) {
                continue;
            }
            self.transition_seq = self.transition_seq.saturating_add(1);
            self.records.insert(
                id.clone(),
                TaskLifecycleRecord {
                    id: id.clone(),
                    title: id,
                    status: TaskLifecycleStatus::Active,
                    step: step.max(0),
                    cycle: 1,
                    revision: self.transition_seq,
                    ..TaskLifecycleRecord::default()
                },
            );
            changed = true;
        }
        let mut legacy_active: Vec<_> = task_vars
            .iter()
            .filter_map(|(key, value)| {
                key.strip_prefix("task_")
                    .filter(|id| !id.is_empty())
                    .map(|id| (id.to_string(), *value))
            })
            .collect();
        legacy_active.sort_by(|left, right| left.0.cmp(&right.0));
        for (id, step) in legacy_active {
            if self.records.contains_key(&id) {
                continue;
            }
            self.transition_seq = self.transition_seq.saturating_add(1);
            self.records.insert(
                id.clone(),
                TaskLifecycleRecord {
                    id: id.clone(),
                    title: id,
                    status: TaskLifecycleStatus::Active,
                    step: step.max(0),
                    cycle: 1,
                    revision: self.transition_seq,
                    ..TaskLifecycleRecord::default()
                },
            );
            changed = true;
        }
        if self.schema_version < default_task_state_schema() {
            self.schema_version = default_task_state_schema();
            changed = true;
        }
        changed
    }

    /// Repair older or malformed order metadata without changing any exact
    /// source value. Valid stored positions survive; missing keys append in
    /// the old BTreeMap order so a schema-3 save retains its previous visible
    /// order deterministically even though its original history is gone.
    pub fn normalize_source_log_order(&mut self) -> bool {
        let original = self.source_log_order.clone();
        let mut seen = std::collections::BTreeSet::new();
        self.source_log_order
            .retain(|name| self.source_logs.contains_key(name) && seen.insert(name.clone()));
        for name in self.source_logs.keys() {
            if seen.insert(name.clone()) {
                self.source_log_order.push(name.clone());
            }
        }
        self.source_log_order != original
    }
}

/// Server-accepted presentation action. Durable mutation is carried by the
/// dedicated state, entity, inventory, item, and map messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ActionKind {
    #[default]
    Unspecified = 0,
    BasicAttack = 1,
    Skill = 2,
    Interact = 3,
    Pickup = 4,
    Death = 5,
    Teleport = 6,
    Revive = 7,
    ItemMove = 8,
    ItemSplit = 9,
    ItemUse = 10,
    ItemDiscard = 11,
    Equip = 12,
    Unequip = 13,
    Identify = 14,
    Repair = 15,
    ItemBind = 16,
    PetRename = 17,
    ItemLock = 18,
    Vending = 19,
    PetRelease = 20,
    // 21 was a refused 离线托管 request (removed in 3.0).
}

impl ActionKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::BasicAttack,
            2 => Self::Skill,
            3 => Self::Interact,
            4 => Self::Pickup,
            5 => Self::Death,
            6 => Self::Teleport,
            7 => Self::Revive,
            8 => Self::ItemMove,
            9 => Self::ItemSplit,
            10 => Self::ItemUse,
            11 => Self::ItemDiscard,
            12 => Self::Equip,
            13 => Self::Unequip,
            14 => Self::Identify,
            15 => Self::Repair,
            16 => Self::ItemBind,
            17 => Self::PetRename,
            18 => Self::ItemLock,
            19 => Self::Vending,
            20 => Self::PetRelease,
            _ => Self::Unspecified,
        }
    }
}

/// Source inventory containers exposed to authoritative item operations.
/// Equipment is appended to preserve the existing bag/quick wire values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ItemContainer {
    #[default]
    Unspecified = 0,
    Bag = 1,
    Quick = 2,
    Equip = 3,
    /// Source `m_CombItem`, the 32-slot life-skill/crafting container.
    Craft = 4,
    /// Source `m_PickItem`, the single item currently held by the cursor.
    Cursor = 5,
    /// Source `m_SaleItem`, the durable 8 x 8 player-vending container.
    Sale = 6,
    /// Source `m_StoreItem`, the paged warehouse container.
    Store = 7,
    /// Source `m_TradeItem`, the persisted 24-slot direct-trade container.
    Trade = 8,
}

impl ItemContainer {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Bag,
            2 => Self::Quick,
            3 => Self::Equip,
            4 => Self::Craft,
            5 => Self::Cursor,
            6 => Self::Sale,
            7 => Self::Store,
            8 => Self::Trade,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ItemService {
    #[default]
    Unspecified = 0,
    Identify = 1,
    Repair = 2,
}

impl ItemService {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Identify,
            2 => Self::Repair,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ItemCommand {
    #[default]
    Unspecified = 0,
    Bind = 1,
    RenamePet = 2,
    Lock = 3,
    Unlock = 4,
    ReleasePet = 5,
    /// Item-menu 销毁 (ItemMenu.cpp:110-122, GameMain.cpp:14143-14163).
    Destroy = 6,
}

impl ItemCommand {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Bind,
            2 => Self::RenamePet,
            3 => Self::Lock,
            4 => Self::Unlock,
            5 => Self::ReleasePet,
            6 => Self::Destroy,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum VendingCommand {
    #[default]
    Unspecified = 0,
    SetAdvertisement = 1,
    Start = 2,
    Stop = 3,
    View = 4,
    SetPrice = 5,
    Buy = 6,
    ViewWords = 7,
    PostWord = 8,
    DeleteWord = 9,
}

impl VendingCommand {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::SetAdvertisement,
            2 => Self::Start,
            3 => Self::Stop,
            4 => Self::View,
            5 => Self::SetPrice,
            6 => Self::Buy,
            7 => Self::ViewWords,
            8 => Self::PostWord,
            9 => Self::DeleteWord,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum TradeCommand {
    #[default]
    Unspecified = 0,
    Request = 1,
    Accept = 2,
    Decline = 3,
    AddItem = 4,
    RemoveItem = 5,
    SetGold = 6,
    Lock = 7,
    Unlock = 8,
    Confirm = 9,
    Cancel = 10,
}

impl TradeCommand {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Request,
            2 => Self::Accept,
            3 => Self::Decline,
            4 => Self::AddItem,
            5 => Self::RemoveItem,
            6 => Self::SetGold,
            7 => Self::Lock,
            8 => Self::Unlock,
            9 => Self::Confirm,
            10 => Self::Cancel,
            _ => Self::Unspecified,
        }
    }
}

/// Stable dispatch order from `TMainForm::GetLiveSkill`/`CombinItem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum CraftOperation {
    MakeHat = 0,
    MakeBracer = 1,
    MakeClothes = 2,
    MakeShoes = 3,
    MakeWeapon = 4,
    Cook = 5,
    Brew = 6,
    MakeMedicine = 7,
    MakePill = 8,
    Combine = 9,
    Decompose = 10,
    Epurate = 11,
    Enchase = 12,
    Bind = 13,
    Refine = 14,
    Sublime = 15,
    RevivePet = 16,
    TamePet = 17,
    Repair = 18,
    Identify = 19,
    Destroy = 20,
}

impl CraftOperation {
    pub const ALL: [Self; 21] = [
        Self::MakeHat,
        Self::MakeBracer,
        Self::MakeClothes,
        Self::MakeShoes,
        Self::MakeWeapon,
        Self::Cook,
        Self::Brew,
        Self::MakeMedicine,
        Self::MakePill,
        Self::Combine,
        Self::Decompose,
        Self::Epurate,
        Self::Enchase,
        Self::Bind,
        Self::Refine,
        Self::Sublime,
        Self::RevivePet,
        Self::TamePet,
        Self::Repair,
        Self::Identify,
        Self::Destroy,
    ];

    pub fn from_u8(value: u8) -> Option<Self> {
        Self::ALL.get(usize::from(value)).copied()
    }

    pub fn from_source_name(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|operation| operation.source_name() == value)
    }

    pub const fn source_name(self) -> &'static str {
        match self {
            Self::MakeHat => "造帽子",
            Self::MakeBracer => "造护腕",
            Self::MakeClothes => "造衣物",
            Self::MakeShoes => "制造鞋",
            Self::MakeWeapon => "造武器",
            Self::Cook => "烹饪",
            Self::Brew => "酿酒",
            Self::MakeMedicine => "制药",
            Self::MakePill => "炼丹",
            Self::Combine => crate::tr!("合成"),
            Self::Decompose => crate::tr!("分解"),
            Self::Epurate => crate::tr!("精炼"),
            Self::Enchase => crate::tr!("镶嵌"),
            Self::Bind => crate::tr!("认主"),
            Self::Refine => crate::tr!("炼化"),
            Self::Sublime => crate::tr!("升华"),
            Self::RevivePet => "复活",
            Self::TamePet => crate::tr!("驯化"),
            Self::Repair => crate::tr!("修理"),
            Self::Identify => crate::tr!("鉴定"),
            Self::Destroy => crate::tr!("销毁"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum CraftPhase {
    #[default]
    Unspecified = 0,
    Pending = 1,
    Completed = 2,
    /// KmCombined::EnhanceItem's 确定/取消 box (Combined.cpp:1299-1319): open
    /// the 生活技能 window and, when `reason` is non-empty, ask it. OK sends
    /// `C2sCraft { action: 21 }`.
    Confirm = 3,
}

impl CraftPhase {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Pending,
            2 => Self::Completed,
            3 => Self::Confirm,
            _ => Self::Unspecified,
        }
    }
}

/// Source shop families. Normal shops spend carried gold; the selected
/// 藏珍阁 path spends character item-gold (元宝).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum ShopKind {
    #[default]
    Unspecified = 0,
    Normal = 1,
    Cash = 2,
}

impl ShopKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Normal,
            2 => Self::Cash,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum ShopCurrency {
    #[default]
    Unspecified = 0,
    Gold = 1,
    ItemGold = 2,
}

impl ShopCurrency {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Gold,
            2 => Self::ItemGold,
            _ => Self::Unspecified,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ShopItemView {
    pub item_id: String,
    pub item_name: String,
    pub unit_price: u64,
    pub currency: ShopCurrency,
    /// The selected lists have unlimited stock and therefore use -1.
    pub stock: i32,
    /// False preserves source entries displayed by the client but rejected by
    /// server ItemList/ShopItem authority.
    pub available: bool,
    pub hud_x: i32,
    pub hud_y: i32,
    pub configured_quantity: u16,
    /// 藏珍阁 rows only: the delivered item's `ShopItem.txt` attributes
    /// (`KmItemShop::LoadItem`); zero/`Unspecified` on NPC-shop rows.
    pub item_class: i32,
    pub quality: i32,
    pub wu_xing: crate::wu_xing::WuXing,
    pub bound: bool,
    pub appearance_flags: u32,
    /// Local calendar day the delivered item lasts through, 0 = no expiry.
    pub expires_at_day: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VendingListing {
    pub slot: u8,
    pub item: ItemSlot,
    pub unit_price: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VendingWord {
    pub author: String,
    pub word: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TradeOfferItem {
    pub slot: u8,
    pub item: ItemSlot,
}

/// Outcome of one authoritative action decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum ActionResultKind {
    #[default]
    Unspecified = 0,
    Accepted = 1,
    Rejected = 2,
    Hit = 3,
    Miss = 4,
    Killed = 5,
}

impl ActionResultKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Accepted,
            2 => Self::Rejected,
            3 => Self::Hit,
            4 => Self::Miss,
            5 => Self::Killed,
            _ => Self::Unspecified,
        }
    }
}

/// Authoritative browser presentation boundary for one released source magic
/// object graph. Values are append-only on every production transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum SkillPresentationKind {
    #[default]
    Unspecified = 0,
    Released = 1,
    Retired = 2,
    ActorEffect = 3,
    Preparing = 4,
    Cancelled = 5,
}

impl SkillPresentationKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Released,
            2 => Self::Retired,
            3 => Self::ActorEffect,
            4 => Self::Preparing,
            5 => Self::Cancelled,
            _ => Self::Unspecified,
        }
    }
}

/// Ephemeral source task presentation delivered to every connected current-map
/// subscriber. It is intentionally distinct from combat `SkillPresentation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum MapPresentationKind {
    #[default]
    Unspecified = 0,
    SelfAttachedEffect = 1,
    WeatherLayer = 2,
}

impl MapPresentationKind {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::SelfAttachedEffect,
            2 => Self::WeatherLayer,
            _ => Self::Unspecified,
        }
    }
}

/// Private selected-client window command emitted by source task hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum TaskPanelKind {
    #[default]
    Unspecified = 0,
    Shop = 1,
    Store = 2,
    TopTen = 3,
    Equipment = 4,
    Help = 5,
    Revive = 6,
    RevivePet = 7,
    TamePet = 8,
}

impl TaskPanelKind {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Shop,
            2 => Self::Store,
            3 => Self::TopTen,
            4 => Self::Equipment,
            5 => Self::Help,
            6 => Self::Revive,
            7 => Self::RevivePet,
            8 => Self::TamePet,
            _ => Self::Unspecified,
        }
    }
}

/// Player name colour from ascension level (飞升 m_Class).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum AscClass {
    #[default]
    Mortal = 0,
    First = 1,
    Second = 2,
    Third = 3,
    Fourth = 4,
    Fifth = 5,
}

/// Ascension path choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum AscPath {
    #[default]
    None = 0,
    Immortal = 1, // 修仙
    Demon = 2,    // 修魔
}

impl ItemSlot {
    /// Echoed only for optimistic concurrency. The durable item number stays server-side.
    pub fn discard_guard(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        if self.name.is_empty() {
            return 0;
        }
        let mut h = DefaultHasher::new();
        (
            self.source_instance_id,
            &self.name,
            self.quantity,
            self.enchant,
            self.bound,
            self.quality,
            self.wear,
            self.gem_count,
            self.item_class,
            self.appearance_flags,
        )
            .hash(&mut h);
        h.finish().max(1)
    }
}

// ── Item slot ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemSlot {
    /// Durable server-side counterpart of the source item's randomized
    /// `m_Name`. It is intentionally omitted from the browser item protocol:
    /// web commands address authoritative slots, while persistence and
    /// traversal metadata use this identity to distinguish equal stacks.
    #[serde(default)]
    pub source_instance_id: u64,
    pub name: String,
    pub quantity: u16,
    pub enchant: u8,
    /// Bound to owner via 认主; cannot be traded.
    pub bound: bool,
    /// Original item kind (`ITEM_TASK=14`, `ITEM_OBJ=15`, etc.).
    #[serde(default)]
    pub kind: u8,
    /// Current durability. Zero also covers source-indestructible items.
    #[serde(default)]
    pub wear: i32,
    /// Maximum durability used by percentage death penalties.
    #[serde(default)]
    pub wear_max: i32,
    /// Exact source `m_Date` semantics represented as a local calendar day
    /// since 1970-01-01. Zero means no expiry; the item expires only when this
    /// day is strictly earlier than the server's current local day.
    #[serde(default)]
    pub expires_at_day: i32,
    /// Original per-instance `m_Class` and `m_Quality` merge keys.
    #[serde(default)]
    pub item_class: i32,
    #[serde(default)]
    pub quality: i32,
    /// Original `m_IbFlag` (藏珍阁/cash-shop provenance).
    #[serde(default)]
    pub cash_shop: bool,
    /// Per-instance source `m_WuXing`. `None` represents source value zero.
    #[serde(default)]
    pub wu_xing: WuXing,
    /// Source `m_AppeFlag`; bits gate enhanced/restored/fetched/supplemental
    /// stats exactly as they do in `GetSpcState`.
    #[serde(default)]
    pub appearance_flags: u32,
    /// Number of inserted gems (`m_Gem`).
    #[serde(default)]
    pub gem_count: u8,
    #[serde(default)]
    pub pet_name: String,
    #[serde(default)]
    pub pet_level: u8,
    #[serde(default)]
    pub pet_exp: i64,
    #[serde(default)]
    pub pet_life: i32,
    #[serde(default)]
    pub pet_faith: i32,
    /// Source `KsItem::m_UserCost`; non-zero only for a priced stall listing.
    #[serde(default)]
    pub sale_price: u64,
    /// Source `KsItem::m_Hurt` (saved as `伤害`): damage accumulated toward the
    /// next one-point durability loss in `SubWeaponWear`/`SubEquipWear`.
    /// Older saves omit it and load as zero.
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub hurt: i32,
    /// Permanent uncapped stackable gem inlays (equipment & mounts).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inlay_stacks: Vec<crate::equipment_progression::InlayStack>,
    /// Permanent 洗练 lines (2 for 仙器, 3 for 神器).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refine_lines: Vec<crate::equipment_progression::RefineLine>,
    /// Retired 灵泉值 point pool (batch 2). Read only so a load can migrate
    /// it into [`Self::pet_spring_expires_day`]; never written back non-zero.
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub pet_spring: u16,
    /// 灵泉 timed buff on a pet item (design §8.4, 2026-11-19 change): the
    /// local calendar day it lasts through, with the source `m_Date`
    /// semantics of [`Self::expires_at_day`] (0 = none; active while the
    /// current local day is not past it). Stays on the pet.
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub pet_spring_expires_day: i32,
    /// 宠物资质 level (0 = none, 1–10), a percentage bonus on pet stats.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub pet_aptitude: u8,
    /// 坐骑升阶 (0 = none, 1–10), a flat stat bonus on the mount item.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub mount_tier: u8,
    /// XLQY 3.0 stable item unique ID (replaces fragile 0..199 slot indexing).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub item_uid: u64,
    /// XLQY 3.0 exact Unix millisecond expiry for timed bag items (0 = permanent).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub expires_at_ms: u64,
    /// The special attributes a 3.0 mount or piece of equipment dropped with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub innate_affixes: Vec<crate::v3::equipment::V3Affix>,
    /// The direction (`破军` …) and strength of the 24 h enchantment.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub v3_enchant_id: String,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub v3_enchant_value: i32,
    /// XLQY 3.0 active 24h enchant display label (e.g. "破军（攻/暴） +16%").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub v3_enchant_label: String,
    /// XLQY 3.0 exact Unix millisecond expiry of the 24h enchant (0 = none).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub v3_enchant_expires_ms: u64,
    /// Live computed remaining 24h enchant seconds sent over the wire.
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub v3_enchant_remaining_secs: u64,
}

fn is_zero_u64(value: &u64) -> bool {
    *value == 0
}

fn is_zero_u16(value: &u16) -> bool {
    *value == 0
}

fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

fn is_zero_i32(value: &i32) -> bool {
    *value == 0
}

fn default_sale_ad() -> String {
    crate::tr!("物美价廉").to_string()
}

impl Default for ItemSlot {
    fn default() -> Self {
        Self {
            source_instance_id: 0,
            name: String::new(),
            quantity: 0,
            enchant: 0,
            bound: false,
            kind: 0,
            wear: 0,
            wear_max: 0,
            expires_at_day: 0,
            item_class: 0,
            quality: 0,
            cash_shop: false,
            wu_xing: WuXing::None,
            appearance_flags: 0,
            gem_count: 0,
            pet_name: String::new(),
            pet_level: 0,
            pet_exp: 0,
            pet_life: 0,
            pet_faith: 0,
            sale_price: 0,
            hurt: 0,
            inlay_stacks: Vec::new(),
            refine_lines: Vec::new(),
            pet_spring: 0,
            pet_spring_expires_day: 0,
            pet_aptitude: 0,
            mount_tier: 0,
            item_uid: 0,
            expires_at_ms: 0,
            innate_affixes: Vec::new(),
            v3_enchant_id: String::new(),
            v3_enchant_value: 0,
            v3_enchant_label: String::new(),
            v3_enchant_expires_ms: 0,
            v3_enchant_remaining_secs: 0,
        }
    }
}

// ── Inventory ─────────────────────────────────────────────────────────────────
// Equipment slot map (from character.md §Equipment Panel):
//   0=头戴 1=佩饰 2=戒指1 3=戒指2 4=腕戴 5=身穿 6=脚穿 7=武器 8=坐骑 9=宠物

/// Per-slot stack cap for stackable items. Deliberately raised from the original
/// source's 100 to 10000 (product decision). `u16` holds it (max 65535). This is
/// the single source of truth; the server's `SOURCE_STACK_LIMIT` aliases it.
pub const ITEM_STACK_LIMIT: u16 = 10_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Inventory {
    /// In-process source NM_SPC_GET_ITEM receipts, never storage or wire data.
    /// Cloned transaction inventories keep IDs so rollback/publication can
    /// discard or deduplicate the exact grant without comparing slot diffs.
    #[serde(skip)]
    pub source_item_receipts: Vec<SourceItemReceipt>,
    /// Session-only mirror consulted by `RecvSpcGetItem` overflow handling;
    /// never storage or wire data. See [`SourceReceiptContext`].
    #[serde(skip)]
    pub source_receipt_context: SourceReceiptContext,
    /// 10 equipment slots; None = empty.
    pub equip: Shared<SlotPages>,
    /// 1000 product bag slots; the client presents these as 25 source-shaped
    /// 8×5 pages. None = empty.
    #[serde(
        serialize_with = "crate::slot_pages::serialize_sparse",
        deserialize_with = "crate::slot_pages::deserialize_sparse"
    )]
    pub bag: Shared<SlotPages>,
    /// 5 quick-item hotkey slots (`KmStatus::Init(..., 1, 5)`).
    pub quick: Shared<SlotPages>,
    /// Exact `m_CarryItem` linked-list traversal order, expressed as durable
    /// item identities rather than visual slot indices.
    #[serde(default)]
    pub bag_traversal_order: Shared<Vec<u64>>,
    /// Exact `m_QuickItem` linked-list traversal order.
    #[serde(default)]
    pub quick_traversal_order: Shared<Vec<u64>>,
    /// Monotonic allocator for identities created inside this inventory.
    #[serde(default = "default_next_source_instance_id")]
    pub next_source_instance_id: u64,
    /// 32 persisted source life-skill slots (`m_CombItem`).
    #[serde(default = "default_craft_slots")]
    pub craft: Shared<SlotPages>,
    /// Exact `m_CombItem` linked-list order: new nodes are appended with
    /// `AddTail` (GameMain.cpp:3028, 14862) and 分解/精炼/升级 take the list
    /// head. Older saves lack it and fall back to visual slot order.
    #[serde(default)]
    pub craft_traversal_order: Shared<Vec<u64>>,
    /// Single source cursor-held item (`m_PickItem`).
    #[serde(default)]
    pub cursor: Option<ItemSlot>,
    /// Older server-side `KsSpc::m_PickItem` nodes hidden when a later
    /// `NM_SPC_GET_ITEM` overwrites the Windows client's single cursor
    /// pointer. The source server keeps these nodes in insertion order even
    /// though the client can no longer address them until `SavePickItem`.
    /// Box only the list header so adding this source-only, potentially
    /// unbounded queue does not inflate every `PlayerState` copied through
    /// authenticated async transaction futures. `Box<Vec<_>>` is serde
    /// transparent, preserving the existing JSON array representation.
    #[serde(default)]
    pub pending_pick_items: Shared<Vec<ItemSlot>>,
    /// 64 persisted source player-vending slots (`m_SaleItem`).
    #[serde(default = "default_sale_slots")]
    pub sale: Shared<SlotPages>,
    /// 2000 persisted warehouse slots (`m_StoreItem`).
    #[serde(default = "default_store_slots")]
    #[serde(
        serialize_with = "crate::slot_pages::serialize_sparse",
        deserialize_with = "crate::slot_pages::deserialize_sparse"
    )]
    pub store: Shared<SlotPages>,
    /// 24 persisted source direct-trade slots (`m_TradeItem`).
    #[serde(default = "default_trade_slots")]
    pub trade: Shared<SlotPages>,
}

fn default_craft_slots() -> Shared<SlotPages> {
    SlotPages::empty(Inventory::CRAFT_SLOTS).into()
}

const fn default_next_source_instance_id() -> u64 {
    1
}

fn default_sale_slots() -> Shared<SlotPages> {
    SlotPages::empty(Inventory::SALE_SLOTS).into()
}

fn default_store_slots() -> Shared<SlotPages> {
    SlotPages::empty(Inventory::STORE_SLOTS).into()
}

fn default_trade_slots() -> Shared<SlotPages> {
    SlotPages::empty(Inventory::TRADE_SLOTS).into()
}

impl Default for Inventory {
    fn default() -> Self {
        Inventory {
            source_item_receipts: Vec::new(),
            source_receipt_context: SourceReceiptContext::default(),
            equip: SlotPages::empty(10).into(),
            bag: SlotPages::empty(Inventory::BAG_SLOTS).into(),
            quick: SlotPages::empty(5).into(),
            bag_traversal_order: Vec::new().into(),
            quick_traversal_order: Vec::new().into(),
            next_source_instance_id: default_next_source_instance_id(),
            craft: default_craft_slots(),
            craft_traversal_order: Vec::new().into(),
            cursor: None,
            pending_pick_items: Shared::default(),
            sale: default_sale_slots(),
            store: default_store_slots(),
            trade: default_trade_slots(),
        }
    }
}

/// Owner-session state the Windows client and server consult when a new
/// `NM_SPC_GET_ITEM` node can neither merge nor be placed in the carry bag.
///
/// `GameMain.cpp RecvSpcGetItem` sends `销毁物品` while `AutoForm->IsRunning()`;
/// the server's `DestroyItem` refuses under `m_ItemLock`. The owning session
/// refreshes this mirror before each event it processes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SourceReceiptContext {
    /// `AutoForm->IsRunning()`: the assistant runtime is not idle.
    pub assistant_running: bool,
    /// `KsSpc::m_ItemLock`.
    pub item_lock: bool,
    /// Why the runtime last stopped (日志 停止挂机 line); `None` while it
    /// runs or when no reason is known.
    pub assistant_stop_reason: AssistantRuntimeStopReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceItemReceipt {
    pub id: u64,
    pub name: String,
    pub quantity: u64,
}

impl Inventory {
    pub const EQUIP_SLOTS: usize = 10;
    pub const BAG_PAGE_SLOTS: usize = 40;
    /// Old saves are extended with empty slots, never repacked on load.
    pub const BAG_PAGES: usize = 25;
    pub const BAG_SLOTS: usize = Self::BAG_PAGE_SLOTS * Self::BAG_PAGES;
    pub const QUICK_SLOTS: usize = 5;
    pub const CRAFT_SLOTS: usize = 32;
    pub const SALE_SLOTS: usize = 64;
    pub const STORE_SLOTS: usize = 2000;
    pub const STORE_BATCH_LIMIT: usize = 40;
    pub const TRADE_SLOTS: usize = 24;

    fn occupied_source_ids(&self) -> impl Iterator<Item = u64> + '_ {
        [
            &self.equip,
            &self.bag,
            &self.quick,
            &self.craft,
            &self.sale,
            &self.store,
            &self.trade,
        ]
        .into_iter()
        .flat_map(|s| s.items())
        .chain(self.pending_pick_items.iter())
        .chain(self.cursor.iter())
        .map(|item| item.source_instance_id)
        .filter(|id| *id != 0)
    }

    fn allocate_source_instance_id(next: &mut u64, used: &std::collections::HashSet<u64>) -> u64 {
        let start = (*next).max(1);
        let id = (start..=u64::MAX)
            .chain(1..start)
            .find(|candidate| !used.contains(candidate))
            .expect("an in-memory inventory cannot exhaust every u64 item identity");
        *next = id.checked_add(1).unwrap_or(1);
        id
    }

    fn normalize_ids(
        slots: &mut Shared<SlotPages>,
        next: &mut u64,
        used: &mut std::collections::HashSet<u64>,
    ) -> bool {
        let mut repair = Vec::new();
        for (i, item) in slots.occupied() {
            if item.source_instance_id == 0 || !used.insert(item.source_instance_id) {
                let id = Self::allocate_source_instance_id(next, used);
                used.insert(id);
                repair.push((i, id));
            }
        }
        for &(i, id) in &repair {
            slots[i].as_mut().unwrap().source_instance_id = id;
        }
        !repair.is_empty()
    }

    fn normalize_slot_id(
        slot: &mut Option<ItemSlot>,
        next: &mut u64,
        used: &mut std::collections::HashSet<u64>,
    ) -> bool {
        let Some(item) = slot.as_mut() else {
            return false;
        };
        if item.source_instance_id != 0 && used.insert(item.source_instance_id) {
            return false;
        }
        let id = Self::allocate_source_instance_id(next, used);
        item.source_instance_id = id;
        used.insert(id);
        true
    }

    fn order_matches(slots: &SlotPages, order: &[u64]) -> bool {
        let mut remaining = std::collections::HashSet::with_capacity(order.len());
        remaining.extend(slots.items().map(|it| it.source_instance_id));
        remaining.len() == order.len() && order.iter().all(|id| remaining.remove(id))
    }

    fn normalize_container_order(slots: &SlotPages, order: &mut Shared<Vec<u64>>) -> bool {
        if Self::order_matches(slots, order) {
            return false;
        }
        let mut missing: std::collections::HashSet<_> =
            slots.items().map(|it| it.source_instance_id).collect();
        order.retain(|id| missing.remove(id));
        order.extend(
            slots
                .items()
                .map(|it| it.source_instance_id)
                .filter(|id| missing.contains(id)),
        );
        true
    }

    /// Repair old or partially written inventory order without inventing
    /// historical movement. Existing valid positions survive; missing
    /// occupied stacks append in visual slot order as a deterministic
    /// migration fallback.
    pub fn normalize_source_item_order(&mut self) -> bool {
        let max_id = self.occupied_source_ids().max().unwrap_or(0);
        let minimum_next = max_id.checked_add(1).unwrap_or(1);
        let mut changed = false;
        if self.next_source_instance_id == 0
            || (max_id != u64::MAX && self.next_source_instance_id < minimum_next)
        {
            self.next_source_instance_id = minimum_next;
            changed = true;
        }

        let mut used = std::collections::HashSet::new();
        changed |= Self::normalize_ids(
            &mut self.equip,
            &mut self.next_source_instance_id,
            &mut used,
        );
        changed |= Self::normalize_ids(&mut self.bag, &mut self.next_source_instance_id, &mut used);
        changed |= Self::normalize_ids(
            &mut self.quick,
            &mut self.next_source_instance_id,
            &mut used,
        );
        changed |= Self::normalize_ids(
            &mut self.craft,
            &mut self.next_source_instance_id,
            &mut used,
        );
        changed |= Self::normalize_slot_id(
            &mut self.cursor,
            &mut self.next_source_instance_id,
            &mut used,
        );
        for item in self.pending_pick_items.iter_mut() {
            if item.source_instance_id != 0 && used.insert(item.source_instance_id) {
                continue;
            }
            let id = Self::allocate_source_instance_id(&mut self.next_source_instance_id, &used);
            item.source_instance_id = id;
            used.insert(id);
            changed = true;
        }
        changed |=
            Self::normalize_ids(&mut self.sale, &mut self.next_source_instance_id, &mut used);
        changed |= Self::normalize_ids(
            &mut self.store,
            &mut self.next_source_instance_id,
            &mut used,
        );
        changed |= Self::normalize_ids(
            &mut self.trade,
            &mut self.next_source_instance_id,
            &mut used,
        );

        changed |= Self::normalize_container_order(&self.bag, &mut self.bag_traversal_order);
        changed |= Self::normalize_container_order(&self.quick, &mut self.quick_traversal_order);
        changed |= Self::normalize_container_order(&self.craft, &mut self.craft_traversal_order);
        changed
    }

    /// Pure read-only check equivalent to `!self.clone().normalize_source_item_order()`,
    /// without cloning `Inventory` or triggering `Shared::deref_mut` (`Arc::make_mut`).
    pub fn source_item_order_normalized(&self) -> bool {
        let max_id = self.occupied_source_ids().max().unwrap_or(0);
        let minimum_next = max_id.checked_add(1).unwrap_or(1);
        if self.next_source_instance_id == 0
            || (max_id != u64::MAX && self.next_source_instance_id < minimum_next)
        {
            return false;
        }
        let mut used = std::collections::HashSet::new();
        for item in [
            &self.equip,
            &self.bag,
            &self.quick,
            &self.craft,
            &self.sale,
            &self.store,
            &self.trade,
        ]
        .into_iter()
        .flat_map(|s| s.items())
        .chain(self.cursor.iter())
        .chain(self.pending_pick_items.iter())
        {
            if item.source_instance_id == 0 || !used.insert(item.source_instance_id) {
                return false;
            }
        }
        Self::order_matches(&self.bag, &self.bag_traversal_order)
            && Self::order_matches(&self.quick, &self.quick_traversal_order)
            && Self::order_matches(&self.craft, &self.craft_traversal_order)
    }

    pub fn has_source_item_order(&self) -> bool {
        self.source_item_order_normalized()
    }

    fn ordered_indices(slots: &SlotPages, order: &[u64]) -> Vec<usize> {
        // Script snapshots visit every online bag repeatedly. An absent
        // traversal or fewer than two items cannot reorder visual slots.
        let mut occupied = slots.occupied().map(|(index, _)| index);
        if order.is_empty() {
            return occupied.collect();
        }
        let Some(only) = occupied.next() else {
            return Vec::new();
        };
        if occupied.next().is_none() {
            return vec![only];
        }

        // Pop the first still unvisited occurrence for each id, even for
        // legacy data with duplicate ids. Append all others in visual order.
        let mut first = std::collections::HashMap::with_capacity(order.len());
        let mut following = vec![None; slots.len()];
        for (i, item) in slots.occupied().rev() {
            following[i] = first.insert(item.source_instance_id, i);
        }
        let mut visited = vec![false; slots.len()];
        let mut indices = Vec::with_capacity(first.len());
        for id in order.iter().copied().filter(|id| *id != 0) {
            if let Some(index) = first.remove(&id) {
                if let Some(next) = following[index] {
                    first.insert(id, next);
                }
                visited[index] = true;
                indices.push(index);
            }
        }
        indices.extend(slots.occupied().map(|(i, _)| i).filter(|&i| !visited[i]));
        indices
    }

    /// Current carry traversal. Invalid/legacy metadata is projected with the
    /// same retain-valid-then-append fallback used by migration.
    pub fn source_ordered_bag_indices(&self) -> Vec<usize> {
        Self::ordered_indices(&self.bag, &self.bag_traversal_order)
    }

    pub fn source_ordered_quick_indices(&self) -> Vec<usize> {
        Self::ordered_indices(&self.quick, &self.quick_traversal_order)
    }

    /// Current `m_CombItem` traversal (head first).
    pub fn source_ordered_craft_indices(&self) -> Vec<usize> {
        Self::ordered_indices(&self.craft, &self.craft_traversal_order)
    }

    /// `m_CombItem.GetHead()`: the earliest-inserted occupied craft slot,
    /// not the lowest slot index.
    pub fn first_craft_index(&self) -> Option<usize> {
        self.source_ordered_craft_indices().into_iter().next()
    }

    pub fn source_ordered_indices(&self, container: ItemContainer) -> Vec<usize> {
        match container {
            ItemContainer::Bag => self.source_ordered_bag_indices(),
            ItemContainer::Quick => self.source_ordered_quick_indices(),
            ItemContainer::Craft => self.source_ordered_craft_indices(),
            _ => Vec::new(),
        }
    }

    /// Assign an identity to a newly adopted item while preserving a
    /// nonconflicting source identity carried across containers or owners.
    pub fn prepare_source_item_for_insert(&mut self, item: &mut ItemSlot) {
        self.normalize_source_item_order();
        let used: std::collections::HashSet<_> = self.occupied_source_ids().collect();
        if item.source_instance_id == 0 || used.contains(&item.source_instance_id) {
            item.source_instance_id =
                Self::allocate_source_instance_id(&mut self.next_source_instance_id, &used);
        } else if item.source_instance_id >= self.next_source_instance_id {
            self.next_source_instance_id = item.source_instance_id.checked_add(1).unwrap_or(1);
        }
    }

    /// Whether an item with this number may be inserted as it is into an
    /// inventory whose order is normalized: [`Self::prepare_source_item_for_insert`]
    /// would change nothing.
    pub fn source_item_number_is_free(&self, source_instance_id: u64) -> bool {
        (1..self.next_source_instance_id).contains(&source_instance_id)
            && self
                .occupied_source_ids()
                .all(|used| used != source_instance_id)
    }

    /// Remove one identity from the source-visible carry/quick/craft list order.
    pub fn note_source_item_removed(&mut self, source_instance_id: u64) {
        if source_instance_id == 0 {
            return;
        }
        self.bag_traversal_order
            .retain(|candidate| *candidate != source_instance_id);
        self.quick_traversal_order
            .retain(|candidate| *candidate != source_instance_id);
        self.craft_traversal_order
            .retain(|candidate| *candidate != source_instance_id);
    }

    /// Append an inserted node to the exact destination list tail.
    pub fn note_source_item_appended(&mut self, container: ItemContainer, source_instance_id: u64) {
        if source_instance_id == 0 {
            return;
        }
        self.note_source_item_removed(source_instance_id);
        match container {
            ItemContainer::Bag => self.bag_traversal_order.push(source_instance_id),
            ItemContainer::Quick => self.quick_traversal_order.push(source_instance_id),
            ItemContainer::Craft => self.craft_traversal_order.push(source_instance_id),
            _ => {}
        }
    }

    /// Extend historical saves to the source geometry without ever silently
    /// discarding an overlong/corrupt container.
    pub fn normalize_source_geometry(&mut self) -> bool {
        let before = (
            self.equip.len(),
            self.bag.len(),
            self.quick.len(),
            self.craft.len(),
            self.sale.len(),
            self.store.len(),
            self.trade.len(),
        );
        if self.equip.len() < Self::EQUIP_SLOTS {
            self.equip.resize(Self::EQUIP_SLOTS, None);
        }
        if self.bag.len() < Self::BAG_SLOTS {
            self.bag.resize(Self::BAG_SLOTS, None);
        }
        if self.quick.len() < Self::QUICK_SLOTS {
            self.quick.resize(Self::QUICK_SLOTS, None);
        }
        if self.craft.len() < Self::CRAFT_SLOTS {
            self.craft.resize(Self::CRAFT_SLOTS, None);
        }
        if self.sale.len() < Self::SALE_SLOTS {
            self.sale.resize(Self::SALE_SLOTS, None);
        }
        if self.store.len() < Self::STORE_SLOTS {
            self.store.resize(Self::STORE_SLOTS, None);
        }
        if self.trade.len() < Self::TRADE_SLOTS {
            self.trade.resize(Self::TRADE_SLOTS, None);
        }
        before
            != (
                self.equip.len(),
                self.bag.len(),
                self.quick.len(),
                self.craft.len(),
                self.sale.len(),
                self.store.len(),
                self.trade.len(),
            )
    }

    pub fn has_source_geometry(&self) -> bool {
        self.equip.len() == Self::EQUIP_SLOTS
            && self.bag.len() == Self::BAG_SLOTS
            && self.quick.len() == Self::QUICK_SLOTS
            && self.craft.len() == Self::CRAFT_SLOTS
            && self.sale.len() == Self::SALE_SLOTS
            && self.store.len() == Self::STORE_SLOTS
            && self.trade.len() == Self::TRADE_SLOTS
    }

    /// Add an item to the first free bag slot. Returns true if added.
    pub fn add_to_bag(&mut self, slot: ItemSlot) -> bool {
        if slot.name.is_empty() || slot.quantity == 0 || slot.quantity > ITEM_STACK_LIMIT {
            return false;
        }
        let mut next = self.clone();
        next.normalize_source_item_order();
        // Compatibility grant path for subsystems not yet migrated to the
        // authoritative server catalogue. Keep its merge behavior fail-safe
        // and source-shaped; `server::inventory::add_to_bag` additionally
        // validates the item identity against the catalogue.
        for index in next.source_ordered_bag_indices() {
            let s = next.bag[index].as_ref().expect("ordered occupied bag slot");
            if s.kind >= 9
                && slot.kind >= 9
                && s.name == slot.name
                && s.bound == slot.bound
                && s.expires_at_day == slot.expires_at_day
                && s.item_class == slot.item_class
                && s.quality == slot.quality
                && s.quantity
                    .checked_add(slot.quantity)
                    .is_some_and(|quantity| quantity <= ITEM_STACK_LIMIT)
            {
                next.bag[index].as_mut().unwrap().quantity += slot.quantity;
                *self = next;
                return true;
            }
        }
        // Find empty slot
        let Some(index) = next.bag.iter().position(Option::is_none) else {
            return false;
        };
        let mut slot = slot;
        next.prepare_source_item_for_insert(&mut slot);
        let source_instance_id = slot.source_instance_id;
        next.bag[index] = Some(slot);
        next.note_source_item_appended(ItemContainer::Bag, source_instance_id);
        *self = next;
        true
    }

    /// Resolve the source pickup list before disconnect/reconnect persistence.
    ///
    /// `SavePickItem` removes the held node before scanning carry receivers,
    /// so an unmerged node keeps its identity and appends to the carry tail.
    /// The Windows server may append multiple nodes even though its client
    /// exposes only the newest one through a single pointer. Preserve that
    /// ordered hidden prefix. The fixed web geometry fails closed when no
    /// merge or empty visual slot exists: unplaced nodes remain durable rather
    /// than overflowing or losing an item.
    pub fn recover_source_cursor_into_bag(&mut self) -> bool {
        if self.pending_pick_items.is_empty() && self.cursor.is_none() {
            return false;
        }
        if self
            .pending_pick_items
            .iter()
            .chain(self.cursor.iter())
            .any(|item| {
                item.name.is_empty() || item.quantity == 0 || item.quantity > ITEM_STACK_LIMIT
            })
        {
            return false;
        }
        let mut next = self.clone();
        let mut pick_items = std::mem::take(&mut *next.pending_pick_items);
        if let Some(cursor) = next.cursor.take() {
            pick_items.push(cursor);
        }
        let mut remaining = Vec::new();
        let mut recovered = false;
        for item in pick_items {
            if next.add_to_bag(item.clone()) {
                recovered = true;
            } else {
                remaining.push(item);
            }
        }
        if let Some(cursor) = remaining.pop() {
            *next.pending_pick_items = remaining;
            next.cursor = Some(cursor);
        }
        *self = next;
        recovered
    }
}

#[cfg(test)]
mod inventory_order_tests {
    use super::{Inventory, ItemSlot};

    fn item(name: &str, source_instance_id: u64) -> ItemSlot {
        ItemSlot {
            source_instance_id,
            name: name.to_string(),
            quantity: 1,
            ..ItemSlot::default()
        }
    }

    fn ordered_bag_names(inventory: &Inventory) -> Vec<&str> {
        inventory
            .source_ordered_bag_indices()
            .into_iter()
            .map(|index| {
                inventory.bag[index]
                    .as_ref()
                    .expect("ordered occupied slot")
                    .name
                    .as_str()
            })
            .collect()
    }

    #[test]
    fn sparse_traversal_preserves_visual_fallback_and_duplicate_id_order() {
        let mut inventory = Inventory::default();
        inventory.bag_traversal_order = vec![0, 40, 999, 40].into();
        assert!(inventory.source_ordered_bag_indices().is_empty());
        let last = inventory.bag.len() - 1;
        inventory.bag[last] = Some(item("last", 70));
        assert_eq!(inventory.source_ordered_bag_indices(), [last]);
        inventory.bag[0] = Some(item("legacy", 0));
        inventory.bag[5] = Some(item("first", 40));
        inventory.bag[60] = Some(item("second", 40));
        assert_eq!(inventory.source_ordered_bag_indices(), [5, 60, 0, last]);
        inventory.bag_traversal_order.clear();
        assert_eq!(inventory.source_ordered_bag_indices(), [0, 5, 60, last]);
    }

    #[test]
    fn legacy_order_migration_retains_valid_nodes_then_appends_visual_fallback() {
        let mut inventory = Inventory::default();
        inventory.bag[7] = Some(item("head", 40));
        inventory.bag[1] = Some(item("missing-low-slot", 20));
        inventory.bag[3] = Some(item("missing-identity", 0));
        inventory.bag_traversal_order = vec![40, 999, 40].into();
        inventory.quick[4] = Some(item("duplicate-cross-container", 20));

        assert!(inventory.normalize_source_item_order());
        assert_eq!(
            ordered_bag_names(&inventory),
            ["head", "missing-low-slot", "missing-identity"],
        );
        assert_eq!(inventory.bag_traversal_order[0], 40);
        assert_eq!(inventory.bag_traversal_order[1], 20);
        assert_ne!(inventory.bag[3].as_ref().unwrap().source_instance_id, 0,);
        assert_ne!(
            inventory.quick[4].as_ref().unwrap().source_instance_id,
            20,
            "one durable identity cannot address two source nodes",
        );
        assert!(inventory.has_source_item_order());
        assert!(!inventory.normalize_source_item_order());
    }

    #[test]
    fn legacy_save_without_craft_order_uses_visual_slot_order() {
        // Arrange: a pre-CR3 save has no `craft_traversal_order` field.
        let mut inventory = Inventory::default();
        inventory.craft[5] = Some(item("later-slot", 50));
        inventory.craft[2] = Some(item("lower-slot", 20));
        let mut value = serde_json::to_value(&inventory).unwrap();
        value
            .as_object_mut()
            .unwrap()
            .remove("craft_traversal_order");

        // Act
        let mut loaded: Inventory = serde_json::from_value(value).unwrap();
        loaded.normalize_source_item_order();

        // Assert
        assert_eq!(loaded.craft_traversal_order, [20, 50]);
        assert_eq!(loaded.first_craft_index(), Some(2));
    }

    #[test]
    fn craft_order_survives_a_save_round_trip() {
        // Arrange: the higher slot was inserted first.
        let mut inventory = Inventory::default();
        inventory.craft[0] = Some(item("newer", 10));
        inventory.craft[3] = Some(item("older", 30));
        inventory.craft_traversal_order = vec![30, 10].into();

        // Act
        let json = serde_json::to_string(&inventory).unwrap();
        let mut loaded: Inventory = serde_json::from_str(&json).unwrap();
        loaded.normalize_source_item_order();

        // Assert
        assert_eq!(loaded.craft_traversal_order, [30, 10]);
        assert_eq!(loaded.first_craft_index(), Some(3));
    }

    #[test]
    fn rejected_compatibility_grant_does_not_migrate_or_reorder_the_caller() {
        let mut inventory = Inventory::default();
        for (index, slot) in inventory.bag.iter_mut().enumerate() {
            *slot = Some(item(&format!("full-{index}"), 0));
        }
        let before = inventory.clone();

        assert!(!inventory.add_to_bag(ItemSlot {
            name: "new".into(),
            quantity: 1,
            kind: 11,
            ..ItemSlot::default()
        }));
        assert_eq!(inventory.bag, before.bag);
        assert_eq!(inventory.bag_traversal_order, before.bag_traversal_order);
        assert_eq!(
            inventory.next_source_instance_id,
            before.next_source_instance_id
        );
    }

    #[test]
    fn cursor_recovery_appends_or_merges_without_item_loss() {
        let mut inventory = Inventory::default();
        inventory.bag[20] = Some(ItemSlot {
            source_instance_id: 20,
            name: "药草".into(),
            quantity: 90,
            kind: 11,
            ..ItemSlot::default()
        });
        inventory.bag[0] = Some(ItemSlot {
            source_instance_id: 10,
            name: "别物".into(),
            quantity: 1,
            ..ItemSlot::default()
        });
        inventory.bag_traversal_order = vec![20, 10].into();
        inventory.cursor = Some(ItemSlot {
            source_instance_id: 30,
            name: "药草".into(),
            quantity: 10,
            kind: 11,
            ..ItemSlot::default()
        });
        inventory.next_source_instance_id = 31;

        assert!(inventory.recover_source_cursor_into_bag());
        assert!(inventory.cursor.is_none());
        assert_eq!(inventory.bag[20].as_ref().unwrap().quantity, 100);
        assert_eq!(inventory.bag_traversal_order, [20, 10]);

        inventory.cursor = Some(ItemSlot {
            source_instance_id: 31,
            name: "新物".into(),
            quantity: 1,
            ..ItemSlot::default()
        });
        assert!(inventory.recover_source_cursor_into_bag());
        assert!(inventory.cursor.is_none());
        assert_eq!(
            inventory.bag_traversal_order,
            [20, 10, 31],
            "an unmerged held node returns at the source carry tail",
        );
    }

    #[test]
    fn full_bag_cursor_recovery_fails_closed_without_migration_or_loss() {
        let mut inventory = Inventory::default();
        for (index, slot) in inventory.bag.iter_mut().enumerate() {
            *slot = Some(item(&format!("full-{index}"), 0));
        }
        inventory.cursor = Some(item("held", 0));
        let before = serde_json::to_value(&inventory).unwrap();

        assert!(!inventory.recover_source_cursor_into_bag());
        assert_eq!(serde_json::to_value(&inventory).unwrap(), before);
    }
}

// ── Skill entry ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillEntry {
    /// Stable selected-source catalogue path (for example `儒家/电系/015`).
    ///
    /// Saves written before schema v6 contain only `name`; the authoritative
    /// session boundary resolves that legacy alias before the character is
    /// admitted. Runtime code must use this identity for template lookup and
    /// retain `name` only for display and exact-name task-script semantics.
    #[serde(default)]
    pub skill_id: String,
    pub name: String,
    pub level: u8,
    /// Source life-skill proficiency (`KsSkill::m_Exp`).
    #[serde(default)]
    pub exp: i32,
    /// Remaining source server cooldown in seconds (`KsSkill::m_Timer`).
    pub cooldown_ticks: u16,
}

/// Connection-local source crafting timer and selected operation.
#[derive(Debug, Clone, Default)]
pub struct PendingCraft {
    pub discard_guard: u64,
    pub action: u8,
    pub recipe: String,
    pub ticks_remaining: u8,
    pub quantity_remaining: u8,
}

/// Connection-local four-second `准备使用` state for task/object names that
/// contain `符`. The Windows client cannot act during this delay; retaining the
/// exact selected instance lets the authoritative web server reject a moved or
/// replaced slot instead of applying a script to a different item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingItemUse {
    pub container: ItemContainer,
    pub slot: u16,
    pub expected_item: ItemSlot,
    pub script_file: String,
    pub ticks_remaining: u8,
}

/// Connection-local selected Windows mining/gathering readiness. Reconnecting,
/// moving, standing, dying, or starting another action cancels this intent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PendingResourceAction {
    /// Distinguishes live ACT_ITEM treasure from dead-enemy peeling.
    pub treasure: bool,
    pub interaction: EntityInteraction,
    pub npc_id: String,
    pub map_id: String,
    pub resource_name: String,
    pub skill_id: String,
    pub target_x: u16,
    pub target_y: u16,
    pub ticks_remaining: u8,
}

/// Connection-local Windows `NPC_MAGIC` preparation.
///
/// The selected server saves a skill's cooldown but not `m_ReadyTimer`, cast
/// target, or destination. A reconnect therefore cancels this record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSkillCast {
    pub skill_id: String,
    pub client_action_id: u64,
    pub learned_level: u8,
    pub target_type: u8,
    pub target_id: String,
    pub target_x: u16,
    pub target_y: u16,
    pub map_id: String,
    pub actor_x: u16,
    pub actor_y: u16,
    pub direction: u8,
    pub geometry_seed: u64,
    pub ready_at: Instant,
}

/// Connection-local actor frames after a skill has already released its effects.
/// Not a pending cast: these frames must never spend resources or release twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillReleaseTail {
    pub map_id: String,
    pub ends_at: Instant,
}

/// Server-owned projectile/area impact released by a completed cast.
///
/// Unlike preparation, movement after release does not cancel a flying magic
/// object. The originating map and position remain fixed while a tracking
/// target is revalidated at impact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSkillImpact {
    /// Server-generated identity shared by every magic object from one cast.
    pub cast_token: u64,
    pub skill_id: String,
    pub client_action_id: u64,
    pub learned_level: u8,
    pub target_type: u8,
    pub target_id: String,
    pub target_x: u16,
    pub target_y: u16,
    pub map_id: String,
    pub actor_x: u16,
    pub actor_y: u16,
    pub direction: u8,
    pub geometry_seed: u64,
    /// Source object index inside the selected movement pattern.
    pub geometry_phase: u16,
    /// One-based 25 Hz activation after this object's construction delay.
    pub geometry_step: u16,
    /// Inclusive/exclusive source `CheckObst` distance multipliers.
    pub projectile_begin: u16,
    pub projectile_end: u16,
    /// `KmObj::m_Timer` retained if this activation changes to MAGIC_BLOW.
    pub timer_carry: u8,
    /// The final scheduled check for this source object.
    pub completes_object: bool,
    pub impact_at: Instant,
}

/// Connection-local object lifecycle shared by every object from one cast.
///
/// The `RecvNpcBeMagic` hit allowances (`m_Check[3]`, `m_Check[4]`,
/// `m_Check[6]`) are character-wide and live on `PlayerState`; this record
/// only tracks the released objects. The browser cannot create or replenish
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingSkillImpactBudget {
    pub cast_token: u64,
    pub remaining_impacts: u16,
    /// Projectile objects stop after their first target or obstacle. Retain
    /// that server-owned retirement across later queued frame checks.
    pub retired_objects: std::collections::HashSet<u16>,
}

/// Source-compatible transient skill/effect storage.
///
/// The selected server keeps 31 numeric `m_Effect` slots and 23
/// `m_StateEffect` slots.  Active skill lifetimes (`KsSkill::m_LastTimer`) are
/// connection/runtime state and are not written by `KsSkill::Save`, so this
/// complete structure is deliberately skipped by `PlayerState` persistence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum StatusEffectKind {
    SelfSkill = 1,
    ReceivedSkill = 2,
    System = 3,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveStatusEffect {
    pub kind: StatusEffectKind,
    pub effect_id: String,
    pub level: u8,
    pub remaining_seconds: i32,
    /// `KmSkill::DrawUseHint` lines shown while the cursor rests on the icon.
    #[serde(default)]
    pub hint: Vec<String>,
}

/// Owner-visible `m_StateEffect` countdowns carried by `NM_SPC_STATEEFFECT`
/// (`Effect[EFFECT_SPEEDTIME]`, `[EFFECT_FIXUP]`, `[EFFECT_FAINT]`,
/// `[EFFECT_HIDE]`, `[EFFECT_FIND_HIDE]`, `[EFFECT_IMMUNITY]`), in whole
/// source seconds. Zero means inactive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlTimers {
    pub speed_seconds: i32,
    pub fixup_seconds: i32,
    pub faint_seconds: i32,
    #[serde(default)]
    pub hide_seconds: i32,
    #[serde(default)]
    pub find_hide_seconds: i32,
    #[serde(default)]
    pub immunity_seconds: i32,
    /// What `speed_seconds` counts: `-1` 减速, `1` 加速, `0` nothing.
    #[serde(default)]
    pub speed_change: i8,
}

/// Client-only `m_BeSkillList` identity retained by the authoritative
/// recipient session. The shared numeric slots still own combat semantics;
/// this record preserves only the source icon/level/countdown presentation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedSkillStatus {
    pub level: u8,
    pub remaining_seconds: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeEffects {
    pub values: [i32; 31],
    pub timers: [i32; 23],
    pub active_skills: std::collections::HashMap<String, i32>,
    /// `KmUseSkillList::AddTail` order for locally activated skill icons.
    pub active_skill_order: Vec<String>,
    /// `KmMenu::m_BeSkillList` entries keyed by stable skill identity.
    pub received_skills: std::collections::HashMap<String, ReceivedSkillStatus>,
    /// First-receipt `AddTail` order; refreshing an existing skill does not
    /// move it in the selected client.
    pub received_skill_order: Vec<String>,
    /// Source `KsSpc::m_Timer`, shared by item/shop/team requests, scripted
    /// reward throttles, and question deadlines. The global one-second player
    /// timer decrements it, and reconnect creates it afresh.
    pub item_use_cooldown: i32,
    /// Source `m_TotalAdd[0..2]` / `m_SecondAdd[0..2]` food recovery state.
    pub food_total: [i32; 3],
    pub food_per_second: [i32; 3],
    /// Pet-food recovery is retained until PET-003 supplies a live pet target.
    pub pet_food_total: i32,
    pub pet_food_per_second: i32,
    /// Seconds during which no new 减速 / 定身 can land after one ended.
    pub slow_immunity: i32,
    pub root_immunity: i32,
}

impl Default for RuntimeEffects {
    fn default() -> Self {
        Self {
            values: [0; 31],
            timers: [0; 23],
            active_skills: std::collections::HashMap::new(),
            active_skill_order: Vec::new(),
            received_skills: std::collections::HashMap::new(),
            received_skill_order: Vec::new(),
            item_use_cooldown: 0,
            food_total: [0; 3],
            food_per_second: [0; 3],
            pet_food_total: 0,
            pet_food_per_second: 0,
            slow_immunity: 0,
            root_immunity: 0,
        }
    }
}

// ── Player state (authoritative server copy) ──────────────────────────────────

/// Selected Windows `m_QuickSkill` geometry: one row of ten F1–F10 slots.
pub const QUICK_SKILL_SLOTS: usize = 10;

pub const ASSISTANT_CONFIG_SCHEMA_VERSION: u32 = 13;
pub use crate::assistant_statistics::{AssistantNamedCount, StoredAssistantStatistics};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredAssistantActivityKind {
    #[default]
    Pickup,
    Skin,
    Gather,
    Mine,
    Combat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredAssistantBossPolicy {
    #[default]
    Any,
    ExcludeBosses,
    OnlyBosses,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StoredAssistantTargetPreference {
    pub template_id: String,
    pub exact_name: String,
    pub monster_grade: MonsterGrade,
    pub boss_kind: BossKind,
    pub priority: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StoredAssistantTargetFilter {
    #[serde(default)]
    pub name_filter_enabled: Option<bool>,
    pub include_template_ids: Vec<String>,
    pub exclude_template_ids: Vec<String>,
    pub include_exact_names: Vec<String>,
    pub exclude_exact_names: Vec<String>,
    pub excluded_monster_grades: Vec<MonsterGrade>,
    pub boss_policy: StoredAssistantBossPolicy,
    pub preferences: Vec<StoredAssistantTargetPreference>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StoredAssistantActivityConfig {
    pub kind: StoredAssistantActivityKind,
    pub enabled: bool,
    pub filter: StoredAssistantTargetFilter,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredAssistantSkillCondition {
    pub min_nearby_targets: u16,
    pub target_life_below_percent: u8,
    pub actor_life_above_percent: u8,
    pub actor_mana_above_percent: u8,
    pub actor_thew_above_percent: u8,
    pub boss_only: bool,
    pub require_buff_absent: String,
}

impl Default for StoredAssistantSkillCondition {
    fn default() -> Self {
        Self {
            min_nearby_targets: 1,
            target_life_below_percent: 100,
            actor_life_above_percent: 0,
            actor_mana_above_percent: 0,
            actor_thew_above_percent: 0,
            boss_only: false,
            require_buff_absent: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredAssistantSkillSlot {
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub quick_slot: Option<u8>,
    // Legacy identity is preserved for explicit reassignment, never guessed.
    pub skill_id: String,
    pub min_interval_ms: u32,
    pub condition: StoredAssistantSkillCondition,
}

impl Default for StoredAssistantSkillSlot {
    fn default() -> Self {
        Self {
            disabled: false,
            quick_slot: None,
            skill_id: String::new(),
            min_interval_ms: 0,
            condition: StoredAssistantSkillCondition::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredAssistantConfig {
    pub activities: Vec<StoredAssistantActivityConfig>,
    pub attack_skills: Vec<StoredAssistantSkillSlot>,
    pub support_skills: Vec<StoredAssistantSkillSlot>,
    #[serde(default)]
    pub medicine: crate::assistant_medicine::Config,
    #[serde(default)]
    pub meditation: crate::assistant_meditation::Config,
    #[serde(default)]
    pub escape: crate::assistant_escape::Config,
    #[serde(default)]
    pub auto_mount: bool,
    #[serde(default)]
    pub chat: crate::assistant_chat::Config,
    #[serde(default)]
    pub auto_team: bool,
    #[serde(default)]
    pub auto_repair: bool,
    /// Has no effect: nothing is unidentified in 3.0. Clients up to 3.0.1
    /// wait for the settings they saved to come back unchanged, so it is kept
    /// for them.
    #[serde(default)]
    pub auto_identify: bool,
    #[serde(default)]
    pub auto_open_package: bool,
    #[serde(default)]
    pub efficiency: StoredAssistantEfficiencyConfig,
    /// Original CheckBox15 / `[基本设置]生命显示`, applied to
    /// `GpOption->m_DrawLifeNum`. Introduced in schema v12; v1..=11 saves
    /// never stored it and always displayed life numbers, so a missing key
    /// keeps that observed ON behavior.
    #[serde(default = "default_show_life")]
    pub show_life: bool,
    /// Remake-only 自动捕捉 (schema v13; the original 仙侣助手 has no pet
    /// capture). When on, a 自动打怪 target that 捕捉宠物 can catch is cast
    /// on with the learned catch skill instead of being attacked. v1..=12
    /// saves never stored it, so a missing key means OFF.
    #[serde(default)]
    pub auto_capture: bool,
}

fn default_show_life() -> bool {
    true
}

impl Default for StoredAssistantConfig {
    fn default() -> Self {
        Self {
            activities: Vec::new(),
            attack_skills: Vec::new(),
            support_skills: Vec::new(),
            medicine: Default::default(),
            meditation: Default::default(),
            escape: Default::default(),
            auto_mount: false,
            chat: Default::default(),
            auto_team: false,
            auto_repair: false,
            auto_identify: false,
            auto_open_package: false,
            efficiency: Default::default(),
            show_life: default_show_life(),
            auto_capture: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredAssistantEfficiencyConfig {
    pub enabled: bool,
    pub interval_seconds: i32,
}

impl Default for StoredAssistantEfficiencyConfig {
    fn default() -> Self {
        Self {
            // Do not silently enable a newly introduced running behavior.
            enabled: false,
            interval_seconds: 60,
        }
    }
}

/// Durable, server-owned assistant profile. Runtime phase, target leases,
/// pending actions, and deadlines intentionally live outside this structure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantProfile {
    pub schema_version: u32,
    pub config_revision: u64,
    pub config: StoredAssistantConfig,
    /// Missing only in legacy saves; an explicitly versioned malformed record
    /// is rejected by the durable reader rather than silently reset.
    #[serde(default)]
    pub statistics: StoredAssistantStatistics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AssistantRuntimePhase {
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AssistantRuntimeStopReason {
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AssistantControlResultKind {
    #[default]
    Accepted,
    StaleRevision,
    AlreadyRunning,
    NotRunning,
    InvalidConfig,
    CapabilityDenied,
    StaleRun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AssistantExchangeKind {
    #[default]
    ImmortalDew,
    DemonSoul,
    TrialStone,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssistantAmount {
    pub stable_id: String,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssistantStatistics {
    pub sequence: u64,
    pub running_ms: u64,
    pub combat_ms: u64,
    pub suspended_ms: u64,
    pub kills: u64,
    pub deaths: u64,
    pub experience: i64,
    pub currencies: Vec<AssistantAmount>,
    pub items_gained: Vec<AssistantAmount>,
    pub items_consumed: Vec<AssistantAmount>,
    pub numen: i64,
    pub pickup_attempts: u64,
    pub gather_attempts: u64,
    pub mining_attempts: u64,
    pub skinning_attempts: u64,
    pub named_items: Vec<AssistantNamedCount>,
    pub named_kills: Vec<AssistantNamedCount>,
    pub named_uses: Vec<AssistantNamedCount>,
}

impl Default for AssistantProfile {
    fn default() -> Self {
        Self {
            schema_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config_revision: 0,
            config: StoredAssistantConfig::default(),
            statistics: StoredAssistantStatistics::default(),
        }
    }
}

/// Connection-local authority carried across removal of an Assistant route.
/// The Windows server retains its last accepted Pos after Stand, even when
/// the client presents a partly advanced frame to nearby players.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoppedRouteCheckpoint {
    pub map_id: String,
    pub presented_position: (u16, u16),
    pub accepted_position: (u16, u16),
}

/// How far a player may still run before the server refuses a position:
/// distance saved up in real time and spent by every accepted step.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RunAllowance {
    /// Map cells left at `at`.
    pub cells: f32,
    /// `None` before the first step of a connection.
    pub at: Option<Instant>,
}

/// See [`PlayerState::unfinished_run`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnfinishedRun {
    /// The run of the server that has it.
    pub server: u64,
    /// The kind of its instance.
    pub kind: String,
    pub fee: u64,
}

/// What two characters agree to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CouplePurpose {
    Couple,
    Wedding,
    /// 拜师.
    Apprentice,
    /// 出师.
    Release,
}

/// One was asked about `with`, and since `agreed` has said yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoupleConsent {
    pub with: String,
    pub purpose: CouplePurpose,
    pub asked: Instant,
    pub agreed: Option<Instant>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerState {
    // Identity
    pub name: String,
    /// Connection-owned source `KmTcpLink::m_AccountKind`. Account metadata is
    /// loaded at admission and must never leak into the character save.
    #[serde(skip)]
    pub account_kind: i32,
    /// Connection-owned source `KmTcpLink::m_RemainSecond`.
    #[serde(skip)]
    pub member_remaining_seconds: i64,
    pub profession: Profession,
    pub gender: Gender,
    /// Source `KsSpc::m_Portrait`, saved as `Task/头像`. Existing web saves
    /// predate portrait selection and deserialize to the Windows default 000.
    #[serde(default)]
    pub portrait: u8,
    pub menpai: String, // 门派 affiliation name
    /// Source `KsSpc::m_Flower`, persisted in task-string section `Task/花名`.
    #[serde(default)]
    pub flower: String,
    pub asc_class: AscClass,

    // Levels
    pub level: u8,
    pub exp: i64,
    pub numen: i32, // 元神
    /// Source `KsSpc::m_Point` / persisted `Task/积分` 藏珍阁 balance.
    /// It is intentionally not a character-stat protocol field: the selected
    /// Windows client observes changes only through `AddSpcPoint` feedback.
    #[serde(default)]
    pub treasure_points: i32,
    /// Source `KsSpc::m_QuestPoint` / persisted `Task/文采` balance.
    #[serde(default)]
    pub quest_points: i32,
    /// Source `m_OnlineTime`, used among other things to phase each player's
    /// 10-second active-NPC scan. It is saved with the character.
    #[serde(default)]
    pub online_time_secs: i32,
    /// Source `m_AwardTime`, persisted by the Windows server as
    /// `Task/奖励时间`. `GiveAwardItem` advances this checkpoint by only the
    /// complete intervals it actually awards, retaining any remainder.
    #[serde(default)]
    pub award_time_secs: i32,
    /// Process-local client kind of the connection that owns this character
    /// (presented: `Desktop` or `Web`). Projected as 客户端在线/网页端在线 to
    /// self, friends, guild and team. Never serialized into character data.
    #[serde(skip)]
    pub online_client: ClientKind,
    /// Source `KsSpc::m_Flags[20]`: durable remaining seconds for combat,
    /// automatic-reward, moderation, exile, and temporary-stat effects.
    /// The Windows timer subtracts 60 at each player-local online minute.
    #[serde(default)]
    pub source_flags: [i32; 20],
    /// Source `KsSpc::m_Recover[4]`, saved by the Windows server as
    /// `Flag/生命`, `Flag/体力`, `Flag/法力`, and `Flag/怒气`. Positive
    /// balances are consumed by the one-second player timer only while the
    /// corresponding pool is below its current maximum.
    #[serde(default)]
    pub recovery_reserves: [i32; 4],
    /// XLQY 3.0 exact Unix millisecond expiry of the active `免死丹` buff
    /// (`0` = no active buff). Persisted with the character save; while active
    /// (`> now_ms`) the player cannot consume another `免死丹` and is shielded
    /// from NPC death on maps where `allow_death_immunity` is true.
    #[serde(default)]
    pub death_immunity_expires_at_ms: u64,
    /// Exact Unix millisecond timestamp when the mythic pet `寒月庇护` cheat-death
    /// passive is next ready (`0` = ready immediately). Persisted so relogging
    /// neither bypasses an active cooldown nor locks out a fresh login.
    #[serde(default)]
    pub pet_guard_ready_at_ms: u64,
    /// A dungeon run this character paid for that was open at this save. An
    /// older server drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unfinished_run: Option<UnfinishedRun>,
    /// The stall was open when the server stopped, at this time. An older
    /// server drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stall_open_at_ms: Option<u64>,

    // Skill points
    pub base_pts: i32,  // 潜能点 (5 per level)
    pub fight_pts: i32, // 战斗技能点
    pub live_pts: i32,  // 生活技能点

    // Primary stats (base, before equipment)
    pub strength: i32,
    pub celerity: i32,
    pub body: i32,
    pub soul: i32,

    // Derived combat stats (recalculated; not stored in DB)
    #[serde(skip)]
    pub phys_atk: i32,
    #[serde(skip)]
    pub magic_atk: i32,
    #[serde(skip)]
    pub phys_def: i32,
    #[serde(skip)]
    pub magic_def: i32,
    #[serde(skip)]
    pub fire_atk: i32,
    #[serde(skip)]
    pub fire_def: i32,
    #[serde(skip)]
    pub lightning_atk: i32,
    #[serde(skip)]
    pub lightning_def: i32,
    #[serde(skip)]
    pub ice_atk: i32,
    #[serde(skip)]
    pub ice_def: i32,
    #[serde(skip)]
    pub poison_atk: i32,
    #[serde(skip)]
    pub poison_def: i32,
    #[serde(skip)]
    pub accuracy: i32,
    #[serde(skip)]
    pub dodge: i32,
    /// Equipment-derived base checkpoints per source one-second timer. Active
    /// skill speed is runtime-only and resolved from `effects`.
    #[serde(skip)]
    pub speed: u8,

    // Resource pools
    pub life: i32,
    #[serde(skip)]
    pub life_max: i32,
    pub thew: i32,
    #[serde(skip)]
    pub thew_max: i32,
    pub mana: i32,
    #[serde(skip)]
    pub mana_max: i32,
    /// 怒气. The selected `SendSpcDie` path does not reset it.
    pub dander: i32,
    #[serde(skip)]
    pub dander_max: i32,

    // Economy
    pub gold: u64,       // 仙币
    pub store_gold: u64, // 客栈存款
    pub item_gold: u64,  // 仙侣元宝
    /// Runtime-only source `m_KillNum` continuation amount for the selected
    /// cash-shop reward script. It is set and consumed within one purchase.
    #[serde(skip)]
    pub source_cash_award_units: i32,

    // Social
    /// Current source PK mode: 0=和平, 1=切磋, 2=仇杀. This is a mode,
    /// not the criminal score and it does not decay while offline.
    pub pk: i32,
    pub fame: i32, // 声望
    /// Legacy criminal/PK score preserved read-only for pre-3.0.8 saves so
    /// existing characters are never penalized retroactively.
    pub honor: i32,
    /// 3.0.8 PK criminal score (`+30` per unprovoked white-player kill; `-1`
    /// per finished daily task). `>= 1` marks a character red.
    #[serde(default)]
    pub honor_v2: i32,
    /// Remaining online milliseconds during which 仇杀 mode cannot be turned
    /// off (24h online lock; pauses while offline).
    #[serde(default)]
    pub feud_lock_remaining_ms: u64,
    /// Whether the character is currently in the 24h online 仇杀 lock.
    #[serde(default)]
    pub feud_locked: bool,
    #[serde(skip)]
    pub luck: i32,
    pub rank: i32,

    /// Equipment-only source accumulators. They are rebuilt from the ten
    /// equipment instances and intentionally never persisted or fed back into
    /// the next pass.
    #[serde(skip)]
    pub equipment_enhance: [i32; 4],
    #[serde(skip)]
    pub equipment_restore: [i32; 3],
    #[serde(skip)]
    pub equipment_fetch: [i32; 3],
    /// Last equipment aggregate produced by `equipment::recalculate_player`.
    /// Level-up recomputes the complete `GetSpcState` totals from it, so a
    /// caller of `formulas::add_exp` can never leave placeholder stats.
    #[serde(skip)]
    pub equipment_totals: crate::formulas::SourceEquipmentTotals,
    /// 反转五行 (attack, defend) states the equipment relation pass in
    /// `equipment_totals` was computed under (GameMain.cpp:5243-5246).
    #[serde(skip)]
    pub source_turned_wu_relation: [bool; 2],
    /// Source `m_TotalPoint[4]` cache (`TotalPoint`): learned skill levels per
    /// school kind 1..4. Slot 3 (kind 4, life skills) gates level-up life
    /// points in `AddSpcExp`.
    #[serde(skip)]
    pub source_total_points: [i32; 4],
    /// Source `m_Check[9]` physical-attack interval check. `RecvNpcBeAttack`
    /// accepts a hit only at zero (then sets one); an early hit increments it,
    /// and `SpcOnTimer` decrements it once per source second.
    #[serde(skip)]
    pub source_attack_check: i32,

    // Relationships
    pub married: bool,
    pub partner: String,
    pub master: String,   // 师傅
    pub prentice: String, // 徒弟 (first apprentice)
    /// Every name before the present one. A partner who was away during a
    /// rename finds the character by them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub former_names: Vec<String>,
    #[serde(default)]
    pub guild_name: String, // 帮派 name (empty = no guild)
    /// Source `KsSpc::m_Place`: process-local guild position loaded from the
    /// guild member row when the character enters the game. It is deliberately
    /// excluded from character persistence and can lag a live registry edit
    /// until the owning online player is updated or reconnects.
    #[serde(skip)]
    pub guild_place: String,
    /// Source `KsSpc::m_Title`: the guild member row's 称号, loaded alongside
    /// 职位 (`GameMain.cpp:10071-10072`). `SetSpcTitle` broadcasts it to the map
    /// so `KmMpc::DrawMenpai` can paint `帮派名[称号]` above the actor. Like
    /// `guild_place` it is process-local and re-read from the registry.
    #[serde(skip)]
    pub guild_title: String,
    /// XLQY 3.0 Title System: player-worn cosmetic overhead title ("" = hidden).
    /// Persisted in `V3SqliteStore::titles_json` and synced on login/unlock/equip.
    #[serde(skip)]
    pub active_title: String,
    /// XLQY 3.0 Title System: worn title tier (`0` 凡 .. `4` 神) for overhead color.
    #[serde(skip)]
    pub active_title_tier: u8,
    /// XLQY 3.0 Title System: capped cumulative passive attribute bonuses from all
    /// owned active titles and reached collection milestones (decoupled from wear).
    #[serde(skip)]
    pub title_bonuses: crate::v3::titles::TitleBonus,
    /// What the worn 3.0 attributes and enchantments add up to.
    #[serde(skip)]
    pub perks: crate::v3::perks::Perks,
    #[serde(skip)]
    pub perk_state: crate::v3::perks::PerkState,
    #[serde(default)]
    pub favor: i32, // 好感度 (partner affection)
    #[serde(default)]
    pub asc_path: AscPath, // ascension path (修仙/修魔)

    // Wu Xing affinities
    #[serde(skip)]
    pub wu_xing_atk: WuXing,
    #[serde(skip)]
    pub wu_xing_def: WuXing,

    // Inventory + skills
    pub inventory: Inventory,
    pub skills: Shared<Vec<SkillEntry>>,
    /// Durable source `m_QuickSkill` order. Empty strings represent empty
    /// `Init(197,3,37,37,1,10)` cells. The current `m_UseSkill` index remains
    /// client-local, matching the selected Windows client.
    #[serde(default)]
    pub quick_skill_ids: [String; QUICK_SKILL_SLOTS],
    /// One server-owned configuration shared by desktop, web, and mobile.
    /// Clients may edit drafts, but only an accepted revision changes this
    /// durable profile. Active assistant runtime remains connection/process
    /// state and is never serialized here.
    #[serde(default)]
    pub assistant_profile: Shared<AssistantProfile>,
    /// 通天塔 weekly/all-time progress. Instances themselves are runtime-only.
    #[serde(default)]
    pub tower: Shared<crate::tower::TowerProgress>,
    /// Active effects never survive reconnect in the selected server: player
    /// saves retain skill identity/level/cooldown but omit `m_LastTimer`,
    /// `m_Effect`, and `m_StateEffect`.
    #[serde(skip)]
    pub effects: RuntimeEffects,
    /// Active riding state. Owning/equipping a mount is tracked separately in
    /// inventory slot 8, matching the source low-byte/bit-8 split.
    #[serde(default)]
    pub mount_active: bool,
    /// Source mount equipment id (`m_Mount & 0xff`). It is resolved
    /// server-side from the equipped item catalogue and is never client-owned.
    #[serde(skip)]
    pub mount_id: u8,

    /// Source `m_OnSale` vending state. It is durable while a character is
    /// online, but the normal disconnect path writes it back as false just
    /// before saving, matching `LinkLogout`.
    #[serde(default)]
    pub on_sale: bool,
    /// Source `Task/摆摊广告`, retained with listings across reconnects.
    #[serde(default = "default_sale_ad")]
    pub sale_ad: String,
    /// Durable source `TaskVar/摆摊留言` rows, oldest first.
    #[serde(default)]
    pub sale_words: Shared<Vec<VendingWord>>,
    /// Connection-local seconds toward the source once-per-minute stall fee.
    #[serde(skip)]
    pub sale_fee_elapsed_secs: u8,
    /// Source `m_ItemLock`, reconstructed by the Windows server from the
    /// durable `Task/装备加锁` character setting. The password/UI workflow is
    /// separate, but this authoritative bit must guard destructive actions.
    #[serde(default)]
    pub item_lock: bool,
    /// Durable source `Task/装备加锁` value. It is intentionally never exposed
    /// through an S2C message; only the locked bit is synchronized.
    #[serde(default)]
    pub item_lock_password: String,
    /// Source `m_Cloth` appearance word. The high byte is the scripted body
    /// transformation id and the low byte is that body's cloth variant.
    /// Unlike transient combat/action state, transformations are part of the
    /// saved character task variables in the Windows server.
    #[serde(default)]
    pub cloth_appearance: u16,
    /// Source `m_Weapon` equipment appearance id. Scripted body changes clear
    /// it; normal equipment rebuilds derive it from source equipment slot 7.
    #[serde(default)]
    pub weapon_appearance: u16,
    /// Visible source equipment-effect classes, derived from slots 5/7 by
    /// `equipment::project_source_equipment_appearance`; never persisted.
    #[serde(skip)]
    pub cloth_class: u8,
    #[serde(skip)]
    pub weapon_class: u8,

    /// Runtime `NPC_DIE` state. It is deliberately separate from `life`: the
    /// Windows weak/city revival paths can stand with zero life, and reconnect
    /// initializes the source character state to Stand while preserving HP.
    #[serde(skip)]
    pub dead: bool,
    /// Connection-local source `NPC_*` presentation state. Unspecified is the
    /// deserialization/default sentinel and is interpreted as Stand.
    #[serde(skip)]
    pub entity_state: EntityState,
    /// Source `KsSpc::m_AppeAct`; single-player ActionMenu values 20..=28
    /// persist while standing and are cleared by any other pose transition.
    #[serde(skip)]
    pub appearance_action: u8,
    /// Arena on-site revival count (`m_ReliveTime`), reset on reconnect.
    #[serde(skip)]
    pub relive_count: u8,

    // Quest state (character.md §Quest Tracking)
    /// `task_vars`: counters / flags written by quest VM.
    pub task_vars: Shared<std::collections::HashMap<String, i32>>,
    /// String half of the source `任务变量` namespace. The Windows script VM
    /// and character task store are typed; keeping strings separate prevents
    /// timestamps, names, and input values from being coerced into integers.
    #[serde(default)]
    pub task_strings: Shared<std::collections::HashMap<String, String>>,
    /// `task_log`: completed quest names (permanent).
    pub task_log: Shared<Vec<String>>,
    /// TASK-003 lifecycle ledger. The two legacy fields above remain the exact
    /// source script namespaces; this versioned layer owns explicit state.
    #[serde(default)]
    pub task_state: Shared<TaskState>,
    /// Remake divergence (user decision 2026-11-20, docs/new-character-starter-pack.md):
    /// the 飞升 stage whose free rank-1 grant of every profession and 生活
    /// skill has been applied. `None` on saves written before the rule; the
    /// login backfill grants once and records the current stage.
    #[serde(default)]
    pub stage_skill_grant: Option<AscClass>,
    /// Remake divergence (owner decision 2026-12-13, docs/new-character-starter-pack.md):
    /// the free rank 采矿, 摘取 and 剥取 were last raised to. 0 on saves written
    /// before the rule; the login backfill raises them once and records it.
    #[serde(default)]
    pub life_skill_grant: u8,
    /// Remake divergence (owner decision 2026-12-17, docs/new-character-starter-pack.md):
    /// whether this character was checked for skills missing after a 转职.
    /// `false` on saves written before the rule; checked once at login.
    #[serde(default)]
    pub class_change_skills_checked: bool,

    // Friends
    pub friends: Shared<Vec<String>>, // max 100
    #[serde(default)]
    pub enemies: Shared<Vec<String>>,
    #[serde(default)]
    pub blocked: Shared<Vec<String>>,

    // Authoritative location. These fields used to be skipped, which made a
    // reconnect fall through to a process-random HashMap map. The explicit
    // serde defaults migrate existing JSON rows to the selected-build
    // Hangzhou spawn while new saves retain the exact accepted location.
    #[serde(default = "default_player_map")]
    pub map: String,
    #[serde(default = "default_player_x")]
    pub x: u16,
    #[serde(default = "default_player_y")]
    pub y: u16,
    /// Source inn/return point used by city revival and dead disconnects.
    #[serde(default = "default_player_map")]
    pub return_map: String,
    #[serde(default = "default_player_x")]
    pub return_x: u16,
    #[serde(default = "default_player_y")]
    pub return_y: u16,
    /// Last source PK-mode-1 position saved by `ReturnCity`, used by
    /// `ReturnBack`/inverse return items.
    #[serde(default)]
    pub fight_map: String,
    #[serde(default)]
    pub fight_x: u16,
    #[serde(default)]
    pub fight_y: u16,
    /// Source `Task/定位` bookmark written by the five-elements locator.
    #[serde(default)]
    pub fixed_map: String,
    #[serde(default)]
    pub fixed_x: u16,
    #[serde(default)]
    pub fixed_y: u16,
    // Server runtime (not persisted)
    #[serde(skip)]
    pub party_leader: String,
    /// Source client throttles mount transitions to one per second.
    #[serde(skip)]
    pub last_mount_toggle: Option<Instant>,
    /// Whether that last transition was a hit that knocked the rider off.
    #[serde(skip)]
    pub knocked_off_mount: bool,
    /// Source ActionMenu's process-local one-second click throttle.
    #[serde(skip)]
    pub last_appearance_action: Option<Instant>,
    /// Source `m_Check[11]`: a successful PK-mode change starts a 180-second
    /// server-authoritative cooldown. It is connection-local.
    #[serde(skip)]
    pub last_pk_toggle: Option<Instant>,
    /// Source `KsSpc::m_PetName` scratch identity shared by team invitations
    /// and applications. Runtime-only: reconnecting creates a fresh source
    /// player session and must not inherit this throttle identity.
    #[serde(skip)]
    pub last_team_request_target: String,
    /// Source `KsSpc::m_Timer` deadline used by repeated requests to the same
    /// team target. Runtime-only for the same reason as the target identity.
    #[serde(skip)]
    pub team_request_cooldown_until: Option<Instant>,
    /// What the player was last told about a quest for two, and when.
    #[serde(skip)]
    pub two_person_quest_told: Option<(Instant, &'static str)>,
    /// What this character answered when asked to become a couple or to marry.
    /// Runtime-only: after a reconnect it is asked again.
    #[serde(skip)]
    pub couple_consent: Option<CoupleConsent>,
    /// When this character last heard what a divorce costs.
    #[serde(skip)]
    pub divorce_warned: Option<Instant>,
    /// Start of the current server-global one-second movement timer interval.
    /// Runtime-only so reconnecting never inherits a stale budget.
    #[serde(skip)]
    pub move_window_started: Option<Instant>,
    /// Accepted position checkpoints in `move_window_started`.
    #[serde(skip)]
    pub move_checkpoints: u8,
    #[serde(skip)]
    pub run_allowance: RunAllowance,
    /// Whether the server has accepted a source-style Run intent. Position
    /// checkpoints are ignored until this is true.
    #[serde(skip)]
    pub move_running: bool,
    /// Authoritative rollback origin recorded when the latest Run was
    /// accepted. Client-claimed Run coordinates never populate these fields.
    #[serde(skip)]
    pub move_run_start_x: u16,
    #[serde(skip)]
    pub move_run_start_y: u16,
    /// Where the current Run is heading (the clicked point, or the next
    /// waypoint of a server-driven route). Only meaningful while
    /// `move_running`; owned companions walk ahead toward it.
    #[serde(skip)]
    pub move_run_dest: Option<(u16, u16)>,
    /// Used only for the next Run after a route stops between source Pos
    /// packets. The map and presented position guard against stale reuse.
    #[serde(skip)]
    pub move_stopped_route_checkpoint: Option<StoppedRouteCheckpoint>,
    /// Movement Protocol v2: latest accepted owning-client command sequence.
    /// Runtime-only; reset on character select/reconnect.
    #[serde(skip)]
    pub move_last_client_seq: u32,
    /// Movement Protocol v2: server-issued movement sequence for owner ack and
    /// remote replication ordering. Runtime-only.
    #[serde(skip)]
    pub move_server_seq: u32,
    /// Last accepted source direction (0..7). The Windows character record
    /// saves facing beside map/X/Y, so this survives reconnect while Run
    /// authority and checkpoint accounting remain process-local.
    #[serde(default)]
    pub move_direction: u8,
    /// Source basic-attack state is connection-local.  The Windows client
    /// starts an animation, asks for the hit at its trigger frame, then waits
    /// for the animation and attack timer before repeating.  The web server
    /// owns those deadlines, so none of this state may survive reconnect.
    #[serde(skip)]
    pub basic_attack_target: String,
    /// Source `m_Spc.m_Object` combat object selected by a plain left click
    /// (`GameMain.cpp:686`). Owned pet/summon AI adopts it while idle, before
    /// the owner reaches the target. Connection-local like the attack cycle.
    #[serde(skip)]
    pub combat_object: String,
    /// 0=idle, 1=wind-up, 2=recovery/auto-repeat wait.
    #[serde(skip)]
    pub basic_attack_phase: u8,
    /// Source action index 13 (`攻01`) or 14 (`攻02`).
    #[serde(skip)]
    pub basic_attack_action: u8,
    #[serde(skip)]
    pub basic_attack_cycle_started: Option<Instant>,
    #[serde(skip)]
    pub basic_attack_action_until: Option<Instant>,
    #[serde(skip)]
    pub basic_attack_deadline: Option<Instant>,
    /// The cycle came from a Ctrl+click forced attack (`m_Object = NULL`):
    /// one swing, no auto-repeat, and a missed victim is not a rejection.
    #[serde(skip)]
    pub basic_attack_forced: bool,
    /// Source `m_CombTimer`/`m_CombAction`/`m_CombName`; never persisted.
    #[serde(skip)]
    pub pending_craft: Option<PendingCraft>,
    /// Source `m_ItemTimer`/`m_ItemName`; a reconnect cancels preparation.
    #[serde(skip)]
    pub pending_item_use: Option<PendingItemUse>,
    /// Source life-skill `m_ReadyTimer` plus the selected resource target.
    #[serde(skip)]
    pub pending_resource_action: Option<PendingResourceAction>,
    /// Source `KsSkill::m_ReadyTimer` plus the selected cast intent.
    #[serde(skip)]
    pub pending_skill_cast: Option<PendingSkillCast>,
    /// Source NPC_MAGIC frames N-3..N-1. Reconnect discards the actor timer.
    #[serde(skip)]
    pub skill_release_tail: Option<SkillReleaseTail>,
    /// Source `SubEquipWear` moves the worn piece to the tail of
    /// `m_EquipItem`; this is the equip slot checked first next time.
    #[serde(skip)]
    pub equip_wear_cursor: u8,
    /// Released magic objects whose authoritative impact is still in flight.
    #[serde(skip)]
    pub pending_skill_impacts: Shared<Vec<PendingSkillImpact>>,
    /// Cast-wide hit accounting shared by the released objects above.
    #[serde(skip)]
    pub pending_skill_impact_budgets: Vec<PendingSkillImpactBudget>,
    /// Source `m_Check[3]`: magic-hit reports still accepted. Each cast adds
    /// its `伤害上限` up to `最大法攻次数` = 10 (GameMain.cpp:1974-1976); every
    /// report spends one (4407); sitting clears it (1994).
    #[serde(skip)]
    pub source_magic_hit_pool: i32,
    /// Source `m_Check[4]`: reports that may still repeat a target, reset to
    /// the cast's `伤害次数` (GameMain.cpp:1978, 4410-4416).
    #[serde(skip)]
    pub source_magic_repeat_hits: i32,
    /// Source `m_Object`: the last target recorded while `m_Check[4] > 0`.
    #[serde(skip)]
    pub source_magic_last_target: String,
    /// Source `m_Check[6]`: `法术有效时间` = 3 one-second boundaries after a
    /// release (GameMain.cpp:1925, 11871, 12099-12101); sitting clears it.
    #[serde(skip)]
    pub source_magic_window_secs: i32,
    /// Source `m_Check[0]`, reset on each global one-second player boundary.
    #[serde(skip)]
    pub skill_cast_attempts_this_second: u8,
    /// Source `m_Check[10]`: free world-chat lines, +1 per ten online
    /// minutes (GameMain.cpp:12277) and -1 per world line (3439-3440).
    #[serde(skip)]
    pub source_free_world_chat: i32,
    /// Source `m_ChatList`: recent world/map lines with their remaining
    /// minutes (GameMain.cpp:3410-3478, ClearChatList 19690).
    #[serde(skip)]
    pub source_chat_history: Shared<Vec<(String, i32)>>,
    /// Alt+click jump in flight plus the server-side repeat cooldown.
    #[serde(skip)]
    /// Shared copy-on-write: avoids a Box malloc/free on every PlayerState clone.
    pub jump: Shared<crate::jump::JumpRuntime>,
    /// 日志: transient in-transaction staging buffer for uncommitted player
    /// events (`crate::player_log`). Committed entries are flushed to the
    /// standalone `event_log.sqlite3` WAL store; never serialized in saves
    /// (legacy v10..=13 saves still deserialize here for one-time migration).
    #[serde(default, skip_serializing)]
    pub event_log: crate::player_log::PlayerEventLog,
    /// What it owned after each step, for the server's item ledger. Never
    /// saved or sent.
    #[serde(skip)]
    pub trail: crate::item_ledger::Trail,
    /// 福利: 活跃度, 签到, weekly 元宝 counter and the 满级经验转元神
    /// remainder (`crate::welfare`, schema 1). Missing only in saves made
    /// before 2026-11-19, which start from the default (empty) state.
    #[serde(default)]
    pub welfare: Shared<crate::welfare::WelfareState>,
    /// 邮箱: system mails whose attachments wait to be claimed
    /// (`crate::mailbox`, schema 1). Missing only in saves made before
    /// 2026-11-30, which start from the default (empty) mailbox.
    #[serde(default)]
    pub mailbox: Shared<crate::mailbox::MailboxState>,
    /// 挂机 batch 3: 每日委托, 活动任务 and 离线挂机 (`crate::afk`, schema 3;
    /// schemas 1-2 also held the removed 任务挂机 settings and migrate on
    /// load). Missing only in saves made before batch 3.
    #[serde(default)]
    pub afk: Shared<crate::afk::AfkState>,
    /// Batch 4: 赛季 track and 成就 (`crate::goals`, schema 1). Missing only
    /// in saves made before batch 4.
    #[serde(default)]
    pub goals: Shared<crate::goals::GoalsState>,
    /// 强化保底 and 洗练 pity counters (equipment progression v2).
    #[serde(
        default,
        skip_serializing_if = "crate::equipment_progression::EquipmentProgress::is_default"
    )]
    pub equipment_progress: Shared<crate::equipment_progression::EquipmentProgress>,
    /// 灵兽谷 / 御风台 daily reward runs (pet/mount progression, schema 1).
    #[serde(
        default,
        skip_serializing_if = "crate::pet_mount::TrialProgress::is_default"
    )]
    pub trials: Shared<crate::pet_mount::TrialProgress>,
}

impl Default for PlayerState {
    fn default() -> Self {
        PlayerState {
            name: String::new(),
            account_kind: 0,
            member_remaining_seconds: 0,
            profession: Profession::None,
            gender: Gender::Male,
            portrait: 0,
            menpai: String::new(),
            flower: String::new(),
            asc_class: AscClass::Mortal,
            level: 1,
            exp: 0,
            numen: 0,
            treasure_points: 0,
            quest_points: 0,
            online_time_secs: 0,
            award_time_secs: 0,
            online_client: ClientKind::Unspecified,
            source_flags: [0; 20],
            recovery_reserves: [0; 4],
            death_immunity_expires_at_ms: 0,
            pet_guard_ready_at_ms: 0,
            unfinished_run: None,
            stall_open_at_ms: None,
            base_pts: 0,
            fight_pts: 0,
            live_pts: 0,
            strength: 5,
            celerity: 5,
            body: 5,
            soul: 5,
            phys_atk: 10,
            magic_atk: 10,
            phys_def: 5,
            magic_def: 0,
            fire_atk: 0,
            fire_def: 0,
            lightning_atk: 0,
            lightning_def: 0,
            ice_atk: 0,
            ice_def: 0,
            poison_atk: 0,
            poison_def: 0,
            accuracy: 5,
            dodge: 2,
            speed: 4,
            life: 100,
            life_max: 100,
            thew: 50,
            thew_max: 50,
            mana: 40,
            mana_max: 40,
            dander: 0,
            dander_max: 100,
            gold: 500,
            store_gold: 0,
            item_gold: 0,
            source_cash_award_units: 0,
            pk: 0,
            fame: 0,
            honor: 0,
            honor_v2: 0,
            feud_lock_remaining_ms: 0,
            feud_locked: false,
            luck: 0,
            rank: 0,
            equipment_enhance: [0; 4],
            equipment_restore: [0; 3],
            equipment_fetch: [0; 3],
            equipment_totals: Default::default(),
            source_turned_wu_relation: [false; 2],
            source_total_points: [0; 4],
            source_attack_check: 0,
            married: false,
            partner: String::new(),
            master: String::new(),
            prentice: String::new(),
            former_names: Vec::new(),
            guild_name: String::new(),
            guild_place: String::new(),
            guild_title: String::new(),
            active_title: String::new(),
            active_title_tier: 0,
            title_bonuses: crate::v3::titles::TitleBonus::default(),
            perks: crate::v3::perks::Perks::default(),
            perk_state: crate::v3::perks::PerkState::default(),
            favor: 0,
            asc_path: AscPath::None,
            wu_xing_atk: WuXing::None,
            wu_xing_def: WuXing::None,
            inventory: Inventory::default(),
            skills: Vec::new().into(),
            quick_skill_ids: Default::default(),
            assistant_profile: AssistantProfile::default().into(),
            tower: crate::tower::TowerProgress::default().into(),
            effects: RuntimeEffects::default(),
            mount_active: false,
            mount_id: 0,
            on_sale: false,
            sale_ad: default_sale_ad(),
            sale_words: Shared::default(),
            sale_fee_elapsed_secs: 0,
            item_lock: false,
            item_lock_password: String::new(),
            cloth_appearance: 0,
            weapon_appearance: 0,
            cloth_class: 0,
            weapon_class: 0,
            dead: false,
            entity_state: EntityState::Stand,
            appearance_action: 0,
            relive_count: 0,
            task_vars: std::collections::HashMap::new().into(),
            task_strings: std::collections::HashMap::new().into(),
            task_log: Vec::new().into(),
            task_state: TaskState::default().into(),
            stage_skill_grant: None,
            life_skill_grant: 0,
            class_change_skills_checked: false,
            friends: Shared::default(),
            enemies: Shared::default(),
            blocked: Shared::default(),
            map: String::new(),
            x: 0,
            y: 0,
            return_map: String::new(),
            return_x: 0,
            return_y: 0,
            fight_map: String::new(),
            fight_x: 0,
            fight_y: 0,
            fixed_map: String::new(),
            fixed_x: 0,
            fixed_y: 0,
            party_leader: String::new(),
            last_mount_toggle: None,
            knocked_off_mount: false,
            last_appearance_action: None,
            last_pk_toggle: None,
            last_team_request_target: String::new(),
            team_request_cooldown_until: None,
            two_person_quest_told: None,
            couple_consent: None,
            divorce_warned: None,
            move_window_started: None,
            move_checkpoints: 0,
            run_allowance: RunAllowance::default(),
            move_running: false,
            move_run_start_x: 0,
            move_run_start_y: 0,
            move_run_dest: None,
            move_stopped_route_checkpoint: None,
            move_last_client_seq: 0,
            move_server_seq: 0,
            move_direction: 0,
            basic_attack_target: String::new(),
            combat_object: String::new(),
            basic_attack_phase: 0,
            basic_attack_action: 0,
            basic_attack_cycle_started: None,
            basic_attack_action_until: None,
            basic_attack_deadline: None,
            basic_attack_forced: false,
            pending_craft: None,
            pending_item_use: None,
            pending_resource_action: None,
            pending_skill_cast: None,
            skill_release_tail: None,
            equip_wear_cursor: 0,
            pending_skill_impacts: Vec::new().into(),
            pending_skill_impact_budgets: Vec::new(),
            source_magic_hit_pool: 0,
            source_magic_repeat_hits: 0,
            source_magic_last_target: String::new(),
            source_magic_window_secs: 0,
            skill_cast_attempts_this_second: 0,
            source_free_world_chat: 0,
            source_chat_history: Shared::default(),
            jump: Shared::default(),
            event_log: Default::default(),
            trail: Default::default(),
            welfare: Default::default(),
            mailbox: Default::default(),
            afk: Default::default(),
            goals: Default::default(),
            equipment_progress: Default::default(),
            trials: Default::default(),
        }
    }
}

fn default_player_map() -> String {
    "杭州城".into()
}

fn default_player_x() -> u16 {
    6_500
}

fn default_player_y() -> u16 {
    8_400
}

impl PlayerState {
    pub fn has_mount_equipped(&self) -> bool {
        self.inventory.equip.get(8).is_some_and(Option::is_some)
    }

    /// Whether the player is actively riding an equipped mount.
    pub fn is_mounted(&self) -> bool {
        self.mount_active
            && self.mount_id > 0
            && self.has_mount_equipped()
            && !self.dead
            && !self.on_sale
            && !self.is_body_transformed()
    }

    /// Exact runtime death state; zero life alone is not sufficient.
    pub fn is_dead(&self) -> bool {
        self.dead
    }

    /// Whether a task script has replaced the equipped player body.
    pub fn is_body_transformed(&self) -> bool {
        self.cloth_appearance >> 8 != 0
    }

    pub fn normalize_mount_state(&mut self) {
        if !self.has_mount_equipped() {
            self.mount_id = 0;
            self.mount_active = false;
        } else if self.mount_id == 0 || self.dead || self.on_sale || self.is_body_transformed() {
            self.mount_active = false;
        }
        if !self.mount_active {
            self.speed = 4;
        }
    }
}

// ── NPC template (loaded from data/monsters/*.json) ───────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NpcTemplate {
    /// Stable catalogue identity. Display names are presentation data, not keys.
    #[serde(default)]
    pub template_id: String,
    /// True when the template was loaded through the source `NpcList.txt`
    /// `GetNpcData` path. Placement-only records keep the `KsNpc::Init`
    /// defaults instead.
    #[serde(default)]
    pub npc_list_backed: bool,
    #[serde(default)]
    pub entity_kind: EntityKind,
    #[serde(default)]
    pub chr_file: String,
    #[serde(default)]
    pub death_script: String,
    #[serde(default)]
    pub interaction: EntityInteraction,
    /// Exact original `ACT_*` numeric value from `NpcList.txt`.
    #[serde(default)]
    pub source_action: u8,
    #[serde(default)]
    pub source_type: u8,
    #[serde(default)]
    pub source_class: u8,
    /// Exact source element number: 0=random at load, 1=Metal ... 5=Earth.
    #[serde(default)]
    pub source_wu_xing: u8,
    #[serde(default)]
    pub fixed_position: bool,
    pub name: String,
    pub level: u8,
    pub life_max: i32,
    /// Original `NpcList.txt` 命中 value.
    #[serde(default)]
    pub accuracy: i32,
    /// Original `NpcList.txt` 闪避 value.
    #[serde(default)]
    pub dodge: i32,
    pub phys_atk: i32,
    pub phys_def: i32,
    #[serde(default)]
    pub magic_atk: i32,
    #[serde(default)]
    pub magic_def: i32,
    #[serde(default)]
    pub fire_atk: i32,
    #[serde(default)]
    pub fire_def: i32,
    #[serde(default)]
    pub lightning_atk: i32,
    #[serde(default)]
    pub lightning_def: i32,
    #[serde(default)]
    pub ice_atk: i32,
    #[serde(default)]
    pub ice_def: i32,
    #[serde(default)]
    pub poison_atk: i32,
    #[serde(default)]
    pub poison_def: i32,
    pub element: WuXing,
    #[serde(default)]
    pub speed: u8,
    /// Exact client `.chr` `[Init] 飞行` flag. Flying NPC-like entities may
    /// traverse `LOW_OBST` cells but still cannot traverse `MAP_OBST`.
    #[serde(default)]
    pub flying: bool,
    #[serde(default)]
    pub attack_interval_secs: u32,
    #[serde(default)]
    pub magic_count: u8,
    #[serde(default)]
    pub magic_level: u8,
    #[serde(default)]
    pub magic_interval_secs: u32,
    #[serde(default)]
    pub magic_files: Vec<String>,
    /// 0=friendly/task object, 1=ordinary enemy, 2=classed enemy/boss.
    /// Passive versus active acquisition is the separate exact source action.
    pub behavior: u8,
    #[serde(default)]
    pub source_respawn_secs: u32,
    pub respawn_secs: u32,
    #[serde(default)]
    pub min_drop_count: u8,
    #[serde(default)]
    pub max_drop_count: u8,
    #[serde(default)]
    pub immune_slow: bool,
    #[serde(default)]
    pub immune_fixup: bool,
    #[serde(default)]
    pub immune_faint: bool,
    pub exp_reward: i64,
    /// Exact `DropItem.txt` section key, or empty when the source has none.
    pub drop_table: String,
}

// ── NPC instance (live, one per spawn) ───────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcContribution {
    pub player_name: String,
    pub damage: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NpcSpawnOrigin {
    #[default]
    Runtime,
    Fixed,
    MapList,
    /// Remake quest-target overlay (`world::quest_target_spawns`): a quest
    /// kill target the source only created by task script, kept as a fixed
    /// spawn.
    QuestTargetOverlay,
    /// Remake always-open treasure-cave roster
    /// (`world::source_activity_minute::always_open`): a timed activity row
    /// kept on its map as an ordinary respawning monster.
    AlwaysOpenActivity,
}

/// Exact source location that produced one live NPC slot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NpcSpawnProvenance {
    pub origin: NpcSpawnOrigin,
    pub source_file: String,
    /// Fixed `.npc` section or `MapList.txt` row, depending on `origin`.
    pub source_index: u32,
    /// One-based deterministic slot within a `MapList.txt` count.
    pub source_slot: u32,
}

/// Source `KsNpc::m_AppeAct`: which entity owned by `target_player` the NPC
/// is pursuing. Pets and summons share their owner's player name in the
/// Windows protocol, so the kind must remain a separate runtime value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum NpcTargetKind {
    #[default]
    Player = 0,
    Pet = 1,
    Summon = 2,
}

#[derive(Debug, Clone)]
pub struct NpcInstance {
    /// Runtime entity identity used by commands and snapshots.
    pub id: String,
    /// Stable identity of the source placement that created this entity.
    pub spawn_id: String,
    /// Exact owning character name for transient pet/summon entities. Empty
    /// for source map NPCs. This runtime relationship is intentionally not
    /// part of durable player serialization.
    pub owner_name: String,
    pub entity_kind: EntityKind,
    pub chr_file: String,
    pub direction: u8,
    pub state: EntityState,
    pub interaction: EntityInteraction,
    pub source_action: u8,
    pub anchor_x: u16,
    pub anchor_y: u16,
    pub has_anchor: bool,
    pub home_x: u16,
    pub home_y: u16,
    pub provenance: NpcSpawnProvenance,
    /// Immutable source template shared by every runtime slot with the same
    /// template identity. A source world can contain tens of thousands of
    /// MapList slots; cloning every owned string/vector per slot multiplies
    /// startup memory by hundreds of MiB. Debug/test-only mutations must use
    /// `Arc::make_mut`, preserving per-instance copy-on-write semantics.
    pub template: Arc<NpcTemplate>,
    /// Per-instance source element. `NpcList` zero values are randomized once
    /// at map load and retained across respawns.
    pub element: WuXing,
    pub hp: i32,
    pub x: u16,
    pub y: u16,
    pub relive_timer: u32, // seconds until respawn (>0 means dead)
    /// Remaining `m_ReliveTime` lifetime for source type-1 task NPCs. Zero
    /// denotes an ordinary persistent map entity.
    pub temporary_lifetime_secs: u32,
    /// Source `KsNpc::m_Timer` while alive. It advances on the global
    /// one-second active-NPC pass and drives both physical and magic cadence.
    pub ai_timer: u32,
    /// A killed NPC that was in the source active list receives one final
    /// effect tick and then `NpcSkillEffect(..., 100000)` on the next pass.
    pub death_effect_cleanup_pending: bool,
    /// NPC state/debuff slots are runtime-only and are cleared on death or
    /// when the NPC stops combat in the selected server.
    pub effects: RuntimeEffects,
    /// Empty while idle; otherwise the exact source player/owner name held in
    /// `KsNpc::m_SpcName`.
    pub target_player: String,
    pub target_kind: NpcTargetKind,
    /// Client-side `KmNpc::m_Object` equivalent for an owner-controlled pet or
    /// summon. Map NPCs keep this empty and continue to use
    /// `target_player`/`target_kind`; owned entities need the stable runtime
    /// identity because their target can be an NPC, player, pet, or summon.
    pub owned_target_id: String,
    /// Membership in the selected server's process-wide `m_ActNpcList`.
    ///
    /// This cannot be inferred solely from `target_player`: `RandomNpcPos`
    /// removes an NPC from the active list without clearing `m_SpcName`, and
    /// `SendNpcToMap` does not add it back.
    pub active_ai: bool,
    /// Source `m_SpcList`, kept in first-hit order. Damage is the applied
    /// (life-capped) amount accumulated across player, pet, and summon hits.
    pub contributions: Vec<NpcContribution>,
}

impl NpcInstance {
    pub fn template_mut(&mut self) -> &mut NpcTemplate {
        Arc::make_mut(&mut self.template)
    }

    pub fn is_alive(&self) -> bool {
        self.hp > 0 && self.relive_timer == 0
    }

    /// Source `KsNpc::AddToSpcList` (KsNpc.cpp:59). Every accepted
    /// `NpcBeAttackBySpc` call adds the attacker, including a zero-damage hit
    /// or debuff, so such players still share kill EXP and the team count.
    pub fn record_contribution(&mut self, player_name: &str, damage: i32) {
        let damage = damage.max(0);
        if let Some(entry) = self
            .contributions
            .iter_mut()
            .find(|entry| entry.player_name == player_name)
        {
            entry.damage = entry.damage.saturating_add(damage);
        } else {
            self.contributions.push(NpcContribution {
                player_name: player_name.to_string(),
                damage,
            });
        }
    }

    /// Apply the source retaliation/hate decision after a player-owned hit.
    /// An idle NPC always retaliates. Once engaged, it switches to the player
    /// who currently owns the strictly greatest accumulated damage; equal
    /// totals retain the first contributor because `NpcHateSpc` uses `>`.
    pub fn select_player_target_after_attack(&mut self, player_name: &str) -> bool {
        if self.target_player.is_empty() {
            self.target_player = player_name.to_string();
            self.target_kind = NpcTargetKind::Player;
            self.active_ai = true;
            return true;
        }
        if self.target_player == player_name {
            return false;
        }
        let mut highest = None;
        let mut highest_damage = 0;
        for entry in &self.contributions {
            if entry.damage > highest_damage {
                highest = Some(entry.player_name.as_str());
                highest_damage = entry.damage;
            }
        }
        if highest == Some(player_name) {
            self.target_player = player_name.to_string();
            self.target_kind = NpcTargetKind::Player;
            return true;
        }
        false
    }

    pub fn clear_target(&mut self) -> bool {
        if self.target_player.is_empty() && !self.active_ai {
            return false;
        }
        self.target_player.clear();
        self.target_kind = NpcTargetKind::Player;
        self.active_ai = false;
        true
    }
}

// ── Floor item ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct FloorItem {
    /// Source-style ten-character opaque map identity used for pickup.
    pub id: String,
    /// Complete source item instance. Windows `NM_MAP_ITEM` carries the item
    /// record itself; pickup must not recreate it from only a display name.
    pub item: ItemSlot,
    pub x: u16,
    pub y: u16,
    /// Owner player name; empty = anyone may pick up.
    pub owner: String,
    /// Remaining source seconds before ownership protection clears.
    pub protect_ticks: i32,
    /// Remaining source seconds before auto-despawn.
    pub life_ticks: i32,
    /// Account of the red player who dropped this item on PvP death (empty for normal drops).
    /// Used in 3.0.8 to block same-IP accounts from picking up a red player's dropped gear.
    pub dropped_by_account: String,
}

// ── Protocol messages (lightweight in-memory; not FlatBuffers structs) ────────

/// Brief character info for the char-select screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharBrief {
    pub name: String,
    pub level: u8,
    pub profession: Profession,
    pub gender: Gender,
    pub map: String,
    pub portrait: u8,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum FriendRelationKind {
    Enemy,
    Blocked,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MoveCommandKind {
    Start,
    Checkpoint,
    Stop,
    Cancel,
    TeleportRequest,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MoveInputKind {
    Unknown,
    ClickToMove,
    Keyboard,
    AutoPath,
    Scripted,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MoveAckKind {
    Ack,
    Stale,
    Correction,
    Resync,
    Rejected,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MoveRejectReason {
    None,
    StaleSequence,
    InvalidMap,
    Blocked,
    SpeedLimit,
    TooFarFromConfirmed,
    SessionNotReady,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum EntityMoveKind {
    Start,
    Checkpoint,
    Stop,
    Teleport,
    Despawn,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MotionPlanSource {
    Manual,
    Assistant,
    Scripted,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MotionStopReason {
    Arrived,
    ManualOverride,
    Replanned,
    Blocked,
    ActorStateChanged,
    MapChanged,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct MovePoint {
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MoveCommand {
    pub client_move_seq: u32,
    pub client_time_ms: u64,
    pub map_id: String,
    pub kind: MoveCommandKind,
    pub input: MoveInputKind,
    pub from: MovePoint,
    pub to: MovePoint,
    pub speed: u16,
    pub direction: u8,
    pub mounted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MoveAck {
    pub acked_client_move_seq: u32,
    pub server_move_seq: u32,
    pub server_time_ms: u64,
    pub map_id: String,
    pub kind: MoveAckKind,
    pub reason: MoveRejectReason,
    pub position: MovePoint,
    pub direction: u8,
    pub speed: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntityMovement {
    pub entity_id: String,
    pub map_id: String,
    pub server_move_seq: u32,
    pub server_time_ms: u64,
    pub kind: EntityMoveKind,
    pub from: MovePoint,
    pub to: MovePoint,
    pub speed: u16,
    pub direction: u8,
    pub mounted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActorMotionPlan {
    pub movement_id: u64,
    pub actor_id: String,
    pub map_id: String,
    pub server_started_at_ms: u64,
    pub from: MovePoint,
    pub waypoints: Vec<MovePoint>,
    pub speed: u16,
    pub direction: u8,
    pub mounted: bool,
    pub source: MotionPlanSource,
    pub run_id: u64,
    pub assistant_runtime_revision: u64,
    /// Original DoRun request, not the path's effective endpoint.
    #[serde(default)]
    pub requested_destination: Option<MovePoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActorRunReaffirmed {
    pub movement_id: u64,
    pub reaffirm_seq: u64,
    pub actor_id: String,
    pub map_id: String,
    pub server_time_ms: u64,
    pub position: MovePoint,
    /// Raw DoRun destination, not the path's effective endpoint.
    pub destination: MovePoint,
    pub speed: u16,
    pub run_id: u64,
    pub assistant_runtime_revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuildDecision {
    Reject,
    Accept,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuildViewScope {
    Own,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuildOperation {
    Inspect,
    Create,
    Apply,
    DecideApplication,
    Invite,
    DecideInvitation,
    PublishNotice,
    DeleteNotice,
    AssignRank,
    AssignTitle,
    Kick,
    Leave,
    TransferMaster,
    Dissolve,
    Donate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuildMemberDeltaKind {
    Upsert,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuildNoticeDeltaKind {
    Upsert,
    Remove,
}

/// Client → Server messages.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum C2sMsg {
    AssistantSnapshotRequest {
        client_request_id: u64,
    },
    AssistantStatisticsRefresh {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
    },
    AssistantStatisticsClear {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
        expected_statistics_sequence: u64,
    },
    AssistantStatisticsImport {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
        expected_statistics_sequence: u64,
        statistics: AssistantStatistics,
    },
    CompanionAttack {
        map_id: String,
        target_id: String,
    },
    CompanionMove {
        map_id: String,
        x: u16,
        y: u16,
    },
    /// Plain left click on a combat object (`m_Spc.m_Object`); empty clears.
    CombatObject {
        map_id: String,
        target_id: String,
    },
    /// Log in again with the in-memory resume token after a dropped link
    /// (`C2sResume`); answered exactly like `Login`.
    Resume {
        token: String,
        version: u32,
        client_kind: ClientKind,
        locale: crate::i18n::RequestedLocale,
    },
    /// Forget a remembered login on the server (`C2sRevokeResume`).
    RevokeResume {
        token: String,
    },
    /// Transport latency probe; echoed as `S2cPong` without game state.
    Ping {
        nonce: u32,
    },
    /// 日志 page request (`C2sPlayerLogRequest`), answered on the transport
    /// loop with an `S2cPlayerLogPage` frame.
    PlayerLogRequest {
        before_seq: u64,
        limit: u16,
        category: crate::player_log::PlayerLogCategory,
    },
    /// 福利 status or claim (`C2sWelfareRequest`), answered with a complete
    /// `S2cWelfareStatus` frame.
    WelfareRequest {
        action: crate::welfare::WelfareAction,
        tier: u8,
        /// Batch 4: the 成就 id of `ClaimAchievement` (empty otherwise).
        key: String,
    },
    /// 邮箱 status, read, claim or delete (`C2sMailboxRequest`), answered
    /// with a complete `S2cMailboxStatus` frame.
    MailboxRequest {
        action: crate::mailbox::MailboxAction,
        mail_id: u64,
    },
    /// 问题反馈 (`C2sFeedback`), answered with an `S2cFeedbackResult` frame.
    Feedback {
        text: String,
        details: String,
    },
    /// XLQY 3.0 live gameplay actions (`C2sV3Action`), answered with `S2cV3State`.
    V3Action {
        action: crate::v3::codec::V3ActionKind,
        param_str: String,
        param_u64: u64,
        min_tier: u8,
        min_affixes: u8,
        min_gold_affixes: u8,
        #[serde(default)]
        filter: crate::v3::codec::V3EquipFilterWire,
    },
    /// 挂机 status or setting (`C2sAfkRequest`: 离线挂机; the removed 任务挂机
    /// actions are refused), answered with a complete `S2cAfkStatus` frame.
    AfkRequest {
        request: crate::afk::AfkRequest,
    },
    /// Windows `NM_SPC_JUMP`: Alt+left-click jump from the client's frame
    /// position to `dest`. Mid-flight positions arrive as `Move` checkpoints.
    Jump {
        x: u16,
        y: u16,
        dest_x: u16,
        dest_y: u16,
    },
    /// 欧冶子 one-step upgrade window (preview / confirm / close).
    EquipmentUpgrade {
        action: crate::equipment_upgrade::EquipmentUpgradeAction,
        /// Confirm only: the target template the preview showed.
        target_template_id: String,
        /// 升级装备 or 锻造神器 (appended 2026-11-19).
        #[serde(default)]
        mode: crate::equipment_upgrade::EquipmentUpgradeMode,
    },
    /// 欧冶子 洗练 (equipment progression v2).
    EquipmentRefine {
        action: crate::equipment_refine::EquipmentRefineAction,
        lock_mask: u8,
    },
    /// Uncapped single-attribute gem inlay panel.
    EquipmentInlay {
        action: crate::equipment_inlay::EquipmentInlayAction,
        stat: Option<crate::equipment_progression::InlayStat>,
    },
    /// Batch equipment recycle panel (法器/宝器/仙器/神器).
    EquipmentRecycle {
        action: crate::equipment_recycle::EquipmentRecycleAction,
        class_mask: u8,
        auto: crate::equipment_recycle::AutoRecycleRequest,
    },
    Login {
        account: String,
        password: String,
        version: u32,
        /// Appended field; absent on older clients (`Unspecified`).
        client_kind: ClientKind,
        /// Appended i18n field; absent on older clients (Chinese). Resolved
        /// at login: an unknown value is refused (`unsupported_locale`).
        locale: crate::i18n::RequestedLocale,
    },
    /// Create a new account (standalone install); see `C2sRegister`.
    Register {
        account: String,
        password: String,
        version: u32,
        /// Appended field; absent on older clients (`Unspecified`).
        client_kind: ClientKind,
        /// Appended i18n field; absent on older clients (Chinese). Resolved
        /// at login: an unknown value is refused (`unsupported_locale`).
        locale: crate::i18n::RequestedLocale,
    },
    SelectChar {
        name: String,
    },
    /// In-game language switch (`C2sSetLocale`), applied by the transport
    /// loop to every later frame of the session. Resolved like the login
    /// locale: an unknown value is refused and the language is kept.
    SetLocale {
        locale: crate::i18n::RequestedLocale,
    },
    /// Read-only map fetch over the authenticated game transport.
    MapRequest {
        request_id: u64,
        map: String,
    },
    /// Authoritative source-coordinate path query. The transport-level ID is
    /// unique per connection and independent from any actor-local walk token.
    PathRequest {
        request_id: u64,
        map: String,
        start_x: u16,
        start_y: u16,
        end_x: u16,
        end_y: u16,
        mounted: bool,
        strict_source: bool,
    },
    /// Windows `NM_SPC_RUN`: begins a server-authorized movement run.
    Run {
        x: u16,
        y: u16,
        dest_x: u16,
        dest_y: u16,
        speed: u8,
    },
    /// Windows `NM_SPC_POS`: a reached source-path waypoint. The historical
    /// web wire name remains `Move` for backward compatibility.
    Move {
        dest_x: u16,
        dest_y: u16,
    },
    /// Windows `NM_SPC_STAND`: ends the current movement run.
    Stand {
        x: u16,
        y: u16,
        direction: u8,
        appearance_action: u8,
        contact_name: String,
    },
    /// Windows `NM_SPC_SIT`: enter the source meditation state.
    Sit,
    SetMount {
        mounted: bool,
    },
    /// Movement Protocol v2 owning-player prediction command.
    MoveCommand {
        command: MoveCommand,
    },
    /// Windows `SendCommand("复活", method)` plus the source item-script path.
    Revive {
        method: u8,
    },
    Attack {
        target_id: String,
    },
    /// Ctrl+left click on the ground (强制攻击, GameClient GameMain.cpp:736-744):
    /// one swing toward the snapped cell; the server picks any victim.
    /// Encoded as `C2sAttack` with `forced` set.
    ForcedAttack {
        x: u16,
        y: u16,
    },
    DebugActorBars {
        template_id: String,
        pet_combat: bool,
        lethal_preview: bool,
        engage_existing_actor: bool,
        expected_actor_id: String,
        expected_actor_x: u16,
        expected_actor_y: u16,
    },
    DebugSkillFixture {
        skill_id: String,
        level: u8,
        player_dead: bool,
        player_level: u8,
        learned: bool,
    },
    AssistantStart {
        client_request_id: u64,
        expected_runtime_revision: u64,
        expected_config_revision: u64,
    },
    AssistantStop {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
    },
    AssistantUpdateConfig {
        client_request_id: u64,
        run_id: u64,
        expected_runtime_revision: u64,
        expected_config_revision: u64,
        config_version: u32,
        config: StoredAssistantConfig,
    },
    AssistantExchange {
        kind: AssistantExchangeKind,
        running: bool,
    },
    UseSkill {
        skill_id: String,
        skill_name: String,
        target_type: u8,
        target_id: String,
        target_x: u16,
        target_y: u16,
        client_action_id: u64,
    },
    SkillCommand {
        kind: SkillCommandKind,
        skill_id: String,
        slot: u8,
    },
    Chat {
        channel: u8,
        text: String,
        to: String,
        /// What the speaker shows with the line (`C2sChat.show`); empty for none.
        show: String,
    },
    Pickup {
        drop_id: String,
    },
    TalkToNpc {
        npc_id: String,
    },
    ResourceAction {
        npc_id: String,
        interaction: EntityInteraction,
    },
    QuestAction {
        npc_id: String,
        quest_name: String,
        action: String,
    },
    DialogueResponse {
        interaction_id: String,
        node_id: String,
        kind: DialogueResponseKind,
        choice_id: String,
        input_value: String,
    },
    /// Capability-bound completion of one private selected-client fade.
    ScreenFadeComplete {
        interaction_id: String,
        fade_id: String,
    },
    TaskCommand {
        task_id: String,
        kind: TaskCommandKind,
        expected_revision: u64,
    },
    /// Deprecated (quiz removed 2026-11-19): answered with a refusal notice.
    QuestionCommand {
        kind: QuestionCommandKind,
        source_index: u32,
        answer: u8,
        invitation_id: String,
    },
    Equip {
        bag_slot: u16,
    },
    Unequip {
        equip_slot: u8,
    },
    UseItem {
        container: ItemContainer,
        slot: u16,
    },
    /// 批量使用: `quantity` (two or more) uses of one stack in one command.
    UseItemMany {
        container: ItemContainer,
        slot: u16,
        quantity: u16,
    },
    MoveItem {
        from_container: ItemContainer,
        from_slot: u16,
        to_container: ItemContainer,
        to_slot: u16,
    },
    SortBag,
    StoreBatch {
        deposit: bool,
        picks: Vec<(u16, u64)>,
    },
    SplitItem {
        from_slot: u16,
        quantity: u16,
        to_slot: u16,
    },
    DropItem {
        discard_guard: u64,
        bag_slot: u16,
        quantity: u16,
    },
    OpenShop {
        shop_id: String,
        /// Runtime NPC entity identity. Empty is valid only for a globally
        /// accessible cash-shop category.
        npc_id: String,
        cash_menu: bool,
    },
    BuyItem {
        shop_id: String,
        npc_id: String,
        item_name: String,
        quantity: u16,
    },
    SellItem {
        shop_id: String,
        npc_id: String,
        bag_slot: u16,
        quantity: u16,
    },
    TransferStoreGold {
        /// Positive deposits carried gold; negative withdraws stored gold.
        amount: i64,
    },
    DiscardGold {
        amount: u64,
    },
    ItemService {
        service: ItemService,
        container: ItemContainer,
        slot: u16,
        all_items: bool,
        shop_id: String,
        npc_id: String,
    },
    ItemCommand {
        discard_guard: u64,
        command: ItemCommand,
        container: ItemContainer,
        slot: u16,
        value: String,
    },
    VendingCommand {
        command: VendingCommand,
        target_id: String,
        slot: u8,
        unit_price: u64,
        advertisement: String,
    },
    BuyVendingItem {
        seller_id: String,
        slot: u8,
        quantity: u16,
        expected_unit_price: u64,
    },
    TradeCommand {
        command: TradeCommand,
        target_id: String,
        partner_name: String,
        bag_slot: u16,
        offer_slot: u8,
        gold: u64,
    },
    Craft {
        discard_guard: u64,
        action: u8,
        recipe: String,
        quantity: u8,
    },
    /// `C2sCraft { prompt: true }`: the 炼化 (14) / 升华 (15) cost confirm of
    /// the first Combined-box item (CheckRefine / CheckSublime). Runs nothing.
    CraftPrompt {
        action: u8,
    },
    AllocStat {
        stat: String,
        points: i32,
    },
    UsePortal {
        portal_id: String,
    },
    TeamInvite {
        target: String,
    },
    TeamAccept {
        leader: String,
    },
    TeamLeave,
    TeamKick {
        target: String,
    },
    SetPortrait {
        portrait: u8,
    },
    TeamControl {
        kind: TeamControlKind,
        target: String,
        mode: u8,
    },
    FriendAdd {
        name: String,
    },
    FriendRemove {
        name: String,
    },
    FriendInspect {
        name: String,
    },
    FriendDecision {
        requester: String,
        accept: bool,
    },
    FriendRelationSet {
        name: String,
        kind: FriendRelationKind,
        present: bool,
    },
    Duel {
        target: String,
    },
    SetPkMode {
        mode: i32,
    },
    // Tier 3
    GuildInspect {
        client_request_id: u64,
        target: String,
    },
    GuildCreate {
        client_request_id: u64,
        expected_revision: u64,
        name: String,
    },
    GuildApply {
        client_request_id: u64,
        expected_revision: u64,
        officer: String,
    },
    GuildApplicationDecision {
        client_request_id: u64,
        expected_revision: u64,
        applicant: String,
        decision: GuildDecision,
    },
    GuildInvite {
        client_request_id: u64,
        expected_revision: u64,
        target: String,
    },
    GuildInvitationDecision {
        client_request_id: u64,
        expected_revision: u64,
        guild_name: String,
        decision: GuildDecision,
    },
    GuildPublishNotice {
        client_request_id: u64,
        expected_revision: u64,
        text: String,
    },
    GuildDeleteNotice {
        client_request_id: u64,
        expected_revision: u64,
        notice_id: u64,
    },
    GuildAssignRank {
        client_request_id: u64,
        expected_revision: u64,
        target: String,
        rank: String,
    },
    GuildAssignTitle {
        client_request_id: u64,
        expected_revision: u64,
        target: String,
        title: String,
    },
    GuildLeave {
        client_request_id: u64,
        expected_revision: u64,
        reason: String,
    },
    GuildKick {
        client_request_id: u64,
        expected_revision: u64,
        target: String,
        reason: String,
    },
    GuildTransferMaster {
        client_request_id: u64,
        expected_revision: u64,
        target: String,
        reason: String,
    },
    GuildDissolve {
        client_request_id: u64,
        expected_revision: u64,
        reason: String,
    },
    GuildDonate {
        client_request_id: u64,
        expected_revision: u64,
        gold: u64,
    },
    Marry {
        partner: String,
    },
    MarryAccept {
        partner: String,
    },
    Divorce,
    Ascend {
        path: u8,
    },
    TopTenRequest {
        category: u8,
    },
    Quit,
    /// Request explicit character creation. Gender, portrait, and profession
    /// retain the selected source's WORD width so invalid client input remains
    /// observable to the authoritative validation layer.
    CreateChar {
        name: String,
        gender: u16,
        portrait: u16,
        profession: u16,
    },
    /// 删除角色 from the character lobby: soft-delete the named character of
    /// the authenticated account (source CharSelect.cpp:296-311).
    DeleteChar {
        name: String,
    },
}

impl C2sMsg {
    /// Every command's name, as [`C2sMsg::name`] gives it.
    pub const NAMES: [&'static str; 111] = [
        "AssistantSnapshotRequest",
        "AssistantStatisticsRefresh",
        "AssistantStatisticsClear",
        "AssistantStatisticsImport",
        "CompanionAttack",
        "CompanionMove",
        "CombatObject",
        "Resume",
        "RevokeResume",
        "Ping",
        "PlayerLogRequest",
        "WelfareRequest",
        "MailboxRequest",
        "Feedback",
        "V3Action",
        "AfkRequest",
        "Jump",
        "EquipmentUpgrade",
        "EquipmentRefine",
        "EquipmentInlay",
        "EquipmentRecycle",
        "Login",
        "Register",
        "SelectChar",
        "SetLocale",
        "MapRequest",
        "PathRequest",
        "Run",
        "Move",
        "Stand",
        "Sit",
        "SetMount",
        "MoveCommand",
        "Revive",
        "Attack",
        "ForcedAttack",
        "DebugActorBars",
        "DebugSkillFixture",
        "AssistantStart",
        "AssistantStop",
        "AssistantUpdateConfig",
        "AssistantExchange",
        "UseSkill",
        "SkillCommand",
        "Chat",
        "Pickup",
        "TalkToNpc",
        "ResourceAction",
        "QuestAction",
        "DialogueResponse",
        "ScreenFadeComplete",
        "TaskCommand",
        "QuestionCommand",
        "Equip",
        "Unequip",
        "UseItem",
        "MoveItem",
        "SortBag",
        "StoreBatch",
        "SplitItem",
        "DropItem",
        "OpenShop",
        "BuyItem",
        "SellItem",
        "TransferStoreGold",
        "DiscardGold",
        "ItemService",
        "ItemCommand",
        "VendingCommand",
        "BuyVendingItem",
        "TradeCommand",
        "Craft",
        "CraftPrompt",
        "AllocStat",
        "UsePortal",
        "TeamInvite",
        "TeamAccept",
        "TeamLeave",
        "TeamKick",
        "SetPortrait",
        "TeamControl",
        "FriendAdd",
        "FriendRemove",
        "FriendInspect",
        "FriendDecision",
        "FriendRelationSet",
        "Duel",
        "SetPkMode",
        "GuildInspect",
        "GuildCreate",
        "GuildApply",
        "GuildApplicationDecision",
        "GuildInvite",
        "GuildInvitationDecision",
        "GuildPublishNotice",
        "GuildDeleteNotice",
        "GuildAssignRank",
        "GuildAssignTitle",
        "GuildLeave",
        "GuildKick",
        "GuildTransferMaster",
        "GuildDissolve",
        "GuildDonate",
        "Marry",
        "MarryAccept",
        "Divorce",
        "Ascend",
        "TopTenRequest",
        "Quit",
        "CreateChar",
        "DeleteChar",
    ];

    /// The command's name: its kind, for routing and logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::AssistantSnapshotRequest { .. } => "AssistantSnapshotRequest",
            Self::AssistantStatisticsRefresh { .. } => "AssistantStatisticsRefresh",
            Self::AssistantStatisticsClear { .. } => "AssistantStatisticsClear",
            Self::AssistantStatisticsImport { .. } => "AssistantStatisticsImport",
            Self::CompanionAttack { .. } => "CompanionAttack",
            Self::CompanionMove { .. } => "CompanionMove",
            Self::CombatObject { .. } => "CombatObject",
            Self::Resume { .. } => "Resume",
            Self::RevokeResume { .. } => "RevokeResume",
            Self::Ping { .. } => "Ping",
            Self::PlayerLogRequest { .. } => "PlayerLogRequest",
            Self::WelfareRequest { .. } => "WelfareRequest",
            Self::MailboxRequest { .. } => "MailboxRequest",
            Self::Feedback { .. } => "Feedback",
            Self::V3Action { .. } => "V3Action",
            Self::AfkRequest { .. } => "AfkRequest",
            Self::Jump { .. } => "Jump",
            Self::EquipmentUpgrade { .. } => "EquipmentUpgrade",
            Self::EquipmentRefine { .. } => "EquipmentRefine",
            Self::EquipmentInlay { .. } => "EquipmentInlay",
            Self::EquipmentRecycle { .. } => "EquipmentRecycle",
            Self::Login { .. } => "Login",
            Self::Register { .. } => "Register",
            Self::SelectChar { .. } => "SelectChar",
            Self::SetLocale { .. } => "SetLocale",
            Self::MapRequest { .. } => "MapRequest",
            Self::PathRequest { .. } => "PathRequest",
            Self::Run { .. } => "Run",
            Self::Move { .. } => "Move",
            Self::Stand { .. } => "Stand",
            Self::Sit => "Sit",
            Self::SetMount { .. } => "SetMount",
            Self::MoveCommand { .. } => "MoveCommand",
            Self::Revive { .. } => "Revive",
            Self::Attack { .. } => "Attack",
            Self::ForcedAttack { .. } => "ForcedAttack",
            Self::DebugActorBars { .. } => "DebugActorBars",
            Self::DebugSkillFixture { .. } => "DebugSkillFixture",
            Self::AssistantStart { .. } => "AssistantStart",
            Self::AssistantStop { .. } => "AssistantStop",
            Self::AssistantUpdateConfig { .. } => "AssistantUpdateConfig",
            Self::AssistantExchange { .. } => "AssistantExchange",
            Self::UseSkill { .. } => "UseSkill",
            Self::SkillCommand { .. } => "SkillCommand",
            Self::Chat { .. } => "Chat",
            Self::Pickup { .. } => "Pickup",
            Self::TalkToNpc { .. } => "TalkToNpc",
            Self::ResourceAction { .. } => "ResourceAction",
            Self::QuestAction { .. } => "QuestAction",
            Self::DialogueResponse { .. } => "DialogueResponse",
            Self::ScreenFadeComplete { .. } => "ScreenFadeComplete",
            Self::TaskCommand { .. } => "TaskCommand",
            Self::QuestionCommand { .. } => "QuestionCommand",
            Self::Equip { .. } => "Equip",
            Self::Unequip { .. } => "Unequip",
            Self::UseItem { .. } => "UseItem",
            // One wire command with a quantity: `UseItem` is its registered name.
            Self::UseItemMany { .. } => "UseItem",
            Self::MoveItem { .. } => "MoveItem",
            Self::SortBag => "SortBag",
            Self::StoreBatch { .. } => "StoreBatch",
            Self::SplitItem { .. } => "SplitItem",
            Self::DropItem { .. } => "DropItem",
            Self::OpenShop { .. } => "OpenShop",
            Self::BuyItem { .. } => "BuyItem",
            Self::SellItem { .. } => "SellItem",
            Self::TransferStoreGold { .. } => "TransferStoreGold",
            Self::DiscardGold { .. } => "DiscardGold",
            Self::ItemService { .. } => "ItemService",
            Self::ItemCommand { .. } => "ItemCommand",
            Self::VendingCommand { .. } => "VendingCommand",
            Self::BuyVendingItem { .. } => "BuyVendingItem",
            Self::TradeCommand { .. } => "TradeCommand",
            Self::Craft { .. } => "Craft",
            Self::CraftPrompt { .. } => "CraftPrompt",
            Self::AllocStat { .. } => "AllocStat",
            Self::UsePortal { .. } => "UsePortal",
            Self::TeamInvite { .. } => "TeamInvite",
            Self::TeamAccept { .. } => "TeamAccept",
            Self::TeamLeave => "TeamLeave",
            Self::TeamKick { .. } => "TeamKick",
            Self::SetPortrait { .. } => "SetPortrait",
            Self::TeamControl { .. } => "TeamControl",
            Self::FriendAdd { .. } => "FriendAdd",
            Self::FriendRemove { .. } => "FriendRemove",
            Self::FriendInspect { .. } => "FriendInspect",
            Self::FriendDecision { .. } => "FriendDecision",
            Self::FriendRelationSet { .. } => "FriendRelationSet",
            Self::Duel { .. } => "Duel",
            Self::SetPkMode { .. } => "SetPkMode",
            Self::GuildInspect { .. } => "GuildInspect",
            Self::GuildCreate { .. } => "GuildCreate",
            Self::GuildApply { .. } => "GuildApply",
            Self::GuildApplicationDecision { .. } => "GuildApplicationDecision",
            Self::GuildInvite { .. } => "GuildInvite",
            Self::GuildInvitationDecision { .. } => "GuildInvitationDecision",
            Self::GuildPublishNotice { .. } => "GuildPublishNotice",
            Self::GuildDeleteNotice { .. } => "GuildDeleteNotice",
            Self::GuildAssignRank { .. } => "GuildAssignRank",
            Self::GuildAssignTitle { .. } => "GuildAssignTitle",
            Self::GuildLeave { .. } => "GuildLeave",
            Self::GuildKick { .. } => "GuildKick",
            Self::GuildTransferMaster { .. } => "GuildTransferMaster",
            Self::GuildDissolve { .. } => "GuildDissolve",
            Self::GuildDonate { .. } => "GuildDonate",
            Self::Marry { .. } => "Marry",
            Self::MarryAccept { .. } => "MarryAccept",
            Self::Divorce => "Divorce",
            Self::Ascend { .. } => "Ascend",
            Self::TopTenRequest { .. } => "TopTenRequest",
            Self::Quit => "Quit",
            Self::CreateChar { .. } => "CreateChar",
            Self::DeleteChar { .. } => "DeleteChar",
        }
    }
}

/// What a system line is about (`SystemKind` on the wire).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemLineKind {
    /// To everybody.
    Announcement,
    /// Why something did not happen.
    Refusal,
    /// Experience, money, materials.
    Gain,
    /// 仙侣助手.
    Assistant,
    /// Friends, partner, team, guild.
    Social,
    /// Non-urgent player celebrations (他人喜报).
    Celebration,
}

/// Server → Client messages.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum S2cMsg {
    MountAppearance {
        sprite: Option<crate::mount_appearance::MountSpriteDescriptor>,
    },
    EquipmentUpgradePreview(crate::equipment_upgrade::EquipmentUpgradePreview),
    EquipmentUpgradeResult(crate::equipment_upgrade::EquipmentUpgradeResult),
    EquipmentRefineState(crate::equipment_refine::EquipmentRefineState),
    EquipmentInlayState(crate::equipment_inlay::EquipmentInlayState),
    EquipmentRecycleState(crate::equipment_recycle::EquipmentRecycleState),
    LoginOk {
        chars: Vec<CharBrief>,
    },
    LoginFail {
        reason: String,
    },
    EnterMap {
        map_id: String,
        x: u16,
        y: u16,
        direction: Option<u8>,
        npcs: Vec<NpcView>,
        items: Vec<FloorItemView>,
        pk_mode: u8,
        /// Map-exit markers (source transition-trap centres); empty from
        /// legacy senders.
        #[serde(default)]
        portals: Vec<MapPortalView>,
    },
    MapPkMode {
        map_id: String,
        pk_mode: u8,
    },
    StateUpdate {
        life: i32,
        life_max: i32,
        mana: i32,
        mana_max: i32,
        thew: i32,
        thew_max: i32,
        dander: i32,
        dander_max: i32,
        level: u8,
        exp: i64,
        speed: u8,
        mounted: bool,
        mount_id: u8,
        dead: bool,
        item_locked: bool,
        on_sale: bool,
        sale_ad: String,
        asc_class: AscClass,
        asc_path: AscPath,
        profession: Profession,
        recover_life: i32,
        recover_thew: i32,
        recover_mana: i32,
        recover_dander: i32,
        /// Source-ordered `m_UseSkillList`, `m_BeSkillList`, then
        /// `m_SysSkillList` presentation snapshot.
        status_effects: Vec<ActiveStatusEffect>,
        /// 变速/定身/眩晕 countdowns for the top status label and input gate.
        control: ControlTimers,
    },
    MoveResult {
        x: u16,
        y: u16,
        accepted: bool,
    },
    /// Movement Protocol v2 owner-only ack/correction.
    MoveAck {
        ack: MoveAck,
    },
    AttrUpdate {
        strength: i32,
        celerity: i32,
        body: i32,
        soul: i32,
        base_pts: i32,
        phys_atk: i32,
        magic_atk: i32,
        phys_def: i32,
        accuracy: i32,
        dodge: i32,
        life_max: i32,
        mana_max: i32,
        thew_max: i32,
        magic_def: i32,
        fight_pts: i32,
        live_pts: i32,
        numen: i32,
        pk: i32,
        fame: i32,
        honor: i32,
        rank: i32,
        flower: String,
        married: bool,
        partner: String,
        favor: i32,
        master: String,
        prentice: String,
        attack_wu_xing: WuXing,
        defend_wu_xing: WuXing,
        fire_atk: i32,
        lightning_atk: i32,
        ice_atk: i32,
        poison_atk: i32,
        fire_def: i32,
        lightning_def: i32,
        ice_def: i32,
        poison_def: i32,
    },
    NpcUpdate {
        id: String,
        hp: i32,
    },
    NpcDied {
        id: String,
        name: String,
        drops: Vec<String>,
        /// Life before the killing blow, shown by source `RecvNpcDie`.
        life_before_death: i32,
    },
    NpcSpawned {
        npc: NpcView,
    },
    NpcVisibility {
        map_id: String,
        origin_x: u16,
        origin_y: u16,
        npcs: Vec<NpcView>,
        items: Vec<FloorItemView>,
    },
    NpcChanged {
        npc: NpcView,
    },
    NpcDespawned {
        id: String,
    },
    /// Windows `NM_SPC_RUN` broadcast for an already-visible nearby player.
    /// Accepted `Pos` checkpoints remain sender-private.
    PlayerRun {
        id: String,
        x: u16,
        y: u16,
        dest_x: u16,
        dest_y: u16,
        speed: u8,
    },
    /// 过关特效: a 通天塔 floor, 灵兽谷 wave or 御风台 checkpoint was cleared
    /// (`S2cStageCleared`, `crate::stage_clear`); clients play fireworks.
    StageCleared {
        /// `crate::stage_clear::{TOWER, BEAST_VALLEY, WIND_TERRACE}`.
        activity: u8,
        /// The cleared stage, 1-based (通天塔: the floor).
        stage: u16,
        /// Stages of the run; 0 when open-ended.
        stages: u16,
        /// The whole run was cleared.
        finished: bool,
        title: String,
    },
    /// Windows `NM_SPC_JUMP` rebroadcast: nearby clients play the jump arc
    /// from the server-authoritative start to the requested landing point.
    PlayerJump {
        entity_id: String,
        from_x: u16,
        from_y: u16,
        to_x: u16,
        to_y: u16,
    },
    /// Windows `NM_SPC_STAND` broadcast with the client's raw frame coordinates;
    /// the source server keeps its last accepted Pos independently.
    PlayerStand {
        id: String,
        x: u16,
        y: u16,
        direction: u8,
        appearance_action: u8,
        contact_name: String,
    },
    /// Movement Protocol v2 remote-player/entity replication.
    EntityMovement {
        movement: EntityMovement,
    },
    ActorMotionPlan {
        plan: ActorMotionPlan,
    },
    ActorRunReaffirmed {
        reaffirmed: ActorRunReaffirmed,
    },
    ActorMotionStopped {
        movement_id: u64,
        actor_id: String,
        map_id: String,
        server_time_ms: u64,
        position: MovePoint,
        direction: u8,
        reason: MotionStopReason,
    },
    /// Windows `NM_SPC_SIT` broadcast.
    PlayerSit {
        id: String,
    },
    /// Authoritative presentation outcome. Dedicated state messages retain
    /// ownership of durable HP, inventory, floor-item, and map mutation.
    ActionResult {
        kind: ActionKind,
        result: ActionResultKind,
        actor_id: String,
        target_id: String,
        ability: String,
        actor_x: u16,
        actor_y: u16,
        target_x: u16,
        target_y: u16,
        direction: u8,
        damage: i32,
        target_life: i32,
        target_life_max: i32,
        critical: bool,
        item_name: String,
        quantity: u32,
        map_id: String,
        reason: String,
        skill_id: String,
        client_action_id: u64,
    },
    AssistantSnapshot {
        run_id: u64,
        runtime_revision: u64,
        config_revision: u64,
        phase: AssistantRuntimePhase,
        reason: AssistantRuntimeStopReason,
        target_entity_id: String,
        current_skill_id: String,
        started_at_server_ms: u64,
        config_version: u32,
        validated_config: StoredAssistantConfig,
        statistics: AssistantStatistics,
        run_checkbox_checked: bool,
    },
    AssistantStateChanged {
        run_id: u64,
        runtime_revision: u64,
        config_revision: u64,
        phase: AssistantRuntimePhase,
        reason: AssistantRuntimeStopReason,
        target_entity_id: String,
        current_skill_id: String,
        changed_at_server_ms: u64,
        run_checkbox_checked: bool,
    },
    AssistantControlResult {
        client_request_id: u64,
        run_id: u64,
        runtime_revision: u64,
        config_revision: u64,
        kind: AssistantControlResultKind,
        reason: String,
    },
    AssistantConfigChanged {
        config_revision: u64,
        config_version: u32,
        validated_config: StoredAssistantConfig,
        changed_at_server_ms: u64,
    },
    /// One server-owned source magic release or concrete object retirement.
    ///
    /// Decimal strings preserve the full 64-bit cast/seed identities through
    /// JavaScript without IEEE-754 truncation.
    SkillPresentation {
        kind: SkillPresentationKind,
        cast_id: String,
        geometry_seed: String,
        actor_id: String,
        target_id: String,
        skill_id: String,
        level: u8,
        actor_x: u16,
        actor_y: u16,
        target_x: u16,
        target_y: u16,
        direction: u8,
        geometry_phase: u16,
        retire_x: u16,
        retire_y: u16,
        explode: bool,
        map_id: String,
        timer_carry: u8,
        duration_ms: u32,
    },
    /// One private selected-client canvas-brightness transition.
    ScreenFade {
        interaction_id: String,
        fade_id: String,
        sequence: String,
        from_level: u8,
        target_level: u8,
        step_ms: u16,
        first_step_immediate: bool,
        requires_completion: bool,
    },
    /// One typed map-wide task presentation. Each recipient applies a
    /// self-attached effect or starts one connection-local weather layer.
    MapPresentation {
        event_id: String,
        map_id: String,
        kind: MapPresentationKind,
        definition_id: String,
    },
    /// One private, connection-local removal from the selected-client task
    /// window. This does not mutate the authoritative source task log.
    VisibleTaskLogDeleted {
        event_id: String,
        task_id: String,
    },
    /// One private request to open an already-synchronized source panel.
    TaskPanel {
        kind: TaskPanelKind,
        value: String,
        npc_id: String,
    },
    PlayerHit {
        target: String,
        attacker: String,
        damage: i32,
        element: WuXing,
        is_crit: bool,
        is_miss: bool,
    },
    Chat {
        channel: u8,
        from: String,
        to: String,
        text: String,
    },
    /// A chat line that shows an item, a pet or a mount of the speaker.
    ChatShown {
        channel: u8,
        from: String,
        to: String,
        text: String,
        item: Box<ItemSlot>,
    },
    /// System line for an item that entered the bag (RecvSpcGetItem,
    /// GameClient GameMain.cpp:2347-2352): `S2cChat` on the system channel
    /// with `item_receipt` set, so the client can gate it on 物品提示.
    ItemReceived {
        text: String,
    },
    /// Any other system line that tells what it is about
    /// (`chat_channel::system_line`), so that a player can hide its kind.
    SystemLine {
        kind: SystemLineKind,
        text: String,
    },
    Inventory {
        inv: Inventory,
        gold: u64,
        store_gold: u64,
        item_gold: u64,
        cloth_appearance: u16,
        weapon_appearance: u16,
    },
    GoldUpdate {
        gold: u64,
        store_gold: u64,
    },
    SkillList {
        skills: Vec<SkillEntry>,
        quick_skill_ids: Vec<String>,
    },
    QuestResult {
        npc_name: String,
        messages: Vec<String>,
        items: Vec<(String, u16)>,
        exp: i64,
        gold_delta: i64,
        gold: u64,
    },
    DialogueNode {
        interaction_id: String,
        node_id: String,
        npc_id: String,
        kind: DialogueNodeKind,
        speaker: String,
        portrait: String,
        text: String,
        choices: Vec<DialogueChoice>,
        input_max_bytes: u16,
        requires_response: bool,
        allow_cancel: bool,
        password_input: bool,
        presentation: DialoguePresentation,
    },
    /// Private selected `角色改名` / reciprocal `结缘` presentation.
    /// Nearby observers receive an old-player despawn followed by a new-player
    /// spawn instead of this owner-only notification.
    PlayerRenamed {
        old_name: String,
        new_name: String,
        self_renamed: bool,
    },
    TaskSnapshot {
        transition_seq: u64,
        server_time_epoch_seconds: i64,
        records: Vec<TaskLifecycleRecord>,
        objectives: Vec<TaskObjectiveRecord>,
        variables: Vec<(String, i32)>,
        strings: Vec<(String, String)>,
        source_logs: Vec<(String, i32)>,
        source_kill_counts: Vec<(String, u32)>,
        timers: Vec<TaskPresentationTimer>,
        first_inventory_counts: Vec<(String, u32)>,
    },
    ShopList {
        shop_id: String,
        kind: ShopKind,
        npc_id: String,
        npc_name: String,
        items: Vec<ShopItemView>,
    },
    ShopResult {
        ok: bool,
        reason: String,
        shop_id: String,
        item_name: String,
        quantity: u16,
        currency: ShopCurrency,
        unit_price: u64,
        total_price: u64,
        gold: u64,
        store_gold: u64,
        item_gold: u64,
    },
    VendingView {
        seller_id: String,
        seller_name: String,
        advertisement: String,
        listings: Vec<VendingListing>,
    },
    VendingResult {
        command: VendingCommand,
        ok: bool,
        reason: String,
        seller_id: String,
        slot: u8,
        item_name: String,
        quantity: u16,
        unit_price: u64,
        total_price: u64,
        gold: u64,
        on_sale: bool,
        advertisement: String,
        /// Set only on the seller's completed-purchase result.
        buyer_name: String,
    },
    VendingWords {
        seller_id: String,
        seller_name: String,
        words: Vec<VendingWord>,
    },
    TradeInvitation {
        requester_id: String,
        requester_name: String,
    },
    TradeState {
        active: bool,
        completed: bool,
        session_id: String,
        partner_name: String,
        self_items: Vec<TradeOfferItem>,
        partner_items: Vec<TradeOfferItem>,
        self_gold: u64,
        partner_gold: u64,
        self_locked: bool,
        partner_locked: bool,
        self_confirmed: bool,
        partner_confirmed: bool,
        reason: String,
    },
    CraftResult {
        phase: CraftPhase,
        ok: bool,
        action: u8,
        operation: String,
        recipe: String,
        output: String,
        quantity: u16,
        consumed: Vec<String>,
        reason: String,
        delay_seconds: u8,
        gold: u64,
        numen: i32,
        skill_name: String,
        skill_level: u8,
        skill_exp: i32,
        remaining: u8,
    },
    LevelUp {
        level: u8,
        base_pts: i32,
    },
    FloorItem {
        item: FloorItemView,
        appeared: bool,
    },
    TeamUpdate {
        leader: String,
        members: Vec<TeamMember>,
        exp_mode: u8,
        item_mode: u8,
        inspection: Option<Box<TeamInspection>>,
    },
    TeamInvitation {
        leader: String,
        active: bool,
    },
    TeamApplication {
        applicant: String,
        active: bool,
    },
    Kick {
        reason: String,
    },
    PkUpdate {
        pk: i32,
        honor: i32,
        fame: i32,
        feud_lock_remaining_ms: u64,
        is_red: bool,
    },
    FriendList {
        friends: Vec<FriendEntry>,
    },
    FriendProfile {
        name: String,
        favor: i32,
        level: i32,
        fame: i32,
        partner: String,
        profession: String,
        guild: String,
        relation: String,
        location: String,
        portrait: i32,
        gender: Gender,
        married: bool,
    },
    FriendInvitation {
        requester: String,
        active: bool,
    },
    FriendRelations {
        enemies: Vec<String>,
        blocked: Vec<String>,
    },
    DuelResult {
        winner: String,
        loser: String,
    },
    // Tier 3
    GuildInfo {
        revision: u64,
        scope: GuildViewScope,
        name: String,
        master: String,
        level: i32,
        exp: i64,
        fame: i32,
        money: i64,
        members: Vec<GuildMemberView>,
        notices: Vec<GuildNoticeView>,
    },
    GuildUpdate {
        name: String,
        level: i32,
        exp: i64,
        fame: i32,
        money: i64,
        member_count: usize,
    },
    GuildMemberDelta {
        guild_name: String,
        revision: u64,
        kind: GuildMemberDeltaKind,
        member: Option<GuildMemberView>,
        member_name: String,
    },
    GuildNoticeDelta {
        guild_name: String,
        revision: u64,
        kind: GuildNoticeDeltaKind,
        notice: Option<GuildNoticeView>,
        notice_id: u64,
    },
    GuildInvitation {
        request_id: u64,
        guild_name: String,
        inviter: String,
        expires_at_unix_ms: u64,
        guild_revision: u64,
    },
    GuildApplication {
        request_id: u64,
        guild_name: String,
        applicant: String,
        applicant_level: u8,
        expires_at_unix_ms: u64,
    },
    GuildCommandResult {
        client_request_id: u64,
        operation: GuildOperation,
        ok: bool,
        reason: String,
        guild_revision: u64,
    },
    MarryResult {
        ok: bool,
        partner: String,
        reason: String,
    },
    AscendResult {
        ok: bool,
        new_class: AscClass,
        reason: String,
    },
    TopTen {
        category: u8,
        rows: Vec<TopTenRow>,
    },
    CreateCharResult {
        ok: bool,
        reason: String,
        character: Option<CharBrief>,
    },
    SelectCharFail {
        reason: String,
    },
    /// Outcome of `C2sMsg::DeleteChar`; `name` is the character it concerns.
    DeleteCharResult {
        ok: bool,
        reason: String,
        name: String,
    },
    /// 3.0.8 on-demand scrubbed diagnostic log upload request.
    DiagnosticLogRequest {
        request_id: String,
        upload_url: String,
        token: String,
        expires_unix_ms: u64,
        max_bytes: u32,
        include: String,
    },
}

/// NPC as seen by clients.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NpcView {
    /// Runtime entity identity; clients must send this value in entity actions.
    pub id: String,
    /// Stable source-catalogue identity.
    pub template_id: String,
    /// Stable source-placement identity.
    pub spawn_id: String,
    pub entity_kind: EntityKind,
    pub chr_file: String,
    pub direction: u8,
    pub state: EntityState,
    pub interaction: EntityInteraction,
    pub monster_grade: MonsterGrade,
    pub boss_kind: BossKind,
    pub anchor_x: u16,
    pub anchor_y: u16,
    pub has_anchor: bool,
    pub home_x: u16,
    pub home_y: u16,
    pub name: String,
    pub x: u16,
    pub y: u16,
    pub level: u8,
    pub hp: i32,
    pub hp_max: i32,
    pub element: WuXing,
    /// Player-only source appearance/state fields. They are zero/empty for
    /// non-player entities so NpcView remains one shared nearby-entity shape.
    pub profession: u8,
    pub gender: u8,
    pub asc_class: AscClass,
    pub menpai: String,
    /// `KmMpc::DrawMenpai` paints `帮派名[称号]`. The original keeps the guild
    /// name in a field named `m_Menpai`; we split 门派 from 帮派, so these two
    /// carry the label and `menpai` above stays the sect.
    pub guild_name: String,
    pub guild_title: String,
    pub pk: i32,
    pub honor: i32,
    pub mounted: bool,
    pub mount_id: u8,
    pub speed: u8,
    /// Source `.chr` flight capability for enemies, pets, and summons.
    /// Players use `mounted` instead and always publish this as false.
    pub flying: bool,
    /// Owning character for pets and summons; empty for all other entities.
    /// This is runtime replication metadata, never an independent durable
    /// ownership record.
    #[serde(default)]
    pub owner_name: String,
    /// Player-only source stall state; false/empty for NPC-like entities.
    pub on_sale: bool,
    pub sale_ad: String,
    /// Player-only source equipment projection. Clothes uses zero for the
    /// source default-body alias; weapon zero means no weapon layer.
    pub cloth_appearance: u16,
    pub weapon_appearance: u16,
    /// Source `m_ClothClass`/`m_WeaponClass` (KsSpc.h:93-94): the equipped
    /// item class (1 法 .. 4 神) selecting 衣服特效/武器特效; 0 when absent or
    /// hidden. Broadcast to every observer like NM_SPC_CHANGE/NM_MAP_MPC.
    #[serde(default)]
    pub cloth_class: u8,
    #[serde(default)]
    pub weapon_class: u8,
    /// Mounted player composite (mount + rider, with rider label offsets),
    /// the same descriptor a full snapshot carries. `None` unless mounted;
    /// source NM_SPC_CHANGE updates observers' Mpc m_Mount live.
    #[serde(default)]
    pub mount_appearance: Option<crate::mount_appearance::MountSpriteDescriptor>,
    /// Source `m_StateEffect[EFFECT_HIDE] > 0` (or GM `HIDE` flag). Observer
    /// clients fade hidden teammates to 50% and hidden non-teammates to
    /// near-invisible unless `EFFECT_FIND_HIDE` is active.
    #[serde(default)]
    pub hidden: bool,
    /// XLQY 3.0 Title System: worn cosmetic overhead title (`""` = hidden) and tier `0..=4`.
    #[serde(default)]
    pub active_title: String,
    #[serde(default)]
    pub active_title_tier: u8,
}

/// One map-exit marker: the centre of a source transition trap and the
/// map it leads to. Presentation only; transitions stay server-authorised.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapPortalView {
    pub x: i32,
    pub y: i32,
    pub to: String,
}

/// Floor item as seen by clients.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FloorItemView {
    pub id: String,
    pub name: String,
    pub x: u16,
    pub y: u16,
    pub owner: String,
    /// Complete immutable-on-floor item instance, matching `KsItem::SetNetMsg`.
    pub item: ItemSlot,
}

/// Party member in team roster.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamMember {
    pub name: String,
    pub level: u8,
    pub profession: Profession,
    pub life: i32,
    pub life_max: i32,
    /// Client the member is connected with; `Unspecified` when not connected.
    #[serde(default)]
    pub online_client: ClientKind,
    /// `KsSpc::m_Sex`; the source team list frame is `Profession * 2 + Sex`.
    #[serde(default)]
    pub gender: Gender,
}

/// Private source SeeState/SeeItem response carried by one TeamUpdate.
///
/// Equipment is public to a same-map viewer in the selected server. Detailed
/// attributes, carried items, and gold are filled only for a GM, the target's
/// partner, or a viewer carrying 天眼符.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamInspection {
    pub kind: TeamInspectionKind,
    pub name: String,
    pub map_id: String,
    pub x: u16,
    pub y: u16,
    pub gender: Gender,
    pub portrait: u8,
    pub profession: Profession,
    pub asc_class: u8,
    pub asc_path: u8,
    pub level: u8,
    pub exp: i64,
    pub numen: i32,
    pub fame: i32,
    pub honor: i32,
    pub rank: i32,
    pub flower: String,
    pub married: bool,
    pub partner: String,
    pub favor: i32,
    pub master: String,
    pub prentice: String,
    pub details_visible: bool,
    pub strength: i32,
    pub celerity: i32,
    pub body: i32,
    pub soul: i32,
    pub base_pts: i32,
    pub attack_wu_xing: WuXing,
    pub defend_wu_xing: WuXing,
    pub phys_atk: i32,
    pub phys_def: i32,
    pub magic_atk: i32,
    pub magic_def: i32,
    pub fire_atk: i32,
    pub fire_def: i32,
    pub lightning_atk: i32,
    pub lightning_def: i32,
    pub ice_atk: i32,
    pub ice_def: i32,
    pub poison_atk: i32,
    pub poison_def: i32,
    pub accuracy: i32,
    pub dodge: i32,
    pub life: i32,
    pub life_max: i32,
    pub thew: i32,
    pub thew_max: i32,
    pub mana: i32,
    pub mana_max: i32,
    pub equip: Vec<Option<ItemSlot>>,
    pub bag: Vec<Option<ItemSlot>>,
    pub gold: u64,
}

/// Friend list entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendEntry {
    pub name: String,
    pub online: bool,
    pub map: String,
    pub favor: i32,
    pub other_favor: i32,
    /// Client the friend is connected with; `Unspecified` when offline.
    #[serde(default)]
    pub online_client: ClientKind,
}

/// Guild member as seen in guild info.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuildMemberView {
    pub name: String,
    pub rank: String,  // 职位
    pub title: String, // 称号
    pub level: u8,
    pub online: bool,
    pub contribution: i64,
    /// Client the member is connected with; `Unspecified` when offline.
    #[serde(default)]
    pub online_client: ClientKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuildNoticeView {
    pub id: u64,
    pub author: String,
    pub text: String,
    pub created_at_unix_ms: u64,
}

/// One selected-client `TmNetTopTen` row. The four string cells retain the
/// source packet's presentation boundary instead of exposing ranking internals
/// to the browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopTenRow {
    pub item0: String,
    pub item1: String,
    pub item2: String,
    pub item3: String,
}

#[cfg(test)]
mod entity_metadata_tests {
    use super::{
        BossKind, EntityInteraction, EntityKind, EntityState, ItemContainer, ItemSlot,
        MonsterGrade, PendingItemUse, PendingSkillCast, PendingSkillImpact,
        PendingSkillImpactBudget, PlayerState,
    };
    use std::time::Instant;

    #[test]
    fn every_shared_entity_kind_has_a_distinct_wire_value() {
        let kinds = [
            EntityKind::Player,
            EntityKind::FriendlyNpc,
            EntityKind::TaskObject,
            EntityKind::Enemy,
            EntityKind::Pet,
            EntityKind::Summon,
        ];
        let values: Vec<u8> = kinds.iter().map(|kind| *kind as u8).collect();

        assert_eq!(values, vec![1, 2, 3, 4, 5, 6]);
        for (kind, value) in kinds.into_iter().zip(values) {
            assert_eq!(EntityKind::from_u8(value), kind);
        }
    }

    #[test]
    fn source_actions_keep_zero_based_values_beside_semantic_wire_values() {
        let interactions = [
            EntityInteraction::Talk,
            EntityInteraction::PassiveAttack,
            EntityInteraction::ActiveAttack,
            EntityInteraction::Item,
            EntityInteraction::Dig,
            EntityInteraction::Gather,
        ];
        for (source_action, interaction) in interactions.into_iter().enumerate() {
            assert_eq!(
                EntityInteraction::from_source_action(source_action as u8),
                interaction,
            );
            assert_eq!(EntityInteraction::from_u8(interaction as u8), interaction,);
        }
        assert_eq!(EntityState::from_u8(1), EntityState::Stand);
        assert_eq!(EntityState::from_u8(13), EntityState::Magic);
    }

    #[test]
    fn monster_grade_and_boss_identity_are_independent() {
        assert_eq!(MonsterGrade::from_source_class(0), MonsterGrade::White);
        assert_eq!(MonsterGrade::from_source_class(1), MonsterGrade::Green);
        assert_eq!(MonsterGrade::from_source_class(2), MonsterGrade::Blue);
        assert_eq!(MonsterGrade::from_source_class(3), MonsterGrade::Purple);
        assert_eq!(MonsterGrade::from_source_class(4), MonsterGrade::Gold);
        assert_eq!(MonsterGrade::from_source_class(5), MonsterGrade::Gold);
        assert_eq!(
            MonsterGrade::from_source_class(99),
            MonsterGrade::Unspecified
        );

        assert_eq!(
            BossKind::from_chr_file("/Char/地图/华中/BOSS/九尾狐妖.chr"),
            BossKind::Boss,
        );
        assert_eq!(
            BossKind::from_chr_file("/char/地图/华东/杭州城/七彩锦鸡.chr"),
            BossKind::NotBoss,
        );
        assert_eq!(
            BossKind::from_chr_file("/char/活动/黄金boss外观.chr"),
            BossKind::NotBoss,
            "a name fragment is not an explicit BOSS path segment",
        );
    }

    #[test]
    fn active_mount_requires_a_living_player_and_equipped_mount() {
        let mut player = PlayerState::default();
        player.mount_active = true;
        assert!(!player.is_mounted());
        player.normalize_mount_state();
        assert!(!player.mount_active);

        player.inventory.equip[8] = Some(ItemSlot {
            name: "测试坐骑".into(),
            quantity: 1,
            enchant: 0,
            bound: false,
            ..ItemSlot::default()
        });
        player.mount_id = 1;
        player.mount_active = true;
        assert!(player.is_mounted());

        player.life = 0;
        assert!(
            player.is_mounted(),
            "zero life can remain a living Stand state after weak revival",
        );
        player.dead = true;
        assert!(!player.is_mounted());
        player.normalize_mount_state();
        assert!(!player.mount_active);
        assert_eq!(player.speed, 4);

        player.dead = false;
        player.life = player.life_max;
        player.mount_active = true;
        player.on_sale = true;
        assert!(!player.is_mounted());
        player.normalize_mount_state();
        assert!(!player.mount_active);

        player.on_sale = false;
        player.mount_active = true;
        player.cloth_appearance = (7 << 8) | 2;
        assert!(player.is_body_transformed());
        assert!(!player.is_mounted());
        player.normalize_mount_state();
        assert!(!player.mount_active);
    }

    #[test]
    fn reconnect_cancels_all_connection_local_preparation_without_losing_inventory() {
        let mut player = PlayerState::default();
        let talisman = ItemSlot {
            name: "土地符".into(),
            quantity: 2,
            bound: true,
            expires_at_day: 88_888,
            ..ItemSlot::default()
        };
        player.inventory.bag[3] = Some(talisman.clone());
        player.pending_item_use = Some(PendingItemUse {
            container: ItemContainer::Bag,
            slot: 3,
            expected_item: talisman,
            script_file: "\\task\\物品\\土地符.txt".into(),
            ticks_remaining: 2,
        });
        player.pending_skill_cast = Some(PendingSkillCast {
            skill_id: "儒家/火系/014".into(),
            client_action_id: 42,
            learned_level: 1,
            target_type: 1,
            target_id: "entity/npc/test".into(),
            target_x: 1_096,
            target_y: 1_032,
            map_id: "杭州城".into(),
            actor_x: 1_000,
            actor_y: 1_000,
            direction: 7,
            geometry_seed: 0x5eed,
            ready_at: Instant::now(),
        });
        player.pending_skill_impacts.push(PendingSkillImpact {
            cast_token: 0x5eed,
            skill_id: "儒家/火系/014".into(),
            client_action_id: 42,
            learned_level: 1,
            target_type: 1,
            target_id: "entity/npc/test".into(),
            target_x: 1_096,
            target_y: 1_032,
            map_id: "杭州城".into(),
            actor_x: 1_000,
            actor_y: 1_000,
            direction: 7,
            geometry_seed: 0x5eed,
            geometry_phase: 0,
            geometry_step: 1,
            projectile_begin: 2,
            projectile_end: 4,
            timer_carry: 0,
            completes_object: true,
            impact_at: Instant::now(),
        });
        player
            .pending_skill_impact_budgets
            .push(PendingSkillImpactBudget {
                cast_token: 0x5eed,
                remaining_impacts: 1,
                retired_objects: std::collections::HashSet::new(),
            });
        player.skill_cast_attempts_this_second = 2;

        let encoded = serde_json::to_vec(&player).expect("serialize durable player");
        let restored: PlayerState =
            serde_json::from_slice(&encoded).expect("deserialize durable player");

        assert!(restored.pending_item_use.is_none());
        assert!(restored.pending_skill_cast.is_none());
        assert!(restored.pending_skill_impacts.is_empty());
        assert!(restored.pending_skill_impact_budgets.is_empty());
        assert_eq!(restored.skill_cast_attempts_this_second, 0);
        assert_eq!(
            restored.inventory.bag[3].as_ref().map(|item| (
                item.name.as_str(),
                item.quantity,
                item.bound,
                item.expires_at_day,
            )),
            Some(("土地符", 2, true, 88_888)),
        );
    }
}
