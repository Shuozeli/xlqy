//! Versioned 活动任务 declaration (`data/afk/activity_tasks.json`), and the
//! JSON reader shared with the 每日任务 one ([`super::daily_declaration`]).
//!
//! Read once at startup and validated fail-closed. Declarations never reach
//! a client; players see the result inside FlatBuffers frames.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;

/// Parse one afk declaration (unknown fields fail through serde).
pub(super) fn from_json<T: serde::de::DeserializeOwned>(raw: &str, what: &str) -> Result<T> {
    serde_json::from_str(raw).with_context(|| format!("parse {what} declaration"))
}

/// Versioned 活动任务 declaration (`data/afk/activity_tasks`): the
/// declared daily/weekly goals that count beside the 每日任务.
pub(crate) const ACTIVITY_FORMAT: &str = "xlqy-activity-tasks";
pub(crate) const ACTIVITY_VERSION: u32 = 1;

/// When an accepted 活动任务 expires: the next local day, or the next Monday.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ActivityPeriod {
    Daily,
    Weekly,
}

/// The server event a declared 活动任务 counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ActivityEvent {
    /// One real 通天塔 floor clear (扫荡 does not count).
    TowerFloorClear,
    /// One rewarded 灵兽谷 run.
    BeastValleyRun,
    /// One rewarded 御风台 run.
    WindTerraceRun,
    /// The week's 周活跃 (sum of daily 活跃度) reaching `count`.
    WeekActivity,
}

impl ActivityEvent {
    fn period(self) -> ActivityPeriod {
        match self {
            Self::WeekActivity => ActivityPeriod::Weekly,
            _ => ActivityPeriod::Daily,
        }
    }

    /// The event of a finished 灵兽谷 / 御风台 run.
    pub(crate) fn trial_run(trial: xlqy3_shared::pet_mount::Trial) -> Self {
        match trial {
            xlqy3_shared::pet_mount::Trial::BeastValley => Self::BeastValleyRun,
            xlqy3_shared::pet_mount::Trial::WindTerrace => Self::WindTerraceRun,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ActivityDecl {
    /// `daily/<name>` or `weekly/<name>` (lower-case ASCII and `_`).
    pub(crate) id: String,
    pub(crate) period: ActivityPeriod,
    pub(crate) event: ActivityEvent,
    pub(crate) count: u32,
    pub(crate) rewards: Vec<RewardEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ActivityCatalogue {
    format: String,
    version: u32,
    pub(crate) tasks: Vec<ActivityDecl>,
}

impl ActivityCatalogue {
    pub(crate) fn load(data_dir: &Path, items: &ItemCatalogue) -> Result<Self> {
        let path = data_dir.join("afk").join("activity_tasks.json");
        let raw = std::fs::read_to_string(&path)
            .with_context(|| xlqy3_shared::tr!("read 活动任务 declaration {}", path.display()))?;
        Self::parse(&raw, items)
            .with_context(|| xlqy3_shared::tr!("validate 活动任务 declaration {}", path.display()))
    }

    pub(crate) fn parse(raw: &str, items: &ItemCatalogue) -> Result<Self> {
        let catalogue: Self = from_json(raw, "activity task")?;
        catalogue.validate(items)?;
        Ok(catalogue)
    }

    fn validate(&self, items: &ItemCatalogue) -> Result<()> {
        ensure!(
            self.format == ACTIVITY_FORMAT,
            "unsupported format '{}'",
            self.format
        );
        ensure!(
            self.version == ACTIVITY_VERSION,
            "unsupported version {} (server supports {ACTIVITY_VERSION})",
            self.version
        );
        ensure!(!self.tasks.is_empty(), "no tasks");
        ensure!(
            self.tasks.len() <= xlqy3_shared::afk::ACTIVITY_TASK_LIMIT,
            "more than {} tasks",
            xlqy3_shared::afk::ACTIVITY_TASK_LIMIT
        );
        let mut ids = HashSet::new();
        let mut events = HashSet::new();
        for task in &self.tasks {
            let prefix = match task.period {
                ActivityPeriod::Daily => "daily/",
                ActivityPeriod::Weekly => "weekly/",
            };
            let name = task.id.strip_prefix(prefix).unwrap_or_default();
            ensure!(
                !name.is_empty()
                    && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                "task id '{}' must be {prefix}<lower-case name>",
                task.id
            );
            ensure!(ids.insert(task.id.as_str()), "duplicate task id {}", task.id);
            ensure!(
                events.insert(task.event),
                "task {}: event {:?} is declared twice",
                task.id,
                task.event
            );
            ensure!(
                task.event.period() == task.period,
                "task {}: event {:?} does not fit period {:?}",
                task.id,
                task.event,
                task.period
            );
            let max = match task.event {
                ActivityEvent::WeekActivity => 700,
                _ => 10,
            };
            ensure!(
                (1..=max).contains(&task.count),
                "task {} count must be 1..={max}",
                task.id
            );
            ensure!(!task.rewards.is_empty(), "task {} has no reward", task.id);
            for reward in &task.rewards {
                reward
                    .validate(items)
                    .with_context(|| format!("task {} reward", task.id))?;
                if matches!(reward, RewardEntry::Title { .. } | RewardEntry::Yuanbao { .. }) {
                    bail!("task {}: activity tasks grant no titles or yuanbao", task.id);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn get(&self, id: &str) -> Option<&ActivityDecl> {
        self.tasks.iter().find(|task| task.id == id)
    }
}

/// Test worlds: the production 活动任务 declaration.
#[cfg(test)]
pub(crate) fn activities_for_tests(items: &ItemCatalogue) -> ActivityCatalogue {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    ActivityCatalogue::load(&data, items).expect("活动任务 declaration")
}
