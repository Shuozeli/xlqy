use serde::{Deserialize, Serialize};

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

