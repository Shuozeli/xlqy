//! 离线挂机结算 (design §3.2, §3.7, decision 1).
//!
//! The server never simulates an offline character. While the 仙侣助手 runs
//! online, every full minute adds the run time, 元神, 仙币 and the items it
//! gained to today's sample ([`record_minute`]); seven days are kept. When a
//! character with 离线挂机 enabled logs out, [`begin`] records the
//! efficiency: the median per-hour value of those days (each day with at
//! least ten minutes of running), cut to absolute caps. At the next login
//! [`settle`] pays 70% of that rate for the offline time: 8 h a day for free,
//! up to 8 h more paid from the character's 托管 time
//! (`manage_time_seconds`, which 托管丹 / 离线托管丹 / 离线托管符 add), never
//! more than 16 h a day and never more than [`MAX_SETTLE_DAYS`] days at once.
//! Rewards go through `grant_reward` (ledger source `offline_afk`).

use std::collections::BTreeMap;

use xlqy3_shared::afk::{
    HourlyRate, OfflineReport, RateSample, RATE_SAMPLE_DAYS, REPORT_ITEM_LIMIT, SAMPLE_ITEM_LIMIT,
};
use xlqy3_shared::models::PlayerState;

use crate::reward_grant::RewardEntry;

/// Share of the measured online rate paid offline.
pub(crate) const OFFLINE_PERCENT: u32 = 70;
/// Free offline time per calendar day.
pub(crate) const FREE_SECS_PER_DAY: u32 = 8 * 3_600;
/// Extra time per day paid from 托管 time (8 h → 16 h).
pub(crate) const EXTRA_SECS_PER_DAY: u32 = 8 * 3_600;
/// A day counts toward the efficiency only after this much running.
pub(crate) const MIN_SAMPLE_RUN_SECS: u32 = 600;
/// Absolute per-hour caps (anti-abuse, §3.7).
pub(crate) const CAP_NUMEN_PER_HOUR: u32 = 600;
pub(crate) const CAP_GOLD_PER_HOUR: u32 = 100_000;
/// 20 items per hour, in milli-items.
pub(crate) const CAP_ITEM_MILLI_PER_HOUR: u32 = 20_000;
/// Distinct items an efficiency keeps (highest rates).
pub(crate) const RATE_ITEM_LIMIT: usize = 8;
/// At most this many days of offline time are settled at once.
pub(crate) const MAX_SETTLE_DAYS: u32 = 7;
/// Ledger source kind of a settlement.
pub(crate) const LEDGER_KIND: &str = "offline_afk";

/// What the assistant gained during one online minute.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MinuteDelta {
    pub(crate) run_secs: u32,
    pub(crate) numen: i64,
    pub(crate) gold: i64,
    pub(crate) items: BTreeMap<String, i64>,
}

/// Per-character baseline of the last observed minute (process-local).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RateTracker {
    pub(crate) run_id: u64,
    pub(crate) running_ms: u64,
    pub(crate) numen: i64,
    pub(crate) gold: u64,
    pub(crate) items: BTreeMap<String, i64>,
}

impl RateTracker {
    /// Observe the assistant statistics at a minute boundary. Returns the
    /// delta of this minute while the assistant ran the whole time under the
    /// same run; a new run, a cleared statistics page or a stopped assistant
    /// only resets the baseline.
    pub(crate) fn observe(
        previous: Option<&RateTracker>,
        running: bool,
        run_id: u64,
        statistics: &crate::assistant::Statistics,
        gold: u64,
    ) -> (Option<RateTracker>, Option<MinuteDelta>) {
        if !running {
            return (None, None);
        }
        let current = RateTracker {
            run_id,
            running_ms: statistics.running_ms,
            numen: statistics.numen,
            gold,
            items: statistics.items_gained.clone(),
        };
        let Some(previous) = previous.filter(|previous| {
            previous.run_id == run_id
                && previous.running_ms <= current.running_ms
                && previous.numen <= current.numen
        }) else {
            return (Some(current), None);
        };
        let run_secs = u32::try_from((current.running_ms - previous.running_ms) / 1_000)
            .unwrap_or(u32::MAX)
            .min(120);
        let mut items = BTreeMap::new();
        for (name, count) in &current.items {
            let before = previous.items.get(name).copied().unwrap_or(0);
            if *count > before {
                items.insert(name.clone(), count - before);
            }
        }
        let delta = MinuteDelta {
            run_secs,
            numen: current.numen - previous.numen,
            gold: i64::try_from(current.gold.saturating_sub(previous.gold)).unwrap_or(i64::MAX),
            items,
        };
        (Some(current), Some(delta))
    }
}

/// Add one minute to today's sample; keep the newest seven days.
pub(crate) fn record_minute(samples: &mut Vec<RateSample>, today: i32, delta: &MinuteDelta) {
    if delta.run_secs == 0 {
        return;
    }
    samples.retain(|sample| sample.day > today - RATE_SAMPLE_DAYS as i32 && sample.day <= today);
    if samples.last().is_none_or(|sample| sample.day != today) {
        samples.push(RateSample {
            day: today,
            ..RateSample::default()
        });
    }
    let sample = samples.last_mut().expect("today's sample");
    sample.run_secs = sample.run_secs.saturating_add(delta.run_secs).min(86_400);
    sample.numen = sample.numen.saturating_add(delta.numen.max(0));
    sample.gold = sample.gold.saturating_add(delta.gold.max(0));
    let mut items: BTreeMap<String, u32> = sample.items.drain(..).collect();
    for (name, count) in &delta.items {
        let count = u32::try_from((*count).max(0)).unwrap_or(u32::MAX);
        *items.entry(name.clone()).or_default() += count;
    }
    let mut items: Vec<(String, u32)> = items.into_iter().collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items.truncate(SAMPLE_ITEM_LIMIT);
    sample.items = items;
    while samples.len() > RATE_SAMPLE_DAYS {
        samples.remove(0);
    }
}

fn median(mut values: Vec<u64>) -> u64 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    let middle = values.len() / 2;
    if values.len() % 2 == 1 {
        values[middle]
    } else {
        (values[middle - 1] + values[middle]) / 2
    }
}

fn per_hour(value: i64, run_secs: u32) -> u64 {
    u64::try_from(value.max(0)).unwrap_or(0) * 3_600 / u64::from(run_secs.max(1))
}

/// The capped median efficiency of the samples of the last seven days.
pub(crate) fn efficiency(samples: &[RateSample], today: i32) -> HourlyRate {
    let days: Vec<&RateSample> = samples
        .iter()
        .filter(|sample| {
            sample.day > today - RATE_SAMPLE_DAYS as i32
                && sample.day <= today
                && sample.run_secs >= MIN_SAMPLE_RUN_SECS
        })
        .collect();
    if days.is_empty() {
        return HourlyRate::default();
    }
    let numen = median(days.iter().map(|d| per_hour(d.numen, d.run_secs)).collect());
    let gold = median(days.iter().map(|d| per_hour(d.gold, d.run_secs)).collect());
    let mut names: Vec<&str> = days
        .iter()
        .flat_map(|day| day.items.iter().map(|(name, _)| name.as_str()))
        .collect();
    names.sort_unstable();
    names.dedup();
    let mut items: Vec<(String, u32)> = names
        .into_iter()
        .map(|name| {
            let rates = days
                .iter()
                .map(|day| {
                    let count = day
                        .items
                        .iter()
                        .find(|(item, _)| item == name)
                        .map_or(0, |(_, count)| i64::from(*count));
                    per_hour(count * 1_000, day.run_secs)
                })
                .collect();
            let milli = median(rates).min(u64::from(CAP_ITEM_MILLI_PER_HOUR));
            (name.to_owned(), milli as u32)
        })
        .filter(|(_, milli)| *milli > 0)
        .collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items.truncate(RATE_ITEM_LIMIT);
    HourlyRate {
        numen: numen.min(u64::from(CAP_NUMEN_PER_HOUR)) as u32,
        gold: gold.min(u64::from(CAP_GOLD_PER_HOUR)) as u32,
        items,
        sample_days: days.len().min(usize::from(u8::MAX)) as u8,
    }
}

/// A character with 离线挂机 enabled goes offline: record when and at what
/// efficiency. A pending older settlement is kept (its rate stays).
pub(crate) fn begin(player: &mut PlayerState, now_ms: u64, today: i32) -> bool {
    if !crate::v3_rules::is_offline_afk_enabled() {
        return false;
    }
    let offline = &mut player.afk.offline;
    if !offline.enabled || offline.since_unix_ms != 0 {
        return false;
    }
    offline.since_unix_ms = now_ms.max(1);
    offline.rate = Some(efficiency(&offline.samples, today));
    true
}

/// Offline seconds per calendar day, oldest first. `day_at` maps a Unix
/// millisecond to its server-local day; `day_start` maps a day to its first
/// millisecond.
pub(crate) fn split_by_day(
    since_ms: u64,
    now_ms: u64,
    day_at: impl Fn(u64) -> i32,
    day_start: impl Fn(i32) -> u64,
) -> Vec<(i32, u32)> {
    let mut segments = Vec::new();
    let mut cursor = since_ms;
    while cursor < now_ms {
        let day = day_at(cursor);
        let next = day_start(day + 1).max(cursor + 1).min(now_ms);
        let secs = u32::try_from((next - cursor) / 1_000).unwrap_or(u32::MAX);
        segments.push((day, secs));
        cursor = next;
    }
    segments
}

/// First Unix millisecond of the server-local calendar day `day`.
pub(crate) fn local_day_start_ms(day: i32) -> u64 {
    use chrono::TimeZone;
    crate::inventory::date_from_day_number(day)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .and_then(|midnight| chrono::Local.from_local_datetime(&midnight).earliest())
        .map_or(0, |start| u64::try_from(start.timestamp_millis()).unwrap_or(0))
}

/// The paid part of an offline period.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Settlement {
    pub(crate) report: OfflineReport,
    pub(crate) rewards: Vec<RewardEntry>,
    /// 托管 seconds consumed for the extension.
    pub(crate) manage_secs_used: u32,
}

/// Settle `segments` (from [`split_by_day`]) at the recorded rate. Mutates
/// only the allowance counters; the caller grants `rewards`, consumes
/// `manage_secs_used` and stores the report. `known_item` filters items
/// that are not in the catalogue.
pub(crate) fn settle(
    player: &mut PlayerState,
    segments: &[(i32, u32)],
    now_ms: u64,
    known_item: impl Fn(&str) -> bool,
) -> Option<Settlement> {
    if !crate::v3_rules::is_offline_afk_enabled() {
        player.afk.offline.since_unix_ms = 0;
        player.afk.offline.rate = None;
        return None;
    }
    let offline = &mut player.afk.offline;
    if offline.since_unix_ms == 0 {
        return None;
    }
    let rate = offline.rate.take().unwrap_or_default();
    offline.since_unix_ms = 0;
    let offline_secs: u32 = segments
        .iter()
        .fold(0u32, |sum, (_, secs)| sum.saturating_add(*secs));
    let first_paid_day = segments
        .last()
        .map_or(0, |(day, _)| day - (MAX_SETTLE_DAYS as i32 - 1));
    let mut manage_left = u32::try_from(player.manage_time_seconds.max(0)).unwrap_or(0);
    let (mut free_total, mut extra_total) = (0u32, 0u32);
    for (day, secs) in segments {
        if *day < first_paid_day {
            continue;
        }
        let (used_free, used_extra) = if *day == offline.used_day {
            (offline.used_free_secs, offline.used_extra_secs)
        } else {
            (0, 0)
        };
        let free = (*secs).min(FREE_SECS_PER_DAY.saturating_sub(used_free));
        let extra = (*secs - free)
            .min(EXTRA_SECS_PER_DAY.saturating_sub(used_extra))
            .min(manage_left);
        manage_left -= extra;
        free_total += free;
        extra_total += extra;
        offline.used_day = *day;
        offline.used_free_secs = used_free + free;
        offline.used_extra_secs = used_extra + extra;
    }
    let settled = u64::from(free_total + extra_total);
    let paid = |per_hour: u64| per_hour * settled * u64::from(OFFLINE_PERCENT) / (3_600 * 100);
    let numen = paid(u64::from(rate.numen));
    let gold = paid(u64::from(rate.gold));
    let mut items: Vec<(String, u32)> = rate
        .items
        .iter()
        .filter(|(name, _)| known_item(name))
        .map(|(name, milli)| (name.clone(), (paid(u64::from(*milli)) / 1_000) as u32))
        .filter(|(_, count)| *count > 0)
        .collect();
    items.truncate(REPORT_ITEM_LIMIT);
    let mut rewards = Vec::new();
    if numen > 0 {
        rewards.push(RewardEntry::Numen {
            amount: i32::try_from(numen).unwrap_or(i32::MAX),
        });
    }
    if gold > 0 {
        rewards.push(RewardEntry::Gold { amount: gold });
    }
    for (name, count) in &items {
        rewards.push(RewardEntry::Item {
            name: name.clone(),
            count: *count,
        });
    }
    Some(Settlement {
        report: OfflineReport {
            at_unix_ms: now_ms,
            offline_secs,
            settled_secs: free_total + extra_total,
            free_secs: free_total,
            extra_secs: extra_total,
            numen: i64::try_from(numen).unwrap_or(i64::MAX),
            gold: i64::try_from(gold).unwrap_or(i64::MAX),
            items,
        },
        rewards,
        manage_secs_used: extra_total,
    })
}

/// Free time left today and 托管 time usable for the extension today.
pub(crate) fn allowance_left(player: &PlayerState, today: i32) -> (u32, u32) {
    let offline = &player.afk.offline;
    let (used_free, used_extra) = if offline.used_day == today {
        (offline.used_free_secs, offline.used_extra_secs)
    } else {
        (0, 0)
    };
    let manage = u32::try_from(player.manage_time_seconds.max(0)).unwrap_or(0);
    (
        FREE_SECS_PER_DAY.saturating_sub(used_free),
        EXTRA_SECS_PER_DAY.saturating_sub(used_extra).min(manage),
    )
}

fn duration(secs: u32) -> String {
    let minutes = secs / 60;
    if minutes >= 60 {
        xlqy3_shared::tr!("{}小时{}分钟", minutes / 60, minutes % 60)
    } else {
        xlqy3_shared::tr!(fmt "{minutes}分钟")
    }
}

/// The Chinese report lines (system chat and the 活动大使/web panel).
pub(crate) fn report_text(report: &OfflineReport) -> String {
    let mut gains = Vec::new();
    if report.numen > 0 {
        gains.push(xlqy3_shared::tr!("元神×{}", report.numen));
    }
    if report.gold > 0 {
        gains.push(xlqy3_shared::tr!("仙币×{}", report.gold));
    }
    for (name, count) in &report.items {
        gains.push(format!("{name}×{count}"));
    }
    let gains = if gains.is_empty() {
        xlqy3_shared::tr!("没有收益（最近7天没有足够的在线挂机记录）").to_owned()
    } else {
        gains.join("、")
    };
    xlqy3_shared::tr!(
        "离线挂机报告：离线{}，结算{}（免费{}，托管时间{}），按在线效率的{}%发放：{}",
        duration(report.offline_secs),
        duration(report.settled_secs),
        duration(report.free_secs),
        duration(report.extra_secs),
        OFFLINE_PERCENT,
        gains
    )
}
