//! `welfare.fbs` ⇄ `xlqy_core::welfare`: 福利 status/claim requests out,
//! complete status frames in. The status frame is outside `S2cKind`
//! (`decode_s2c` reports it as `Other`), so clients without a 福利 view
//! ignore it.

use xlqy_core::welfare::{
    WelfareAchievement, WelfareAction, WelfareCalendarEvent, WelfareChest, WelfareMilestone,
    WelfarePointSource, WelfareSeasonLevel, WelfareStatus, WelfareTrialInfo, WelfareWeeklyChest,
};

use crate::proto::wrapper::xlqy3::proto as p;

/// Whether an `S2cKind::Other` discriminant is a 福利 status frame.
pub fn is_welfare_kind(kind: u8) -> bool {
    kind == p::AnyS2c::S2cWelfareStatus.0
}

/// Size-prefixed `C2sWrapper { C2sWelfareRequest }`.
pub fn encode_welfare_request(action: &WelfareAction) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(64);
    let key = (!action.key().is_empty()).then(|| b.create_string(action.key()));
    let body = p::C2sWelfareRequest::create(
        &mut b,
        &p::C2sWelfareRequestArgs {
            action: p::WelfareAction(action.wire_value()),
            tier: action.tier(),
            key,
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sWelfareRequest,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

fn text(value: Option<&str>) -> String {
    value.unwrap_or_default().to_owned()
}

/// Decode a size-prefixed `S2cWelfareStatus`; `None` for anything else or a
/// frame that fails verification.
pub fn decode_welfare_frame(frame: &[u8]) -> Option<WelfareStatus> {
    let w = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let s = w.msg_as_s2c_welfare_status()?;
    Some(WelfareStatus {
        result: s.result().0,
        message: text(s.message()),
        points: s.points(),
        points_cap: s.points_cap(),
        sources: s
            .sources()
            .map(|values| {
                values
                    .iter()
                    .map(|value| WelfarePointSource {
                        label: text(value.label()),
                        points: value.points(),
                        max_points: value.max_points(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        chests: s
            .chests()
            .map(|values| {
                values
                    .iter()
                    .map(|value| WelfareChest {
                        tier: value.tier(),
                        points_required: value.points_required(),
                        claimed: value.claimed(),
                        claimable: value.claimable(),
                        contents: text(value.contents()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        account_claimers: s.account_claimers(),
        account_claimers_max: s.account_claimers_max(),
        account_slot_held: s.account_slot_held(),
        sign_month: s.sign_month(),
        sign_month_days: s.sign_month_days(),
        sign_mask: s.sign_mask(),
        signed_today: s.signed_today(),
        sign_today: s.sign_today(),
        sign_daily_contents: text(s.sign_daily_contents()),
        sign_milestones: s
            .sign_milestones()
            .map(|values| {
                values
                    .iter()
                    .map(|value| WelfareMilestone {
                        days: value.days(),
                        reached: value.reached(),
                        contents: text(value.contents()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        week_item_gold: s.week_item_gold(),
        week_item_gold_cap: s.week_item_gold_cap(),
        exp_to_numen_remainder: s.exp_to_numen_remainder(),
        exp_per_numen: s.exp_per_numen(),
        at_level_cap: s.at_level_cap(),
        week_points: s.week_points(),
        weekly_chests: s
            .weekly_chests()
            .map(|values| {
                values
                    .iter()
                    .map(|value| WelfareWeeklyChest {
                        tier: value.tier(),
                        points_required: value.points_required(),
                        claimed: value.claimed(),
                        claimable: value.claimable(),
                        contents: text(value.contents()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        season_active: s.season_active(),
        season_id: s.season_id(),
        season_name: text(s.season_name()),
        season_start_day: s.season_start_day(),
        season_end_day: s.season_end_day(),
        season_points: s.season_points(),
        season_level: s.season_level(),
        season_level_max: s.season_level_max(),
        season_points_per_level: s.season_points_per_level(),
        season_levels: s
            .season_levels()
            .map(|values| {
                values
                    .iter()
                    .map(|value| WelfareSeasonLevel {
                        level: value.level(),
                        points_required: value.points_required(),
                        claimed: value.claimed(),
                        claimable: value.claimable(),
                        major: value.major(),
                        contents: text(value.contents()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        achievements: s
            .achievements()
            .map(|values| {
                values
                    .iter()
                    .map(|value| WelfareAchievement {
                        id: text(value.id()),
                        name: text(value.name()),
                        category: text(value.category()),
                        description: text(value.description()),
                        progress: value.progress(),
                        target: value.target(),
                        achieved: value.achieved(),
                        claimed: value.claimed(),
                        contents: text(value.contents()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        tower_top_floor: s.tower_top_floor(),
        trials: s
            .trials()
            .map(|values| {
                values
                    .iter()
                    .map(|value| WelfareTrialInfo {
                        id: text(value.id()),
                        name: text(value.name()),
                        top_grade_contents: text(value.top_grade_contents()),
                        floor_choices: value
                            .floor_choices()
                            .map(|floors| floors.iter().collect())
                            .unwrap_or_default(),
                        best_floor: value.best_floor(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        calendar: s
            .calendar()
            .map(|values| {
                values
                    .iter()
                    .map(|value| WelfareCalendarEvent {
                        name: text(value.name()),
                        place: text(value.place()),
                        weekday: value.weekday(),
                        start_minute: value.start_minute(),
                        end_minute: value.end_minute(),
                        all_day: value.all_day(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        calendar_weekday: s.calendar_weekday(),
        calendar_minute: s.calendar_minute(),
    })
}

#[cfg(test)]
#[path = "welfare_tests.rs"]
mod tests;
