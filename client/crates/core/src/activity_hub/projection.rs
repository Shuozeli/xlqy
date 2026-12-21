//! Declarative projections for minimap shortcut badges, floating daily tracker,
//! and the standalone modern Activity Hub window.

use crate::activity_shortcuts::ActivityShortcut;
use crate::afk::{AfkStatus, COMMISSION_GATHER};
use crate::model::{UiModel, WindowId};
use crate::welfare::WelfareStatus;
use crate::world::WorldSnapshot;

use super::schedule::{calendar_entries, CalendarEntry, CalendarStatus};
use super::ActivityTab;

/// Live badge counts and progress ring state for the 6 minimap shortcut buttons.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActivityHubBadges {
    pub daily_points: u16,
    pub daily_points_cap: u16,
    pub claimable_daily_chests: u8,
    pub unaccepted_commissions: u8,
    pub unsigned_today: bool,
    pub claimable_weekly_chests: u8,
    pub claimable_season_levels: u8,
    pub open_dungeon_tasks: u8,
    pub running_calendar_events: u8,
    pub hub_open: bool,
    pub active_tab: ActivityTab,
}

impl ActivityHubBadges {
    pub fn count_for(&self, shortcut: ActivityShortcut) -> u8 {
        match shortcut {
            ActivityShortcut::Main => self
                .claimable_daily_chests
                .saturating_add(self.unaccepted_commissions)
                .saturating_add(u8::from(self.unsigned_today))
                .saturating_add(self.claimable_weekly_chests),
            ActivityShortcut::Daily => self
                .unaccepted_commissions
                .saturating_add(self.claimable_daily_chests),
            ActivityShortcut::Welfare => {
                self.claimable_daily_chests.saturating_add(u8::from(self.unsigned_today))
            }
            ActivityShortcut::Weekly => self
                .claimable_weekly_chests
                .saturating_add(u8::from(self.claimable_season_levels > 0)),
            ActivityShortcut::Dungeon => self.open_dungeon_tasks,
            ActivityShortcut::Calendar => self.running_calendar_events,
        }
    }

    pub fn points_ratio(&self) -> f32 {
        if self.daily_points_cap == 0 {
            return 0.0;
        }
        (f32::from(self.daily_points) / f32::from(self.daily_points_cap)).clamp(0.0, 1.0)
    }
}

/// One daily commission row displayed in the Daily tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommissionRow {
    pub index: usize,
    pub is_gather: bool,
    pub target: String,
    pub map: String,
    pub progress: u16,
    pub required: u16,
    pub accepted: bool,
    pub completed: bool,
    pub reward: String,
}

/// One custom `activity: true` task row from `S2cTaskSnapshot` (kept out of
/// the normal Task window).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityQuestRow {
    pub id: String,
    pub revision: u64,
    pub title: String,
    pub status: String,
    pub completed: bool,
    pub location: String,
    pub reward_text: String,
    pub progress: u32,
    pub required: u32,
}

/// One compact entry inside the floating standalone Daily Mini-Tracker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackerRow {
    pub kind_tag: &'static str,
    pub title: String,
    pub location: String,
    pub progress: u32,
    pub required: u32,
    pub completed: bool,
}

/// View model of the floating Daily Mini-Tracker anchored under the minimap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyTrackerView {
    pub expanded: bool,
    pub points: u16,
    pub points_cap: u16,
    pub claimable_chests: u8,
    pub unaccepted_commissions: u8,
    pub rows: Vec<TrackerRow>,
}

/// One declared special activity offer shown in the glass 「专项任务大厅」.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecialOfferRow {
    pub key: &'static str,
    pub title: &'static str,
    pub period_tag: &'static str,
    pub goal: &'static str,
    pub reward: &'static str,
    pub accepted: bool,
    pub completed: bool,
    pub progress: u32,
    pub required: u32,
    pub task_id: String,
    pub revision: u64,
}

/// Complete declarative view of the standalone modern Activity Hub window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityHubView {
    pub active_tab: ActivityTab,
    pub notice: String,
    pub welfare: WelfareStatus,
    pub afk: AfkStatus,
    pub commissions: Vec<CommissionRow>,
    pub activity_quests: Vec<ActivityQuestRow>,
    pub special_offers: Vec<SpecialOfferRow>,
    pub special_hall_open: bool,
    pub trial_difficulty: [u8; 2],
    /// Selected 玩法介绍 entry, clamped to the guide list.
    pub guide_entry: usize,
    /// Requested page of that entry (clamped by the draw to its page count).
    pub guide_page: usize,
    pub calendar: Vec<CalendarEntry>,
    pub badges: ActivityHubBadges,
}

/// The server's 活动日历 at the server clock of the last status (or the
/// preview/test clock override). Empty until the first status arrives.
fn current_calendar(model: &UiModel) -> Vec<CalendarEntry> {
    let Some(welfare) = model.activity_hub.welfare.as_ref() else {
        return Vec::new();
    };
    let (weekday, minute) = match model.activity_hub.clock_override {
        Some((hour, minute, sunday)) => (
            if sunday { 7 } else { 1 },
            u16::from(hour) * 60 + u16::from(minute),
        ),
        None => (welfare.calendar_weekday, welfare.calendar_minute),
    };
    calendar_entries(&welfare.calendar, weekday, minute)
}

fn is_quest_completed(q: &crate::world::Quest) -> bool {
    (!q.objectives.is_empty() && q.objectives.iter().all(|o| o.complete))
        || q.status == crate::tr!("已完成")
        || q.status.eq_ignore_ascii_case("completed")
}

/// Compute live HUD shortcut badges from the current `UiModel` + `WorldSnapshot`.
pub fn badges(model: &UiModel, world: &WorldSnapshot) -> ActivityHubBadges {
    let welfare = model.activity_hub.welfare.as_ref();
    let afk = model.assistant.tasks.afk.as_ref();
    let claimable_daily_chests = welfare.map_or(0, |w| {
        w.chests.iter().filter(|c| c.claimable && !c.claimed).count() as u8
    });
    let unaccepted_commissions = afk.map_or(0, |a| {
        a.commissions
            .iter()
            .filter(|c| !c.accepted && !c.completed)
            .count() as u8
    });
    let unsigned_today = welfare.is_some_and(|w| !w.signed_today);
    let claimable_weekly_chests = welfare.map_or(0, |w| {
        w.weekly_chests
            .iter()
            .filter(|c| c.claimable && !c.claimed)
            .count() as u8
    });
    let claimable_season_levels = welfare.map_or(0, |w| {
        w.season_levels
            .iter()
            .filter(|l| l.claimable && !l.claimed)
            .count() as u8
    });
    let open_dungeon_tasks = world
        .quests
        .iter()
        .filter(|q| q.activity && !is_quest_completed(q))
        .count() as u8;
    let running_calendar_events = current_calendar(model)
        .iter()
        .filter(|e| e.status == CalendarStatus::Running)
        .count() as u8;

    ActivityHubBadges {
        daily_points: welfare.map_or(0, |w| w.points),
        daily_points_cap: welfare.map_or(100, |w| w.points_cap.max(1)),
        claimable_daily_chests,
        unaccepted_commissions,
        unsigned_today,
        claimable_weekly_chests,
        claimable_season_levels,
        open_dungeon_tasks,
        running_calendar_events,
        hub_open: model.is_open(WindowId::ActivityHub),
        active_tab: model.activity_hub.active_tab,
    }
}

fn project_activity_quests(world: &WorldSnapshot) -> Vec<ActivityQuestRow> {
    world
        .quests
        .iter()
        .filter(|q| q.activity)
        .map(|q| {
            let (progress, required) = q.objectives.first().map_or((0, 1), |o| {
                (o.progress.max(0) as u32, o.required.max(1) as u32)
            });
            let completed = is_quest_completed(q) || progress >= required;
            ActivityQuestRow {
                id: q.id.clone(),
                revision: q.revision,
                title: q.title.clone(),
                status: q.status.clone(),
                completed,
                location: q.location.clone(),
                reward_text: q.reward_text.clone(),
                progress,
                required,
            }
        })
        .collect()
}

/// Project the floating standalone Daily Mini-Tracker (zero normal quests).
pub fn project_tracker(model: &UiModel, world: &WorldSnapshot) -> DailyTrackerView {
    let b = badges(model, world);
    let afk = model.assistant.tasks.afk.as_ref();
    let mut rows = Vec::new();
    if let Some(afk) = afk {
        for c in afk.commissions.iter().filter(|c| c.accepted) {
            rows.push(TrackerRow {
                kind_tag: crate::tr!("委托"),
                title: c.target.clone(),
                location: c.map.clone(),
                progress: u32::from(c.progress),
                required: u32::from(c.required.max(1)),
                completed: c.completed,
            });
        }
    }
    for q in project_activity_quests(world) {
        if q.id.starts_with("activity:commission/") {
            continue;
        }
        rows.push(TrackerRow {
            kind_tag: crate::tr!("活动"),
            title: q.title,
            location: q.location,
            progress: q.progress,
            required: q.required,
            completed: q.completed,
        });
    }
    DailyTrackerView {
        expanded: model.activity_hub.tracker_expanded,
        points: b.daily_points,
        points_cap: b.daily_points_cap,
        claimable_chests: b.claimable_daily_chests,
        unaccepted_commissions: b.unaccepted_commissions,
        rows,
    }
}

/// Project the standalone modern Activity Hub window.
pub fn project_hub(model: &UiModel, world: &WorldSnapshot) -> ActivityHubView {
    let welfare = model.activity_hub.welfare.clone().unwrap_or(WelfareStatus {
        points_cap: 100,
        week_item_gold_cap: 500,
        account_claimers_max: 2,
        ..WelfareStatus::default()
    });
    let afk = model
        .assistant
        .tasks
        .afk
        .clone()
        .unwrap_or(AfkStatus {
            cycle_max: 10,
            ..AfkStatus::default()
        });
    let commissions = afk
        .commissions
        .iter()
        .enumerate()
        .map(|(index, c)| CommissionRow {
            index,
            is_gather: c.kind == COMMISSION_GATHER,
            target: c.target.clone(),
            map: c.map.clone(),
            progress: c.progress,
            required: c.required.max(1),
            accepted: c.accepted,
            completed: c.completed,
            reward: c.reward.clone(),
        })
        .collect();

    let activity_quests = project_activity_quests(world);
    let special_offers = project_special_offers(&activity_quests);

    ActivityHubView {
        active_tab: model.activity_hub.active_tab,
        notice: model.activity_hub.notice.clone(),
        welfare,
        afk,
        commissions,
        activity_quests,
        special_offers,
        special_hall_open: model.activity_hub.special_hall_open,
        trial_difficulty: model.activity_hub.trial_difficulty,
        guide_entry: usize::from(model.activity_hub.guide_entry)
            .min(super::guide_entries().len().saturating_sub(1)),
        guide_page: usize::from(model.activity_hub.guide_page),
        calendar: current_calendar(model),
        badges: badges(model, world),
    }
}

fn project_special_offers(active: &[ActivityQuestRow]) -> Vec<SpecialOfferRow> {
    let defs: [(&'static str, &'static str, &'static str, &'static str, &'static str, u32); 4] = [
        (
            "daily/tower",
            crate::tr!("每日通天塔"),
            crate::tr!("每日"),
            crate::tr!("通关通天塔 1 层"),
            crate::tr!("属性宝石×1 · 钱1万 · 元神30"),
            1,
        ),
        (
            "daily/beast_valley",
            crate::tr!("每日灵兽谷"),
            crate::tr!("每日"),
            crate::tr!("通关灵兽谷 1 次"),
            crate::tr!("属性宝石×1 · 钱1万 · 元神30"),
            1,
        ),
        (
            "daily/wind_terrace",
            crate::tr!("每日御风台"),
            crate::tr!("每日"),
            crate::tr!("通关御风台 1 次"),
            crate::tr!("属性宝石×1 · 钱1万 · 元神30"),
            1,
        ),
        (
            "weekly/active",
            crate::tr!("每周活跃"),
            crate::tr!("每周"),
            crate::tr!("本周活跃度达到 300 点"),
            crate::tr!("钱3万 · 元神100"),
            300,
        ),
    ];
    defs.into_iter()
        .map(|(key, title, period_tag, goal, reward, default_req)| {
            let full_id = format!("activity:{key}");
            if let Some(q) = active.iter().find(|q| q.id == full_id) {
                SpecialOfferRow {
                    key,
                    title,
                    period_tag,
                    goal,
                    reward,
                    accepted: true,
                    completed: q.completed,
                    progress: q.progress,
                    required: q.required,
                    task_id: q.id.clone(),
                    revision: q.revision,
                }
            } else {
                SpecialOfferRow {
                    key,
                    title,
                    period_tag,
                    goal,
                    reward,
                    accepted: false,
                    completed: false,
                    progress: 0,
                    required: default_req,
                    task_id: full_id,
                    revision: 0,
                }
            }
        })
        .collect()
}
