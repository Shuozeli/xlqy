//! `welfare.fbs` frames. The status frame is built directly (like the 日志
//! pages), so it never passes through the legacy `S2cMsg` model.

use crate::{models::C2sMsg, proto::wrapper::xlqy3::proto as p};
use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum WelfareAction {
    #[default]
    Status = 0,
    ClaimChest = 1,
    SignIn = 2,
    /// Batch 4: claim the 周活跃 chest of `tier` (0..2).
    ClaimWeekly = 3,
    /// Batch 4: claim 赛季 level `tier`; 0 claims every claimable level.
    ClaimSeason = 4,
    /// Batch 4: claim the 成就 `key`.
    ClaimAchievement = 5,
    /// HUD 活动 shortcut: open the 活动大使 menu at page `key` remotely.
    OpenAmbassador = 6,
}

impl WelfareAction {
    /// Unknown wire values are not actions; the server answers with status.
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Status),
            1 => Some(Self::ClaimChest),
            2 => Some(Self::SignIn),
            3 => Some(Self::ClaimWeekly),
            4 => Some(Self::ClaimSeason),
            5 => Some(Self::ClaimAchievement),
            6 => Some(Self::OpenAmbassador),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum WelfareResult {
    #[default]
    None = 0,
    Claimed = 1,
    NotEnoughPoints = 2,
    AlreadyClaimed = 3,
    AccountLimit = 4,
    BagFull = 5,
    AlreadySigned = 6,
    InvalidTier = 7,
    Unavailable = 8,
    NotReached = 9,
    NoSeason = 10,
    UnknownKey = 11,
}

impl WelfareResult {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Claimed,
            2 => Self::NotEnoughPoints,
            3 => Self::AlreadyClaimed,
            4 => Self::AccountLimit,
            5 => Self::BagFull,
            6 => Self::AlreadySigned,
            7 => Self::InvalidTier,
            8 => Self::Unavailable,
            9 => Self::NotReached,
            10 => Self::NoSeason,
            11 => Self::UnknownKey,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PointSource {
    pub label: String,
    pub points: u16,
    pub max_points: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChestStatus {
    pub tier: u8,
    pub points_required: u16,
    pub claimed: bool,
    pub claimable: bool,
    pub contents: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SignMilestoneStatus {
    pub days: u8,
    pub reached: bool,
    pub contents: String,
}

/// One 周活跃 chest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WeeklyChestStatus {
    pub tier: u8,
    pub points_required: u16,
    pub claimed: bool,
    pub claimable: bool,
    pub contents: String,
}

/// One 赛季 track level.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeasonLevelStatus {
    pub level: u8,
    pub points_required: u32,
    pub claimed: bool,
    pub claimable: bool,
    pub major: bool,
    pub contents: String,
}

/// One 成就.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AchievementStatus {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub progress: u32,
    pub target: u32,
    pub achieved: bool,
    pub claimed: bool,
    pub contents: String,
}

/// One 试炼副本 trial (appended 2026-11-22).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrialInfoStatus {
    pub id: String,
    pub name: String,
    pub top_grade_contents: String,
    /// 灵兽谷: enterable floors, today's first (appended 2026-12-16).
    pub floor_choices: Vec<u16>,
    pub best_floor: u16,
}

/// One 活动日历 row (appended 2026-11-22).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CalendarEventStatus {
    pub name: String,
    pub place: String,
    /// 0 = every day; 1..7 = Monday..Sunday only.
    pub weekday: u8,
    pub start_minute: u16,
    pub end_minute: u16,
    pub all_day: bool,
}

impl CalendarEventStatus {
    /// Whether the row runs on `weekday` (1..7 = Monday..Sunday).
    pub fn runs_on(&self, weekday: u8) -> bool {
        self.weekday == 0 || self.weekday == weekday
    }

    /// `HH:MM-HH:MM`, or 全天开放 for an all-day row.
    pub fn hours(&self) -> String {
        if self.all_day {
            return crate::tr!("全天开放").to_owned();
        }
        format!(
            "{:02}:{:02}-{:02}:{:02}",
            self.start_minute / 60,
            self.start_minute % 60,
            self.end_minute / 60,
            self.end_minute % 60
        )
    }
}

/// One complete `S2cWelfareStatus`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WelfareStatus {
    pub result: WelfareResult,
    pub message: String,
    pub day: i32,
    pub points: u16,
    pub points_cap: u16,
    pub sources: Vec<PointSource>,
    pub chests: Vec<ChestStatus>,
    pub account_claimers: u8,
    pub account_claimers_max: u8,
    pub account_slot_held: bool,
    pub sign_month: u32,
    pub sign_month_days: u8,
    pub sign_mask: u32,
    pub signed_today: bool,
    pub sign_today: u8,
    pub sign_daily_contents: String,
    pub sign_milestones: Vec<SignMilestoneStatus>,
    pub week_item_gold: u32,
    pub week_item_gold_cap: u32,
    pub exp_to_numen_remainder: i64,
    pub exp_per_numen: i64,
    pub at_level_cap: bool,
    // Batch 4.
    pub week_points: u32,
    pub weekly_chests: Vec<WeeklyChestStatus>,
    pub season_active: bool,
    pub season_id: u32,
    pub season_name: String,
    pub season_start_day: i32,
    pub season_end_day: i32,
    pub season_points: u32,
    pub season_level: u8,
    pub season_level_max: u8,
    pub season_points_per_level: u32,
    pub season_levels: Vec<SeasonLevelStatus>,
    pub achievements: Vec<AchievementStatus>,
    // 2026-11-22: 试炼副本 and 活动日历 facts.
    pub tower_top_floor: u16,
    pub trials: Vec<TrialInfoStatus>,
    pub calendar: Vec<CalendarEventStatus>,
    pub calendar_weekday: u8,
    pub calendar_minute: u16,
}

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    action: WelfareAction,
    tier: u8,
    key: &str,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let key = (!key.is_empty()).then(|| b.create_string(key));
    let request = p::C2sWelfareRequest::create(
        b,
        &p::C2sWelfareRequestArgs {
            action: p::WelfareAction(action as u8),
            tier,
            key,
        },
    );
    (p::AnyC2s::C2sWelfareRequest, request.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let request = wrapper
        .msg_as_c2s_welfare_request()
        .ok_or_else(|| anyhow!("missing C2sWelfareRequest"))?;
    let action = WelfareAction::from_u8(request.action().0)
        .ok_or_else(|| anyhow!("unknown welfare action {}", request.action().0))?;
    Ok(C2sMsg::WelfareRequest {
        action,
        tier: request.tier(),
        key: request.key().unwrap_or_default().to_owned(),
    })
}

/// Size-prefixed `S2cWrapper { S2cWelfareStatus }`.
pub fn status_frame(status: &WelfareStatus) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(1024);
    let sources: Vec<_> = status
        .sources
        .iter()
        .map(|source| {
            let label = b.create_string(&source.label);
            p::WelfarePointSource::create(
                &mut b,
                &p::WelfarePointSourceArgs {
                    label: Some(label),
                    points: source.points,
                    max_points: source.max_points,
                },
            )
        })
        .collect();
    let sources = b.create_vector(&sources);
    let chests: Vec<_> = status
        .chests
        .iter()
        .map(|chest| {
            let contents = b.create_string(&chest.contents);
            p::WelfareChest::create(
                &mut b,
                &p::WelfareChestArgs {
                    tier: chest.tier,
                    points_required: chest.points_required,
                    claimed: chest.claimed,
                    claimable: chest.claimable,
                    contents: Some(contents),
                },
            )
        })
        .collect();
    let chests = b.create_vector(&chests);
    let milestones: Vec<_> = status
        .sign_milestones
        .iter()
        .map(|milestone| {
            let contents = b.create_string(&milestone.contents);
            p::WelfareSignMilestone::create(
                &mut b,
                &p::WelfareSignMilestoneArgs {
                    days: milestone.days,
                    reached: milestone.reached,
                    contents: Some(contents),
                },
            )
        })
        .collect();
    let milestones = b.create_vector(&milestones);
    let weekly: Vec<_> = status
        .weekly_chests
        .iter()
        .map(|chest| {
            let contents = b.create_string(&chest.contents);
            p::WelfareWeeklyChest::create(
                &mut b,
                &p::WelfareWeeklyChestArgs {
                    tier: chest.tier,
                    points_required: chest.points_required,
                    claimed: chest.claimed,
                    claimable: chest.claimable,
                    contents: Some(contents),
                },
            )
        })
        .collect();
    let weekly = b.create_vector(&weekly);
    let levels: Vec<_> = status
        .season_levels
        .iter()
        .map(|level| {
            let contents = b.create_string(&level.contents);
            p::WelfareSeasonLevel::create(
                &mut b,
                &p::WelfareSeasonLevelArgs {
                    level: level.level,
                    points_required: level.points_required,
                    claimed: level.claimed,
                    claimable: level.claimable,
                    major: level.major,
                    contents: Some(contents),
                },
            )
        })
        .collect();
    let levels = b.create_vector(&levels);
    let achievements: Vec<_> = status
        .achievements
        .iter()
        .map(|achievement| {
            let id = b.create_string(&achievement.id);
            let name = b.create_string(&achievement.name);
            let category = b.create_string(&achievement.category);
            let description = b.create_string(&achievement.description);
            let contents = b.create_string(&achievement.contents);
            p::WelfareAchievement::create(
                &mut b,
                &p::WelfareAchievementArgs {
                    id: Some(id),
                    name: Some(name),
                    category: Some(category),
                    description: Some(description),
                    progress: achievement.progress,
                    target: achievement.target,
                    achieved: achievement.achieved,
                    claimed: achievement.claimed,
                    contents: Some(contents),
                },
            )
        })
        .collect();
    let achievements = b.create_vector(&achievements);
    let trials: Vec<_> = status
        .trials
        .iter()
        .map(|trial| {
            let id = b.create_string(&trial.id);
            let name = b.create_string(&trial.name);
            let contents = b.create_string(&trial.top_grade_contents);
            let floor_choices = b.create_vector(&trial.floor_choices);
            p::WelfareTrialInfo::create(
                &mut b,
                &p::WelfareTrialInfoArgs {
                    id: Some(id),
                    name: Some(name),
                    top_grade_contents: Some(contents),
                    floor_choices: Some(floor_choices),
                    best_floor: trial.best_floor,
                },
            )
        })
        .collect();
    let trials = b.create_vector(&trials);
    let calendar: Vec<_> = status
        .calendar
        .iter()
        .map(|event| {
            let name = b.create_string(&event.name);
            let place = b.create_string(&event.place);
            p::WelfareCalendarEvent::create(
                &mut b,
                &p::WelfareCalendarEventArgs {
                    name: Some(name),
                    place: Some(place),
                    weekday: event.weekday,
                    start_minute: event.start_minute,
                    end_minute: event.end_minute,
                    all_day: event.all_day,
                },
            )
        })
        .collect();
    let calendar = b.create_vector(&calendar);
    let season_name = b.create_string(&status.season_name);
    let message = b.create_string(&status.message);
    let daily = b.create_string(&status.sign_daily_contents);
    let body = p::S2cWelfareStatus::create(
        &mut b,
        &p::S2cWelfareStatusArgs {
            result: p::WelfareResult(status.result as u8),
            message: Some(message),
            day: status.day,
            points: status.points,
            points_cap: status.points_cap,
            sources: Some(sources),
            chests: Some(chests),
            account_claimers: status.account_claimers,
            account_claimers_max: status.account_claimers_max,
            account_slot_held: status.account_slot_held,
            sign_month: status.sign_month,
            sign_month_days: status.sign_month_days,
            sign_mask: status.sign_mask,
            signed_today: status.signed_today,
            sign_today: status.sign_today,
            sign_daily_contents: Some(daily),
            sign_milestones: Some(milestones),
            week_item_gold: status.week_item_gold,
            week_item_gold_cap: status.week_item_gold_cap,
            exp_to_numen_remainder: status.exp_to_numen_remainder,
            exp_per_numen: status.exp_per_numen,
            at_level_cap: status.at_level_cap,
            week_points: status.week_points,
            weekly_chests: Some(weekly),
            season_active: status.season_active,
            season_id: status.season_id,
            season_name: Some(season_name),
            season_start_day: status.season_start_day,
            season_end_day: status.season_end_day,
            season_points: status.season_points,
            season_level: status.season_level,
            season_level_max: status.season_level_max,
            season_points_per_level: status.season_points_per_level,
            season_levels: Some(levels),
            achievements: Some(achievements),
            tower_top_floor: status.tower_top_floor,
            trials: Some(trials),
            calendar: Some(calendar),
            calendar_weekday: status.calendar_weekday,
            calendar_minute: status.calendar_minute,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cWelfareStatus,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

/// Decode a size-prefixed `S2cWelfareStatus` (tests and tools; clients use
/// their own wire crate). `None` for any other or unverifiable frame.
pub fn decode_status_frame(frame: &[u8]) -> Option<WelfareStatus> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    let status = wrapper.msg_as_s2c_welfare_status()?;
    let text = |value: Option<&str>| value.unwrap_or_default().to_owned();
    Some(WelfareStatus {
        result: WelfareResult::from_u8(status.result().0),
        message: text(status.message()),
        day: status.day(),
        points: status.points(),
        points_cap: status.points_cap(),
        sources: status
            .sources()
            .map(|values| {
                values
                    .iter()
                    .map(|value| PointSource {
                        label: text(value.label()),
                        points: value.points(),
                        max_points: value.max_points(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        chests: status
            .chests()
            .map(|values| {
                values
                    .iter()
                    .map(|value| ChestStatus {
                        tier: value.tier(),
                        points_required: value.points_required(),
                        claimed: value.claimed(),
                        claimable: value.claimable(),
                        contents: text(value.contents()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        account_claimers: status.account_claimers(),
        account_claimers_max: status.account_claimers_max(),
        account_slot_held: status.account_slot_held(),
        sign_month: status.sign_month(),
        sign_month_days: status.sign_month_days(),
        sign_mask: status.sign_mask(),
        signed_today: status.signed_today(),
        sign_today: status.sign_today(),
        sign_daily_contents: text(status.sign_daily_contents()),
        sign_milestones: status
            .sign_milestones()
            .map(|values| {
                values
                    .iter()
                    .map(|value| SignMilestoneStatus {
                        days: value.days(),
                        reached: value.reached(),
                        contents: text(value.contents()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        week_item_gold: status.week_item_gold(),
        week_item_gold_cap: status.week_item_gold_cap(),
        exp_to_numen_remainder: status.exp_to_numen_remainder(),
        exp_per_numen: status.exp_per_numen(),
        at_level_cap: status.at_level_cap(),
        week_points: status.week_points(),
        weekly_chests: status
            .weekly_chests()
            .map(|values| {
                values
                    .iter()
                    .map(|value| WeeklyChestStatus {
                        tier: value.tier(),
                        points_required: value.points_required(),
                        claimed: value.claimed(),
                        claimable: value.claimable(),
                        contents: text(value.contents()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        season_active: status.season_active(),
        season_id: status.season_id(),
        season_name: text(status.season_name()),
        season_start_day: status.season_start_day(),
        season_end_day: status.season_end_day(),
        season_points: status.season_points(),
        season_level: status.season_level(),
        season_level_max: status.season_level_max(),
        season_points_per_level: status.season_points_per_level(),
        season_levels: status
            .season_levels()
            .map(|values| {
                values
                    .iter()
                    .map(|value| SeasonLevelStatus {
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
        achievements: status
            .achievements()
            .map(|values| {
                values
                    .iter()
                    .map(|value| AchievementStatus {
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
        tower_top_floor: status.tower_top_floor(),
        trials: status
            .trials()
            .map(|values| {
                values
                    .iter()
                    .map(|value| TrialInfoStatus {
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
        calendar: status
            .calendar()
            .map(|values| {
                values
                    .iter()
                    .map(|value| CalendarEventStatus {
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
        calendar_weekday: status.calendar_weekday(),
        calendar_minute: status.calendar_minute(),
    })
}
