//! Versioned 每日委托 declaration (`data/afk/daily_commissions.json`).
//!
//! Read once at startup and validated fail-closed: unknown format/version or
//! fields, an empty tier, overlapping ascension stages, a target that is not
//! a live fixed spawn of its map (an enemy for `kill`, a 采集 node for
//! `gather`), and reward items missing from the catalogue all refuse to
//! start the server. The declaration never reaches a client; players see the
//! generated commissions inside `S2cAfkStatus` (FlatBuffers) and the 活动大使
//! dialogue.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use xlqy3_shared::afk::CommissionKind;

use crate::items::ItemCatalogue;
use crate::reward_grant::RewardEntry;

pub(crate) const FORMAT: &str = "xlqy-daily-commissions";
pub(crate) const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EntryKind {
    Kill,
    Gather,
}

impl From<EntryKind> for CommissionKind {
    fn from(kind: EntryKind) -> Self {
        match kind {
            EntryKind::Kill => Self::Kill,
            EntryKind::Gather => Self::Gather,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub(crate) id: String,
    pub(crate) kind: EntryKind,
    pub(crate) target: String,
    pub(crate) map: String,
    pub(crate) count: u16,
    pub(crate) weight: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Tier {
    pub(crate) id: String,
    pub(crate) min_ascension: u8,
    pub(crate) max_ascension: u8,
    pub(crate) min_level: u8,
    pub(crate) max_level: u8,
    pub(crate) rewards: Vec<RewardEntry>,
    pub(crate) entries: Vec<Entry>,
}

impl Tier {
    fn covers(&self, ascension: u8, level: u8) -> bool {
        (self.min_ascension..=self.max_ascension).contains(&ascension)
            && (self.min_level..=self.max_level).contains(&level)
    }
}

/// The validated declaration.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CommissionCatalogue {
    format: String,
    version: u32,
    pub(crate) per_day: u8,
    pub(crate) tiers: Vec<Tier>,
}

/// What a declared target must be on its map.
pub(crate) trait SpawnIndex {
    /// `name` spawns on `map` as an enemy (`kill`) or a 采集 node (`gather`).
    fn spawns(&self, map: &str, name: &str, kind: EntryKind) -> bool;
}

impl CommissionCatalogue {
    pub(crate) fn load(
        data_dir: &Path,
        items: &ItemCatalogue,
        spawns: &impl SpawnIndex,
    ) -> Result<Self> {
        let path = data_dir.join("afk").join("daily_commissions.json");
        let raw = std::fs::read_to_string(&path)
            .with_context(|| xlqy3_shared::tr!("read 每日委托 declaration {}", path.display()))?;
        Self::parse(&raw, items, spawns)
            .with_context(|| xlqy3_shared::tr!("validate 每日委托 declaration {}", path.display()))
    }

    pub(crate) fn parse(
        raw: &str,
        items: &ItemCatalogue,
        spawns: &impl SpawnIndex,
    ) -> Result<Self> {
        let catalogue: Self = serde_json::from_str(raw).context("parse 每日委托 declaration")?;
        catalogue.validate(items, spawns)?;
        Ok(catalogue)
    }

    fn validate(&self, items: &ItemCatalogue, spawns: &impl SpawnIndex) -> Result<()> {
        ensure!(
            self.format == FORMAT,
            "unsupported format '{}'",
            self.format
        );
        ensure!(
            self.version == VERSION,
            "unsupported version {} (server supports {VERSION})",
            self.version
        );
        ensure!(
            usize::from(self.per_day) == xlqy3_shared::afk::COMMISSIONS_PER_DAY,
            "per_day must be {}",
            xlqy3_shared::afk::COMMISSIONS_PER_DAY
        );
        ensure!(!self.tiers.is_empty(), "no tiers");
        let mut ids = HashSet::new();
        for tier in &self.tiers {
            ensure!(!tier.id.trim().is_empty(), "empty tier id");
            ensure!(
                tier.min_ascension <= tier.max_ascension && tier.max_ascension <= 5,
                "tier {} has an invalid ascension range",
                tier.id
            );
            ensure!(
                tier.min_level >= 1 && tier.min_level <= tier.max_level,
                "tier {} has an invalid level range",
                tier.id
            );
            ensure!(!tier.rewards.is_empty(), "tier {} has no reward", tier.id);
            for reward in &tier.rewards {
                reward
                    .validate(items)
                    .with_context(|| format!("tier {} reward", tier.id))?;
                if matches!(
                    reward,
                    RewardEntry::Title { .. } | RewardEntry::Yuanbao { .. }
                ) {
                    bail!("tier {}: commissions grant no titles or 元宝", tier.id);
                }
            }
            let distinct: HashSet<&str> = tier.entries.iter().map(|e| e.id.as_str()).collect();
            ensure!(
                distinct.len() >= usize::from(self.per_day),
                "tier {} needs at least {} entries",
                tier.id,
                self.per_day
            );
            for entry in &tier.entries {
                ensure!(
                    ids.insert(entry.id.clone()),
                    "duplicate entry id {}",
                    entry.id
                );
                ensure!(
                    entry.count > 0 && entry.count <= 200 && entry.weight > 0,
                    "entry {} has an invalid count or weight",
                    entry.id
                );
                ensure!(
                    spawns.spawns(&entry.map, &entry.target, entry.kind),
                    "entry {}: {} is not a fixed {:?} spawn of {}",
                    entry.id,
                    entry.target,
                    entry.kind,
                    entry.map
                );
            }
        }
        for ascension in 0..=5u8 {
            for level in [1u8, 60, 120, 150, 255] {
                let covering = self
                    .tiers
                    .iter()
                    .filter(|tier| tier.covers(ascension, level))
                    .count();
                ensure!(
                    covering <= 1,
                    "tiers overlap at ascension {ascension} level {level}"
                );
            }
        }
        Ok(())
    }

    /// The tier of a character (`None`: no commission for this stage).
    pub(crate) fn tier_for(&self, ascension: u8, level: u8) -> Option<&Tier> {
        self.tiers.iter().find(|tier| tier.covers(ascension, level))
    }

    pub(crate) fn entry(&self, id: &str) -> Option<(&Tier, &Entry)> {
        self.tiers.iter().find_map(|tier| {
            tier.entries
                .iter()
                .find(|entry| entry.id == id)
                .map(|entry| (tier, entry))
        })
    }
}

/// Versioned 活动任务 declaration (`data/afk/activity_tasks`): the
/// declared daily/weekly goals the 活动大使 hands out besides the 每日委托.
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
    pub(crate) const ALL: [Self; 4] = [
        Self::TowerFloorClear,
        Self::BeastValleyRun,
        Self::WindTerraceRun,
        Self::WeekActivity,
    ];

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
        let catalogue: Self =
            serde_json::from_str(raw).context("parse activity task declaration")?;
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
                !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                "task id '{}' must be {prefix}<lower-case name>",
                task.id
            );
            ensure!(
                ids.insert(task.id.as_str()),
                "duplicate task id {}",
                task.id
            );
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
                if matches!(
                    reward,
                    RewardEntry::Title { .. } | RewardEntry::Yuanbao { .. }
                ) {
                    bail!(
                        "task {}: activity tasks grant no titles or yuanbao",
                        task.id
                    );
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

/// Test worlds: the production declaration with every target accepted.
#[cfg(test)]
pub(crate) fn production_for_tests(items: &ItemCatalogue) -> CommissionCatalogue {
    struct AnySpawn;
    impl SpawnIndex for AnySpawn {
        fn spawns(&self, _: &str, _: &str, _: EntryKind) -> bool {
            true
        }
    }
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    CommissionCatalogue::load(&data, items, &AnySpawn).expect("每日委托 declaration")
}
