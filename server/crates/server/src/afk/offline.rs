//! Offline AFK has been retired in XLQY 3.0 (`data/v3/economy.json`).
//!
//! Only online AFK in East China (华东) and paid Secret Realms (七星洞二层 /
//! 花雨洞二层 / 试炼幻境) is supported. This module retains minimal no-op entry
//! points for callers until the wire frames are removed.

use std::collections::BTreeMap;

use xlqy3_shared::afk::{HourlyRate, OfflineReport, RateSample};
use xlqy3_shared::models::PlayerState;

use crate::reward_grant::RewardEntry;

pub(crate) const OFFLINE_PERCENT: u32 = 0;
pub(crate) const LEDGER_KIND: &str = "offline_afk";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MinuteDelta {
    pub(crate) run_secs: u32,
    pub(crate) numen: i64,
    pub(crate) gold: i64,
    pub(crate) items: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RateTracker;

impl RateTracker {
    pub(crate) fn observe(
        _previous: Option<&Self>,
        _running: bool,
        _run_id: u64,
        _statistics: &crate::assistant::Statistics,
        _gold: u64,
    ) -> (Option<Self>, Option<MinuteDelta>) {
        (None, None)
    }
}

pub(crate) struct Settlement {
    pub(crate) report: OfflineReport,
    pub(crate) rewards: Vec<RewardEntry>,
    pub(crate) manage_secs_used: u32,
}

pub(crate) fn record_minute(_samples: &mut Vec<RateSample>, _today: i32, _delta: &MinuteDelta) {}

pub(crate) fn efficiency(_samples: &[RateSample], _today: i32) -> HourlyRate {
    HourlyRate::default()
}

pub(crate) fn begin(_player: &mut PlayerState, _now_ms: u64, _today: i32) -> bool {
    false
}

pub(crate) fn split_by_day(
    _since_ms: u64,
    _now_ms: u64,
    _day_at: impl Fn(u64) -> i32,
    _day_start: impl Fn(i32) -> u64,
) -> Vec<(i32, u32)> {
    Vec::new()
}

pub(crate) fn local_day_start_ms(_day: i32) -> u64 {
    0
}

pub(crate) fn settle(
    player: &mut PlayerState,
    _segments: &[(i32, u32)],
    _now_ms: u64,
    _known_item: impl Fn(&str) -> bool,
) -> Option<Settlement> {
    player.afk.offline.since_unix_ms = 0;
    player.afk.offline.rate = None;
    None
}

pub(crate) fn allowance_left(_player: &PlayerState, _today: i32) -> (u32, u32) {
    (0, 0)
}

pub(crate) fn report_text(_report: &OfflineReport) -> String {
    String::new()
}
