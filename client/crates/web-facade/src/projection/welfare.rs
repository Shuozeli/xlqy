//! 福利 page: 活跃度 progress and sources, the five chests, the 签到
//! calendar of the month and the weekly 元宝 progress.
//!
//! One flat, read-only class (parallel arrays instead of row classes) keeps
//! the wasm-bindgen glue small; the page formats the Chinese labels.

use crate::game::WelfareState;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// `chest_states` values.
pub const CHEST_LOCKED: u8 = 0;
pub const CHEST_CLAIMABLE: u8 = 1;
pub const CHEST_CLAIMED: u8 = 2;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct WelfareView {
    /// A status has arrived (false until the first answer).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub loaded: bool,
    /// A request is in flight.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub pending: bool,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub points: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub points_cap: u32,
    /// Point sources: label, points today, daily maximum (parallel arrays).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub source_labels: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub source_points: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub source_max: Vec<u32>,
    /// Chests by tier: required points, `CHEST_*` state, contents.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub chest_points: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub chest_states: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub chest_contents: Vec<String>,
    /// Characters of the account that claimed today / allowed; whether this
    /// character is one of them.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub account_claimers: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub account_claimers_max: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub account_slot_held: bool,
    /// 签到 month as YYYYMM, its length, the Monday-based weekday (0 = 周一)
    /// of its first day, signed-day bits (bit d-1) and today's date.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub sign_month: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub month_days: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub first_weekday: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub sign_mask: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub sign_today: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub signed_today: bool,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub sign_daily_contents: String,
    /// Milestones: cumulative days, reached, contents.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub milestone_days: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub milestone_reached: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub milestone_contents: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub week_item_gold: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub week_item_gold_cap: u32,
    /// 满级经验转元神: at the cap, the carried EXP and EXP per 元神.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub at_level_cap: bool,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub exp_remainder: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub exp_per_numen: u32,
    /// The last claim's answer (empty for a plain status).
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub message: String,
    /// 周活跃 points of this week; chests by tier: required points,
    /// `CHEST_*` state, contents.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub week_points: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub weekly_points: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub weekly_states: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub weekly_contents: Vec<String>,
    /// 赛季: running, id, name, first/last server calendar day (days since
    /// 1970-01-01, inclusive), points, level / max, points per level.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_active: bool,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_id: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_name: String,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_start_day: i32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_end_day: i32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_points: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_level: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_level_max: u32,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_points_per_level: u32,
    /// 赛季 levels: level, required points, `CHEST_*` state, major (1/0),
    /// contents.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_level_numbers: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_level_points: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_level_states: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_level_major: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub season_level_contents: Vec<String>,
    /// 成就: id, name, category, description, progress, target, `CHEST_*`
    /// state (locked = 进行中), contents.
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub achievement_ids: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub achievement_names: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub achievement_categories: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub achievement_descriptions: Vec<String>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub achievement_progress: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub achievement_targets: Vec<u32>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub achievement_states: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(readonly))]
    pub achievement_contents: Vec<String>,
}

/// Monday-based weekday (0 = 周一) of the 1st of `yyyymm`; 1970-01-01 was
/// a Thursday.
fn first_weekday(month: u32) -> u32 {
    let (year, month) = (month / 100, month % 100);
    if !(1..=12).contains(&month) || year < 1970 {
        return 0;
    }
    let leap = |y: u32| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let mut days: u32 = (1970..year).map(|y| if leap(y) { 366 } else { 365 }).sum();
    let lengths = [
        31,
        if leap(year) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
    ];
    days += lengths[..(month - 1) as usize].iter().sum::<u32>();
    (days + 3) % 7
}

pub fn project_welfare(state: &WelfareState) -> WelfareView {
    let Some(status) = state.status() else {
        return WelfareView {
            pending: state.pending(),
            ..WelfareView::default()
        };
    };
    let chest_state = |claimed: bool, claimable: bool| match (claimed, claimable) {
        (true, _) => CHEST_CLAIMED,
        (false, true) => CHEST_CLAIMABLE,
        _ => CHEST_LOCKED,
    };
    WelfareView {
        loaded: true,
        pending: state.pending(),
        points: u32::from(status.points),
        points_cap: u32::from(status.points_cap),
        source_labels: status.sources.iter().map(|s| s.label.clone()).collect(),
        source_points: status.sources.iter().map(|s| u32::from(s.points)).collect(),
        source_max: status
            .sources
            .iter()
            .map(|s| u32::from(s.max_points))
            .collect(),
        chest_points: status
            .chests
            .iter()
            .map(|c| u32::from(c.points_required))
            .collect(),
        chest_states: status
            .chests
            .iter()
            .map(|c| chest_state(c.claimed, c.claimable))
            .collect(),
        chest_contents: status.chests.iter().map(|c| c.contents.clone()).collect(),
        account_claimers: u32::from(status.account_claimers),
        account_claimers_max: u32::from(status.account_claimers_max),
        account_slot_held: status.account_slot_held,
        sign_month: status.sign_month,
        month_days: u32::from(status.sign_month_days),
        first_weekday: first_weekday(status.sign_month),
        sign_mask: status.sign_mask,
        sign_today: u32::from(status.sign_today),
        signed_today: status.signed_today,
        sign_daily_contents: status.sign_daily_contents.clone(),
        milestone_days: status
            .sign_milestones
            .iter()
            .map(|m| u32::from(m.days))
            .collect(),
        milestone_reached: status
            .sign_milestones
            .iter()
            .map(|m| u8::from(m.reached))
            .collect(),
        milestone_contents: status
            .sign_milestones
            .iter()
            .map(|m| m.contents.clone())
            .collect(),
        week_item_gold: status.week_item_gold,
        week_item_gold_cap: status.week_item_gold_cap,
        at_level_cap: status.at_level_cap,
        exp_remainder: u32::try_from(status.exp_to_numen_remainder).unwrap_or(0),
        exp_per_numen: u32::try_from(status.exp_per_numen).unwrap_or(0),
        message: status.message.clone(),
        week_points: status.week_points,
        weekly_points: status
            .weekly_chests
            .iter()
            .map(|c| u32::from(c.points_required))
            .collect(),
        weekly_states: status
            .weekly_chests
            .iter()
            .map(|c| chest_state(c.claimed, c.claimable))
            .collect(),
        weekly_contents: status
            .weekly_chests
            .iter()
            .map(|c| c.contents.clone())
            .collect(),
        season_active: status.season_active,
        season_id: status.season_id,
        season_name: status.season_name.clone(),
        season_start_day: status.season_start_day,
        season_end_day: status.season_end_day,
        season_points: status.season_points,
        season_level: u32::from(status.season_level),
        season_level_max: u32::from(status.season_level_max),
        season_points_per_level: status.season_points_per_level,
        season_level_numbers: status
            .season_levels
            .iter()
            .map(|l| u32::from(l.level))
            .collect(),
        season_level_points: status
            .season_levels
            .iter()
            .map(|l| l.points_required)
            .collect(),
        season_level_states: status
            .season_levels
            .iter()
            .map(|l| chest_state(l.claimed, l.claimable))
            .collect(),
        season_level_major: status
            .season_levels
            .iter()
            .map(|l| u8::from(l.major))
            .collect(),
        season_level_contents: status
            .season_levels
            .iter()
            .map(|l| l.contents.clone())
            .collect(),
        achievement_ids: status.achievements.iter().map(|a| a.id.clone()).collect(),
        achievement_names: status.achievements.iter().map(|a| a.name.clone()).collect(),
        achievement_categories: status
            .achievements
            .iter()
            .map(|a| a.category.clone())
            .collect(),
        achievement_descriptions: status
            .achievements
            .iter()
            .map(|a| a.description.clone())
            .collect(),
        achievement_progress: status.achievements.iter().map(|a| a.progress).collect(),
        achievement_targets: status.achievements.iter().map(|a| a.target).collect(),
        achievement_states: status
            .achievements
            .iter()
            .map(|a| chest_state(a.claimed, a.achieved))
            .collect(),
        achievement_contents: status
            .achievements
            .iter()
            .map(|a| a.contents.clone())
            .collect(),
    }
}

#[cfg(test)]
mod tests;
