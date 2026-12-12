//! 每日日常 panel (`WindowId::DailyPanel`, design `docs/design/daily-panel.md`).
//!
//! One place to see and claim the day's activities without the task window:
//! a 今日 card list (签到, 活跃宝箱, 每日委托, 活动任务, 循环任务 and the
//! other 活跃 sources) with 领取 / 接取 / 前往, a 日历 day strip of the
//! server's timed events with the next one highlighted, and 说明 pages that
//! explain 强化, 宠物资质 and the starter 雪刃虎.
//!
//! The server owns every rule. 接取 still goes through the 活动大使 今日日常
//! page, but the panel answers that dialogue silently ([`capture`]), so the
//! player never sees the old choice window.

pub mod calendar;
pub mod capture;
mod cards;
pub mod explain;
mod projection;
mod reducer;

#[cfg(test)]
mod tests;

pub use calendar::{
    day_label, week_calendar, CalendarSlot, DayChip, SlotStatus, WeekCalendar,
};
pub use capture::{take_ambassador_step, AmbassadorCapture, AmbassadorStep, DailyOffer};
pub use explain::{topics, ExplainTopic};
pub use projection::{
    project, CardAction, CardKind, CardStatus, DailyCard, DailyPanelView, DailySummary,
    CARDS_PER_PAGE,
};
pub use reducer::{dispatch, reduce_event};
pub(crate) use reducer::{is_refusal, settle};

/// The panel's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DailyTab {
    #[default]
    Today,
    Calendar,
    Explain,
}

impl DailyTab {
    pub const ALL: [Self; 3] = [Self::Today, Self::Calendar, Self::Explain];

    pub fn id(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Calendar => "calendar",
            Self::Explain => "explain",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Today => crate::tr!("今日"),
            Self::Calendar => crate::tr!("日历"),
            Self::Explain => crate::tr!("说明"),
        }
    }
}

/// Client-local state of the panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DailyPanelState {
    pub tab: DailyTab,
    /// Page of the 今日 card list.
    pub page: u8,
    /// Day picked on the 日历 strip (1..7 = Monday..Sunday); 0 = today.
    pub calendar_day: u8,
    /// Selected 说明 topic.
    pub topic: u8,
}

/// Semantic events of the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DailyEvent {
    /// Open (or raise) the panel on `tab`.
    Open(DailyTab),
    Close,
    SelectTab(DailyTab),
    Page(u8),
    /// Pick a day on the 日历 strip (1..7 = Monday..Sunday).
    SelectDay(u8),
    SelectTopic(u8),
    /// A card's button.
    Act(CardAction),
    /// 一键接取: accept every offer still open.
    AcceptAll,
}

/// What a HUD 活动 shortcut click does on the desktop: 活动, 每日 and 日历
/// open this panel; 福利, 周常 and 副本 keep opening the 活动中心 tab
/// (月签, 周宝箱, 赛季, 试炼难度 live there).
pub fn shortcut_event(shortcut: crate::activity_shortcuts::ActivityShortcut) -> crate::UiEvent {
    use crate::activity_shortcuts::ActivityShortcut;
    match shortcut {
        ActivityShortcut::Main | ActivityShortcut::Daily => {
            crate::UiEvent::DailyPanel(DailyEvent::Open(DailyTab::Today))
        }
        ActivityShortcut::Calendar => crate::UiEvent::DailyPanel(DailyEvent::Open(DailyTab::Calendar)),
        other => crate::UiEvent::ActivityShortcut(other),
    }
}
