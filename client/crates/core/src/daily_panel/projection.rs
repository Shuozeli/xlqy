//! The 今日 cards, the summary strip and the whole panel view.
//!
//! Everything comes from server state the client already holds: the last
//! `S2cWelfareStatus` (签到, 活跃宝箱, 活跃 sources, calendar), the last
//! `S2cAfkStatus` (每日任务, 循环任务), the task snapshot's 活动任务 rows and
//! the offers read from the 活动大使 今日日常 page ([`super::capture`]).

use crate::activity_shortcuts::ActivityShortcut;
use crate::model::UiModel;
use crate::welfare::WelfareStatus;
use crate::world::WorldSnapshot;
use crate::MapNpcPlacement;

use super::calendar::{week_calendar, WeekCalendar};
use super::capture::Pending;
use super::cards::cards;
use super::explain::{topics, ExplainTopic};
use super::tasks::DailyTasksView;
use super::DailyTab;

/// Cards on one 今日 page (two columns of four).
pub const CARDS_PER_PAGE: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind {
    SignIn,
    Chest,
    /// An old 每日委托, or the summary of 每日任务.
    Commission,
    Activity,
    Cycle,
    Source,
    /// A switch, not something to finish (离线挂机).
    Setting,
}

/// A card's state, in the order the list shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CardStatus {
    Claimable,
    Acceptable,
    InProgress,
    /// Not reached yet (a chest below its points).
    Waiting,
    Done,
}

impl CardStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Claimable => crate::tr!("可领取"),
            Self::Acceptable => crate::tr!("可接取"),
            Self::InProgress => crate::tr!("进行中"),
            Self::Waiting => crate::tr!("未达成"),
            Self::Done => crate::tr!("已完成"),
        }
    }
}

/// What a card's button does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardAction {
    SignIn,
    ClaimChest(u8),
    /// Accept this 今日日常 offer key.
    Accept(String),
    /// Accept everything still open (a 每日委托 whose offer row is unknown).
    AcceptAll,
    /// Open this 活动大使 page (通天塔 entry).
    Ambassador(String),
    /// Open the 活动中心 on this shortcut's tab.
    Hub(ActivityShortcut),
    /// Walk to an NPC of the current map.
    FindNpc { name: String, x: i32, y: i32 },
    /// The current map has no such place: name the map to go to.
    Travel(String),
    /// Switch to the 每日任务 tab.
    Tasks,
    /// Switch to the 日历 tab.
    Calendar,
    /// Turn 离线挂机 on or off.
    ToggleOffline(bool),
}

/// One 今日 card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyCard {
    /// Stable id: `signin`, `chest`, `commission.<n>`, `activity.<key>`,
    /// `cycle`, `online`, `event`, `boss`.
    pub id: String,
    pub kind: CardKind,
    pub title: String,
    pub detail: String,
    pub reward: String,
    pub progress: u32,
    pub required: u32,
    pub status: CardStatus,
    pub action: Option<CardAction>,
}

impl DailyCard {
    /// The status chip: a switch shows its state, not a progress word.
    pub fn status_label(&self) -> &'static str {
        match self.action {
            Some(CardAction::ToggleOffline(true)) => crate::tr!("已关闭"),
            Some(CardAction::ToggleOffline(false)) => crate::tr!("已开启"),
            _ => self.status.label(),
        }
    }

    /// The button text, or `None` when the card has no button.
    pub fn action_label(&self) -> Option<&'static str> {
        let action = self.action.as_ref()?;
        if let CardAction::ToggleOffline(on) = action {
            return Some(if *on { crate::tr!("开启") } else { crate::tr!("关闭") });
        }
        Some(match (self.status, action) {
            (_, CardAction::Tasks) => crate::tr!("去做"),
            (CardStatus::Claimable, _) => crate::tr!("领取"),
            (CardStatus::Acceptable, _) => crate::tr!("接取"),
            (CardStatus::Done, _) => return None,
            _ => crate::tr!("前往"),
        })
    }
}

/// The strip over the cards.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DailySummary {
    pub points: u16,
    pub points_cap: u16,
    /// (points required, claimed, claimable) per chest.
    pub chests: Vec<(u16, bool, bool)>,
    pub claimable: usize,
    pub acceptable: usize,
    pub done: usize,
    pub total: usize,
}

/// The whole panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyPanelView {
    pub tab: DailyTab,
    /// The tabs to show (每日任务 and 收购 need [`Self::tasks`]).
    pub tabs: Vec<DailyTab>,
    /// 每日任务 and 收购; `None` with an older server.
    pub tasks: Option<DailyTasksView>,
    /// A welfare status has arrived.
    pub loaded: bool,
    pub summary: DailySummary,
    /// Every card, sorted by status; the view shows [`Self::page`].
    pub cards: Vec<DailyCard>,
    pub page: usize,
    pub pages: usize,
    /// An accept run is waiting for the 活动大使.
    pub busy: bool,
    pub notice: String,
    pub calendar: WeekCalendar,
    pub topics: Vec<ExplainTopic>,
    pub topic: usize,
}

impl DailyPanelView {
    pub fn page_cards(&self) -> &[DailyCard] {
        let start = (self.page * CARDS_PER_PAGE).min(self.cards.len());
        let end = (start + CARDS_PER_PAGE).min(self.cards.len());
        &self.cards[start..end]
    }
}

fn summary(welfare: Option<&WelfareStatus>, cards: &[DailyCard]) -> DailySummary {
    let count = |status| cards.iter().filter(|card| card.status == status).count();
    DailySummary {
        points: welfare.map_or(0, |w| w.points),
        points_cap: welfare.map_or(100, |w| w.points_cap.max(1)),
        chests: welfare.map_or_else(Vec::new, |w| {
            w.chests
                .iter()
                .map(|c| (c.points_required, c.claimed, c.claimable && !c.claimed))
                .collect()
        }),
        claimable: count(CardStatus::Claimable),
        acceptable: count(CardStatus::Acceptable),
        done: count(CardStatus::Done),
        total: cards.iter().filter(|card| card.kind != CardKind::Setting).count(),
    }
}

/// Project the open panel. `placements` are the current map's NPCs (for
/// 前往 on 循环任务).
pub fn project(model: &UiModel, world: &WorldSnapshot, placements: &[MapNpcPlacement]) -> DailyPanelView {
    let state = &model.daily_panel;
    let welfare = model.activity_hub.welfare.as_ref();
    let afk = model.assistant.tasks.afk.as_ref();
    let tasks = super::tasks::project(model, world, placements);
    let cards = cards(welfare, afk, tasks.as_ref(), world, placements);
    let pages = cards.len().div_ceil(CARDS_PER_PAGE).max(1);
    let calendar = welfare.map_or_else(WeekCalendar::default, |w| {
        let (weekday, minute) = match model.activity_hub.clock_override {
            Some((hour, minute, sunday)) => (if sunday { 7 } else { 1 }, u16::from(hour) * 60 + u16::from(minute)),
            None => (w.calendar_weekday, w.calendar_minute),
        };
        week_calendar(&w.calendar, weekday, minute, state.calendar_day)
    });
    let topics = topics();
    let capture = &world.daily_offers;
    let notice = if !capture.notice.is_empty() {
        capture.notice.clone()
    } else {
        model.activity_hub.notice.clone()
    };
    DailyPanelView {
        // Before the first status the chosen tab waits for it.
        tab: if state.tab.needs_tasks() && afk.is_some() && tasks.is_none() {
            DailyTab::Today
        } else {
            state.tab
        },
        tabs: DailyTab::ALL
            .into_iter()
            .filter(|tab| tasks.is_some() || afk.is_none() || !tab.needs_tasks())
            .collect(),
        tasks,
        loaded: welfare.is_some(),
        summary: summary(welfare, &cards),
        page: usize::from(state.page).min(pages - 1),
        pages,
        cards,
        busy: matches!(
            capture.pending,
            Pending::Accept(_) | Pending::AcceptAll | Pending::Result { .. }
        ),
        notice,
        calendar,
        topic: usize::from(state.topic).min(topics.len().saturating_sub(1)),
        topics,
    }
}
