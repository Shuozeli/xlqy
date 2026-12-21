//! Modern standalone Daily Activity Center & Daily Mini-Tracker (`WindowId::ActivityHub`).
//!
//! Keeps custom daily commissions, activity goals, welfare chests, sign-in,
//! weekly/season rewards, dungeon trials, and the timed event calendar cleanly
//! separated from the classic normal NPC quest log (`WindowId::Task`) and the
//! legacy 活动大使 `KmChoice` dialogue.

pub mod guide;
mod projection;
mod reducer;
pub mod schedule;

#[cfg(test)]
mod tests;

pub use projection::{
    badges, project_hub, project_tracker, ActivityHubBadges, ActivityHubView, ActivityQuestRow,
    CommissionRow, DailyTrackerView, SpecialOfferRow, TrackerRow,
};
pub use reducer::{open_shortcut, reduce_event};
pub use guide::{guide_entries, GuideEntry, GuideSection};
pub use schedule::{calendar_entries, CalendarEntry, CalendarStatus};

use crate::activity_shortcuts::ActivityShortcut;
use crate::welfare::WelfareStatus;

/// Active tab of the standalone modern Activity Hub.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActivityTab {
    #[default]
    Daily,
    Welfare,
    Weekly,
    Dungeon,
    Calendar,
    /// 玩法介绍: static player guides (宝石镶嵌, 宝箱与钥匙).
    Guide,
}

impl ActivityTab {
    pub const ALL: [Self; 6] = [
        Self::Daily,
        Self::Welfare,
        Self::Weekly,
        Self::Dungeon,
        Self::Calendar,
        Self::Guide,
    ];

    pub fn from_shortcut(shortcut: ActivityShortcut) -> Self {
        match shortcut {
            ActivityShortcut::Main | ActivityShortcut::Daily => Self::Daily,
            ActivityShortcut::Welfare => Self::Welfare,
            ActivityShortcut::Weekly => Self::Weekly,
            ActivityShortcut::Dungeon => Self::Dungeon,
            ActivityShortcut::Calendar => Self::Calendar,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Welfare => "welfare",
            Self::Weekly => "weekly",
            Self::Dungeon => "dungeon",
            Self::Calendar => "calendar",
            Self::Guide => "guide",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Daily => crate::tr!("今日日常"),
            Self::Welfare => crate::tr!("福利签到"),
            Self::Weekly => crate::tr!("周常赛季"),
            Self::Dungeon => crate::tr!("试炼副本"),
            Self::Calendar => crate::tr!("活动日历"),
            Self::Guide => crate::tr!("玩法介绍"),
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Daily => crate::tr!("委托与活跃"),
            Self::Welfare => crate::tr!("月签与累签"),
            Self::Weekly => crate::tr!("周宝箱赛季"),
            Self::Dungeon => crate::tr!("通天塔试炼"),
            Self::Calendar => crate::tr!("定时时间轴"),
            Self::Guide => crate::tr!("镶嵌与宝箱"),
        }
    }
}

/// Persistent client-local state of the modern Activity Hub & floating tracker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityHubState {
    pub active_tab: ActivityTab,
    pub tracker_expanded: bool,
    pub welfare: Option<WelfareStatus>,
    /// Last transient status/reward notice from `S2cWelfareStatus::message`.
    pub notice: String,
    /// Selected difficulty index (0=普通, 1=困难, 2=噩梦) for [灵兽谷, 御风台].
    pub trial_difficulty: [u8; 2],
    /// Optional clock override `(hour, minute, is_sunday)` for calendar previews & tests.
    pub clock_override: Option<(u8, u8, bool)>,
    /// Selected entry of the 玩法介绍 tab (index into [`guide_entries`]).
    pub guide_entry: u8,
    /// Page of the selected 玩法介绍 entry; the draw clamps it to the page
    /// count its layout produces, and selecting an entry resets it.
    pub guide_page: u8,
    /// Whether the inline glass 「专项任务大厅」 sub-view is open on the Daily tab.
    pub special_hall_open: bool,
}

impl Default for ActivityHubState {
    fn default() -> Self {
        Self {
            active_tab: ActivityTab::Daily,
            tracker_expanded: true,
            welfare: None,
            notice: String::new(),
            trial_difficulty: [0, 0],
            clock_override: None,
            guide_entry: 0,
            guide_page: 0,
            special_hall_open: false,
        }
    }
}

/// Semantic UI events owned by the standalone modern Daily Activity system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActivityHubEvent {
    SelectTab(ActivityTab),
    Close,
    ToggleTracker,
    /// Inbound `S2cWelfareStatus` frame decoded from the server.
    WelfareStatus(Box<WelfareStatus>),
    /// Claim daily 活跃度 chest (tier 0..4 = 20/40/60/80/100).
    ClaimChest(u8),
    /// Perform today's monthly sign-in.
    SignIn,
    /// Claim 周活跃 chest (tier 0..2 = 300/500/700).
    ClaimWeekly(u8),
    /// Claim every reached 赛季 level (tier 0 = all).
    ClaimSeasonAll,
    /// Claim a completed 成就 by id.
    ClaimAchievement(String),
    /// Toggle 离线挂机 enabled/disabled.
    ToggleOffline,
    /// Abandon an accepted custom 活动任务 without opening the normal task log.
    AbandonActivity {
        task_id: String,
        revision: u64,
    },
    /// Directly accept all unaccepted daily commissions without legacy dialogue.
    AcceptAllCommissions,
    /// Directly accept one daily commission by index (0..3) without legacy dialogue.
    AcceptCommission(usize),
    /// Directly accept one declared special activity task (`daily/tower`, etc.).
    AcceptActivityOffer(String),
    /// Toggle the inline glass 「专项任务大厅」 sub-view on the Daily tab.
    ToggleSpecialHall,
    /// Delegate to a remote 活动大使 page for server-owned instance entry or offers.
    OpenAmbassadorPage(String),
    /// 「进入挑战」 of a 试炼副本 trial card (index into [灵兽谷, 御风台]): opens
    /// the 活动大使 trial row of the selected difficulty, so the server enters
    /// the trial at once (`trial:<id>:<difficulty>`).
    EnterTrial(usize),
    /// Local difficulty selector on the 试炼副本 tab.
    SelectTrialDifficulty {
        trial_index: usize,
        difficulty: u8,
    },
    /// Local entry selector on the 玩法介绍 tab.
    SelectGuideEntry(u8),
    /// Local page selector of the selected 玩法介绍 entry.
    SelectGuidePage(u8),
}
