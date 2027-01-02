//! 挂机 page: today's 每日委托 and 循环任务 count, and the 离线挂机 rate,
//! allowance and last settlement.
//!
//! One flat, read-only class (parallel arrays instead of row classes) keeps
//! the wasm-bindgen glue small; the page formats the Chinese labels.

use crate::game::AfkState;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// `commission_states` values.
pub const COMMISSION_OPEN: u8 = 0;
pub const COMMISSION_ACCEPTED: u8 = 1;
pub const COMMISSION_DONE: u8 = 2;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct AfkView {
    /// A status has arrived (false until the first answer or push).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub loaded: bool,
    /// A request is in flight.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub pending: bool,
    /// Wire `AfkResult` (2 = refused) and the server's message.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub result: u8,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub message: String,
    /// Manual 循环任务 handed in today and the daily cap.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub cycle_done_today: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub cycle_max: u32,
    /// 每日委托 rows: kind (0 kill, 1 legacy gather, 2 deliver), target, map, required,
    /// progress, `COMMISSION_*` state, reward text.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub commission_kinds: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub commission_targets: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub commission_maps: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub commission_required: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub commission_progress: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub commission_states: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub commission_rewards: Vec<String>,
    /// 离线挂机 switch and the measured hourly rate (items × 1000).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub offline_enabled: bool,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub numen_per_hour: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub gold_per_hour: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub rate_item_names: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub rate_item_milli: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub sample_days: u8,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub free_left_secs: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub extra_available_secs: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub offline_percent: u8,
    /// The last settlement (`report_at_secs` is Unix seconds).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub has_report: bool,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub report_at_secs: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub report_offline_secs: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub report_settled_secs: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub report_free_secs: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub report_extra_secs: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub report_numen: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub report_gold: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub report_item_names: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub report_item_counts: Vec<u32>,
}

fn clamp_u32(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

pub fn project_afk(state: &AfkState) -> AfkView {
    let Some(s) = state.status() else {
        return AfkView {
            pending: state.pending(),
            ..AfkView::default()
        };
    };
    // The legacy compatibility view conflates material hand-in and gather.
    let daily;
    let rows = if let Some(d) = s.daily.as_ref().filter(|d| !d.tasks.is_empty()) {
        let choosing = d.tasks.iter().filter(|task| task.chosen).count() < usize::from(d.picks);
        daily = d
            .tasks
            .iter()
            .filter(|task| task.chosen || choosing)
            .map(|task| xlqy_core::afk::AfkCommission {
                kind: if task.deliver { 2 } else { 0 },
                target: task.target.clone(),
                map: task.map.clone(),
                required: task.required,
                progress: task.progress,
                accepted: task.chosen,
                completed: task.completed,
                reward: d.reward.clone(),
            })
            .collect::<Vec<_>>();
        &daily
    } else {
        &s.commissions
    };
    let state_of = |accepted: bool, completed: bool| match (completed, accepted) {
        (true, _) => COMMISSION_DONE,
        (false, true) => COMMISSION_ACCEPTED,
        _ => COMMISSION_OPEN,
    };
    let rate = &s.offline_rate;
    let report = s.last_report.clone().unwrap_or_default();
    AfkView {
        loaded: true,
        pending: state.pending(),
        result: s.result,
        message: s.message.clone(),
        cycle_done_today: u32::from(s.cycle_done_today),
        cycle_max: u32::from(s.cycle_max),
        commission_kinds: rows.iter().map(|c| c.kind).collect(),
        commission_targets: rows.iter().map(|c| c.target.clone()).collect(),
        commission_maps: rows.iter().map(|c| c.map.clone()).collect(),
        commission_required: rows.iter().map(|c| u32::from(c.required)).collect(),
        commission_progress: rows.iter().map(|c| u32::from(c.progress)).collect(),
        commission_states: rows
            .iter()
            .map(|c| state_of(c.accepted, c.completed))
            .collect(),
        commission_rewards: rows.iter().map(|c| c.reward.clone()).collect(),
        offline_enabled: s.offline_enabled,
        numen_per_hour: rate.numen_per_hour,
        gold_per_hour: rate.gold_per_hour,
        rate_item_names: rate.items.iter().map(|i| i.name.clone()).collect(),
        rate_item_milli: rate.items.iter().map(|i| i.amount).collect(),
        sample_days: rate.sample_days,
        free_left_secs: s.offline_free_left_secs,
        extra_available_secs: s.offline_extra_available_secs,
        offline_percent: s.offline_percent,
        has_report: s.last_report.is_some(),
        report_at_secs: u32::try_from(report.at_unix_ms / 1000).unwrap_or(u32::MAX),
        report_offline_secs: report.offline_secs,
        report_settled_secs: report.settled_secs,
        report_free_secs: report.free_secs,
        report_extra_secs: report.extra_secs,
        report_numen: clamp_u32(report.numen),
        report_gold: clamp_u32(report.gold),
        report_item_names: report.items.iter().map(|i| i.name.clone()).collect(),
        report_item_counts: report.items.iter().map(|i| i.amount).collect(),
    }
}

#[cfg(test)]
mod tests;
