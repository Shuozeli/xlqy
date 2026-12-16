//! 福利: the server's 活跃度 / 宝箱 / 签到 / weekly 元宝 status as a client
//! model. The server owns every rule and number; clients only show the last
//! status and send status/claim requests. `xlqy_wire::welfare` converts the
//! `welfare.fbs` frames.

/// What a request asks the server to do (`WelfareAction` wire values).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WelfareAction {
    Status,
    /// Claim the chest of this tier (0..4 = 20/40/60/80/100 点).
    ClaimChest(u8),
    SignIn,
    /// Claim the 周活跃 chest of this tier (0..2 = 300/500/700).
    ClaimWeekly(u8),
    /// Claim this 赛季 level (1..50); 0 = every claimable level.
    ClaimSeason(u8),
    /// Claim the 成就 with this id.
    ClaimAchievement(String),
    /// HUD 活动 shortcut: open the 活动大使 menu at this page remotely.
    OpenAmbassador(String),
}

impl WelfareAction {
    pub fn wire_value(&self) -> u8 {
        match self {
            Self::Status => 0,
            Self::ClaimChest(_) => 1,
            Self::SignIn => 2,
            Self::ClaimWeekly(_) => 3,
            Self::ClaimSeason(_) => 4,
            Self::ClaimAchievement(_) => 5,
            Self::OpenAmbassador(_) => 6,
        }
    }

    pub fn tier(&self) -> u8 {
        match self {
            Self::ClaimChest(tier) | Self::ClaimWeekly(tier) | Self::ClaimSeason(tier) => *tier,
            _ => 0,
        }
    }

    /// The 成就 id of `ClaimAchievement` or the page of `OpenAmbassador`
    /// (empty otherwise).
    pub fn key(&self) -> &str {
        match self {
            Self::ClaimAchievement(key) | Self::OpenAmbassador(key) => key,
            _ => "",
        }
    }
}

/// `WelfareResult::Claimed` on the wire.
pub const RESULT_CLAIMED: u8 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelfarePointSource {
    pub label: String,
    pub points: u16,
    pub max_points: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelfareChest {
    pub tier: u8,
    pub points_required: u16,
    pub claimed: bool,
    pub claimable: bool,
    pub contents: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelfareMilestone {
    pub days: u8,
    pub reached: bool,
    pub contents: String,
}

/// One 周活跃 chest (weekly sum of daily 活跃度; Monday 00:00 reset).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelfareWeeklyChest {
    pub tier: u8,
    pub points_required: u16,
    pub claimed: bool,
    pub claimable: bool,
    pub contents: String,
}

/// One 赛季 track level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelfareSeasonLevel {
    pub level: u8,
    pub points_required: u32,
    pub claimed: bool,
    pub claimable: bool,
    /// A fixed equipment milestone (levels 10/25/40/50).
    pub major: bool,
    pub contents: String,
}

/// One one-time 成就.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelfareAchievement {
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

/// One 试炼副本 trial (灵兽谷 / 御风台) as the server declares it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelfareTrialInfo {
    /// Trial id of the `trial:<id>:<difficulty>` 活动大使 page key.
    pub id: String,
    pub name: String,
    /// 御风台's 普通 S-grade reward or 灵兽谷's daily reward on today's floor,
    /// the server's short text.
    pub top_grade_contents: String,
    /// 灵兽谷: the floors open today, today's first; the index is the
    /// `<difficulty>` of the page key. Empty for 御风台.
    pub floor_choices: Vec<u16>,
    pub best_floor: u16,
}

impl WelfareTrialInfo {
    /// Labels of the card's three choices: floors in 灵兽谷, difficulties in
    /// 御风台 (and from a server that sends no floors).
    pub fn choice_labels(&self) -> [String; 3] {
        let names = [crate::tr!("普通"), crate::tr!("困难"), crate::tr!("噩梦")];
        std::array::from_fn(|index| {
            self.floor_choices.get(index).map_or_else(
                || names[index].to_owned(),
                |floor| crate::tr!("第{}层", floor),
            )
        })
    }

    /// The reward line under the choices.
    pub fn reward_line(&self) -> String {
        if self.top_grade_contents.is_empty() {
            String::new()
        } else if self.floor_choices.is_empty() {
            crate::tr!("S级：{}", self.top_grade_contents)
        } else {
            crate::tr!(
                "最高{}层 · 今日：{}",
                self.best_floor,
                self.top_grade_contents
            )
        }
    }
}

/// One row of the server's 活动日历.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelfareCalendarEvent {
    pub name: String,
    pub place: String,
    /// 0 = every day; 1..7 = Monday..Sunday only.
    pub weekday: u8,
    /// Minutes after 00:00, server local time; the end is exclusive.
    pub start_minute: u16,
    pub end_minute: u16,
    /// Open all day (an always-open activity).
    pub all_day: bool,
}

/// One complete `S2cWelfareStatus`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelfareStatus {
    /// Wire `WelfareResult` (0 = plain status).
    pub result: u8,
    pub message: String,
    pub points: u16,
    pub points_cap: u16,
    pub sources: Vec<WelfarePointSource>,
    pub chests: Vec<WelfareChest>,
    pub account_claimers: u8,
    pub account_claimers_max: u8,
    pub account_slot_held: bool,
    pub sign_month: u32,
    pub sign_month_days: u8,
    pub sign_mask: u32,
    pub signed_today: bool,
    pub sign_today: u8,
    pub sign_daily_contents: String,
    pub sign_milestones: Vec<WelfareMilestone>,
    pub week_item_gold: u32,
    pub week_item_gold_cap: u32,
    pub exp_to_numen_remainder: i64,
    pub exp_per_numen: i64,
    pub at_level_cap: bool,
    /// 周活跃 points of this week and its chests.
    pub week_points: u32,
    pub weekly_chests: Vec<WelfareWeeklyChest>,
    /// 赛季: whether one is running, its id/name, first and last server
    /// calendar day (days since 1970-01-01, inclusive), points and level.
    pub season_active: bool,
    pub season_id: u32,
    pub season_name: String,
    pub season_start_day: i32,
    pub season_end_day: i32,
    pub season_points: u32,
    pub season_level: u8,
    pub season_level_max: u8,
    pub season_points_per_level: u32,
    pub season_levels: Vec<WelfareSeasonLevel>,
    pub achievements: Vec<WelfareAchievement>,
    /// Floor count of the server's 通天塔 (0 = unknown).
    pub tower_top_floor: u16,
    pub trials: Vec<WelfareTrialInfo>,
    /// Every 活动日历 row of the week, in start order.
    pub calendar: Vec<WelfareCalendarEvent>,
    /// Server weekday (1..7 = Monday..Sunday) and minute of the day when the
    /// status was built (0 = unknown).
    pub calendar_weekday: u8,
    pub calendar_minute: u16,
}
