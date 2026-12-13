use serde::{Deserialize, Serialize};

use super::DailyTasks;

/// Durable layout version of [`AfkState`]. The server's save decoder
/// migrates versions 1 and 2 ([`AfkState::migrate`]) and rejects any other
/// value. Version 2 (2026-11-19) added the 活动任务 (`activities`) and the
/// per-commission task-log revision. Version 3 (2026-11-23) dropped the
/// 仙侣助手 任务挂机 task-group settings (`quest`) when 任务挂机 was removed.
pub const SCHEMA_VERSION: u32 = 3;
/// The first layout (no 活动任务), migrated on load.
pub const SCHEMA_VERSION_V1: u32 = 1;
/// The layout with 任务挂机 settings, migrated on load.
pub const SCHEMA_VERSION_V2: u32 = 2;
/// Accepted declared 活动任务 kept per character.
pub const ACTIVITY_TASK_LIMIT: usize = 16;

/// 每日委托 (before 每日任务 v2, 2026-12-13) per character per day.
pub const COMMISSIONS_PER_DAY: usize = 3;
/// Days of online assistant samples kept for the 离线挂机 efficiency.
pub const RATE_SAMPLE_DAYS: usize = 7;
/// Distinct items kept per daily sample (the most frequent ones).
pub const SAMPLE_ITEM_LIMIT: usize = 16;
/// Lines kept in the last offline report's item list.
pub const REPORT_ITEM_LIMIT: usize = 16;

/// The removed 任务挂机 task-group settings of afk schemas 1 and 2. Only
/// decoded so that an old save still loads; the values are discarded.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct LegacyQuestModeConfig {
    cycle: bool,
    side: bool,
    commissions: bool,
}

/// What a 每日委托 asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommissionKind {
    /// Kill `required` of the monster `target` on `map`.
    #[default]
    Kill,
    /// Gather `required` times from the resource node `target` on `map`.
    Gather,
}

impl CommissionKind {
    pub fn code(self) -> u8 {
        match self {
            Self::Kill => 0,
            Self::Gather => 1,
        }
    }

    pub fn from_code(code: u8) -> Self {
        if code == 1 {
            Self::Gather
        } else {
            Self::Kill
        }
    }
}

/// One of today's 每日委托.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Commission {
    /// Entry id of the 每日委托 declaration (`data/afk/`).
    pub id: String,
    pub kind: CommissionKind,
    pub target: String,
    pub map: String,
    pub required: u16,
    pub progress: u16,
    /// Accepted at the 活动大使 (progress counts only after that).
    pub accepted: bool,
    /// Reached `required`; the reward was granted.
    pub completed: bool,
    /// Task-ledger transition (`TaskState::transition_seq`) that last changed
    /// this commission's 活动任务 row: the capability of its abandon command.
    /// Missing (0) in version-1 saves.
    #[serde(default)]
    pub revision: u64,
}

/// One accepted declared 活动任务 (the 通天塔, 灵兽谷, 御风台 and 周活跃
/// goals of the server's 活动任务 declaration). Accepted commissions are
/// 活动任务 too; they stay in [`AfkState::commissions`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivityTask {
    /// Declaration id (`daily/tower`, `weekly/active`, ...).
    pub id: String,
    /// Day number (daily) or the Monday's day number (weekly) it belongs to.
    pub period: i32,
    pub required: u32,
    pub progress: u32,
    /// Reached `required`; the reward was granted.
    pub completed: bool,
    /// Task-ledger transition that last changed this row.
    pub revision: u64,
}

/// One day of online assistant measurements (离线挂机 efficiency input).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RateSample {
    pub day: i32,
    /// Seconds the 仙侣助手 ran that day.
    pub run_secs: u32,
    pub numen: i64,
    pub gold: i64,
    /// Items gained while running (name, count), most frequent first.
    pub items: Vec<(String, u32)>,
}

/// Per-hour efficiency, already capped.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HourlyRate {
    pub numen: u32,
    pub gold: u32,
    /// Item name and items per hour × 1000.
    pub items: Vec<(String, u32)>,
    pub sample_days: u8,
}

/// The last 离线挂机 settlement shown to the player.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfflineReport {
    pub at_unix_ms: u64,
    pub offline_secs: u32,
    pub settled_secs: u32,
    pub free_secs: u32,
    pub extra_secs: u32,
    pub numen: i64,
    pub gold: i64,
    pub items: Vec<(String, u32)>,
}

/// 离线挂机 state.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfflineState {
    /// The player turned 离线挂机 on (活动大使 or the assistant page).
    pub enabled: bool,
    /// Daily online assistant samples, oldest first, at most 7 days.
    pub samples: Vec<RateSample>,
    /// Logout time of a pending settlement (0: none).
    pub since_unix_ms: u64,
    /// Efficiency recorded at that logout.
    pub rate: Option<HourlyRate>,
    /// Calendar day of the `used_*` counters.
    pub used_day: i32,
    /// Free (8 h/day) seconds already settled on `used_day`.
    pub used_free_secs: u32,
    /// Extension (托管 time) seconds already settled on `used_day`.
    pub used_extra_secs: u32,
    pub last_report: Option<OfflineReport>,
}

/// Per-character 挂机 state of batch 3, stored in the player save.
///
/// A missing struct (saves made before 2026-11-19 batch 3) decodes as
/// [`AfkState::default`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "StoredAfkState")]
pub struct AfkState {
    pub schema_version: u32,
    /// The last day the daily tasks were rolled (0 before the first time),
    /// and the day of `commissions`.
    pub commission_day: i32,
    /// The old 每日委托. Only a save of the update day still carries them;
    /// they can be finished that day and are gone on the next roll.
    pub commissions: Vec<Commission>,
    pub offline: OfflineState,
    /// Accepted declared 活动任务 of the current day/week (version 2).
    pub activities: Vec<ActivityTask>,
    /// 每日任务 v2 (missing in older saves: the default, drawn on the next
    /// day's roll).
    pub daily: DailyTasks,
}

/// The durable record of every supported version: [`AfkState`] plus the
/// `quest` settings that versions 1 and 2 carried.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredAfkState {
    schema_version: u32,
    #[serde(default)]
    quest: Option<LegacyQuestModeConfig>,
    commission_day: i32,
    commissions: Vec<Commission>,
    offline: OfflineState,
    #[serde(default)]
    activities: Vec<ActivityTask>,
    #[serde(default)]
    daily: DailyTasks,
}

impl TryFrom<StoredAfkState> for AfkState {
    type Error = String;

    /// Drop the removed 任务挂机 settings. Only versions 1 and 2 may carry
    /// them; any other record with `quest` fails closed.
    fn try_from(stored: StoredAfkState) -> Result<Self, Self::Error> {
        let legacy = matches!(
            stored.schema_version,
            SCHEMA_VERSION_V1 | SCHEMA_VERSION_V2
        );
        if stored.quest.is_some() && !legacy {
            return Err(format!(
                "afk schema version {} has no quest-mode settings",
                stored.schema_version
            ));
        }
        Ok(Self {
            schema_version: stored.schema_version,
            commission_day: stored.commission_day,
            commissions: stored.commissions,
            offline: stored.offline,
            activities: stored.activities,
            daily: stored.daily,
        })
    }
}

impl Default for AfkState {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            commission_day: 0,
            commissions: Vec::new(),
            offline: OfflineState::default(),
            activities: Vec::new(),
            daily: DailyTasks::default(),
        }
    }
}

impl AfkState {
    /// Lift a version-1 or version-2 record to version 3. Version 1 had no
    /// declared 活动任务, and its accepted commissions become 活动任务 rows
    /// as they are (revision 0). The 任务挂机 settings of both were already
    /// dropped on decode. Returns whether anything changed; any other
    /// version is left for [`Self::validate`] to refuse.
    pub fn migrate(&mut self) -> bool {
        if !matches!(self.schema_version, SCHEMA_VERSION_V1 | SCHEMA_VERSION_V2) {
            return false;
        }
        self.schema_version = SCHEMA_VERSION;
        true
    }

    /// Validate a decoded durable record (fail closed).
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported afk schema version {} (supported {SCHEMA_VERSION})",
                self.schema_version
            ));
        }
        if self.commissions.len() > COMMISSIONS_PER_DAY {
            return Err("too many daily commissions".into());
        }
        for commission in &self.commissions {
            if commission.id.is_empty()
                || commission.target.is_empty()
                || commission.map.is_empty()
                || commission.required == 0
                || commission.progress > commission.required
                || (commission.completed && commission.progress != commission.required)
                || (commission.completed && !commission.accepted)
            {
                return Err("daily commission is out of range".into());
            }
        }
        self.daily.validate()?;
        if self.activities.len() > ACTIVITY_TASK_LIMIT {
            return Err("too many activity tasks".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        for task in &self.activities {
            if task.id.is_empty()
                || !seen.insert(task.id.as_str())
                || task.required == 0
                || task.progress > task.required
                || (task.completed && task.progress != task.required)
            {
                return Err("activity task is out of range".into());
            }
        }
        let offline = &self.offline;
        if offline.samples.len() > RATE_SAMPLE_DAYS
            || offline
                .samples
                .windows(2)
                .any(|pair| pair[0].day >= pair[1].day)
            || offline.samples.iter().any(|sample| {
                sample.numen < 0
                    || sample.gold < 0
                    || sample.run_secs > 86_400
                    || sample.items.len() > SAMPLE_ITEM_LIMIT
                    || sample.items.iter().any(|(name, _)| name.is_empty())
            })
        {
            return Err("offline efficiency samples are out of range".into());
        }
        if offline.used_free_secs > 8 * 3_600 || offline.used_extra_secs > 8 * 3_600 {
            return Err("offline allowance counters are out of range".into());
        }
        if offline.since_unix_ms != 0 && offline.rate.is_none() {
            return Err("pending offline settlement has no recorded rate".into());
        }
        if let Some(report) = &offline.last_report {
            if report.settled_secs > report.offline_secs
                || report.free_secs.saturating_add(report.extra_secs) != report.settled_secs
                || report.items.len() > REPORT_ITEM_LIMIT
            {
                return Err("offline report is out of range".into());
            }
        }
        Ok(())
    }
}
