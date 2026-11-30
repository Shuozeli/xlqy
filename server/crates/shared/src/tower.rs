//! Durable 通天塔 progress stored inside the versioned player save.
//!
//! Runtime instances are process-local and vanish on restart; only this
//! record survives. The server validates `schema_version` fail-closed when a
//! save is read or written.

use serde::{Deserialize, Serialize};

pub const TOWER_PROGRESS_SCHEMA_VERSION: u32 = 1;

fn tower_progress_schema_version() -> u32 {
    TOWER_PROGRESS_SCHEMA_VERSION
}

/// One Monday-based week of tower progress. `week_id == 0` means unused.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerWeekRecord {
    /// Days since 1970-01-01 (server local) plus three, divided by seven:
    /// every id starts on a Monday 00:00 local.
    #[serde(default)]
    pub week_id: i64,
    /// Highest floor cleared (first clear or 扫荡) this week.
    #[serde(default)]
    pub best_floor: u8,
    /// Accumulated clear time of every floor first-cleared this week. Ranking
    /// compares the highest floor first, then this total.
    #[serde(default)]
    pub elapsed_ms: u64,
    /// Unix milliseconds when `best_floor` was reached (final tie breaker).
    #[serde(default)]
    pub reached_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TowerProgress {
    #[serde(default = "tower_progress_schema_version")]
    pub schema_version: u32,
    /// The week currently being climbed.
    #[serde(default)]
    pub week: TowerWeekRecord,
    /// Finished weeks, newest last, at most four. Kept so the weekly ranking
    /// can be reconstructed from saves after a restart.
    #[serde(default)]
    pub history: Vec<TowerWeekRecord>,
    /// Newest finished week whose settlement chest and ranking reward were
    /// granted.
    #[serde(default)]
    pub settled_week_id: i64,
    /// Highest floor ever cleared (终身首达 rewards are given above it).
    #[serde(default)]
    pub all_time_best_floor: u8,
    /// Permanent titles earned in the tower, in award order.
    #[serde(default)]
    pub titles: Vec<String>,
    /// Weekly ranking title and the week it was earned for.
    #[serde(default)]
    pub weekly_title: String,
    #[serde(default)]
    pub weekly_title_week_id: i64,
    /// Local day number (days since 1970-01-01) of `swept_today`.
    #[serde(default)]
    pub sweep_day: i64,
    #[serde(default)]
    pub swept_today: u8,
}

impl Default for TowerProgress {
    fn default() -> Self {
        Self {
            schema_version: TOWER_PROGRESS_SCHEMA_VERSION,
            week: TowerWeekRecord::default(),
            history: Vec::new(),
            settled_week_id: 0,
            all_time_best_floor: 0,
            titles: Vec::new(),
            weekly_title: String::new(),
            weekly_title_week_id: 0,
            sweep_day: 0,
            swept_today: 0,
        }
    }
}
