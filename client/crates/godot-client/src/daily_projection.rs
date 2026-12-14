//! 每日日常 for the phone: the desktop panel's view (`xlqy_core::daily_panel`)
//! as JSON, and the phone's button commands as that panel's events. Rules and
//! texts stay in the shared crate.

use std::hash::{Hash, Hasher};

use serde_json::{json, Value};
use xlqy_core::activity_hub::ActivityTab;
use xlqy_core::daily_panel::{
    self, CardAction, DailyEvent, DailyPanelView, DailyTab, SlotStatus, TaskCommand, TaskState,
};
use xlqy_core::MapNpcPlacement;

use crate::ui;

/// The tab of the 仙途活动 sheet a panel tab stands for.
fn sheet_tab(tab: DailyTab) -> &'static str {
    match tab {
        DailyTab::Today => "daily",
        DailyTab::Tasks => "tasks",
        DailyTab::Purchase => "purchase",
        DailyTab::Calendar => "calendar",
        DailyTab::Explain => "guide",
    }
}

fn panel_tab(id: &str) -> Option<DailyTab> {
    match id {
        "daily" => Some(DailyTab::Today),
        "tasks" => Some(DailyTab::Tasks),
        "purchase" => Some(DailyTab::Purchase),
        "calendar" => Some(DailyTab::Calendar),
        _ => None,
    }
}

/// The sheet holds the panel's tabs and the 活动中心 ones; the panel is the
/// page shown while its window is open.
pub(crate) fn active_tab(model: &ui::UiModel) -> &'static str {
    if model.is_open(ui::WindowId::DailyPanel) {
        sheet_tab(model.daily_panel.tab)
    } else {
        model.activity_hub.active_tab.id()
    }
}

/// Events of a tap on sheet tab `id`.
pub(crate) fn select_tab(model: &ui::UiModel, id: &str) -> Vec<ui::UiEvent> {
    use xlqy_core::activity_hub::ActivityHubEvent;
    let open = model.is_open(ui::WindowId::DailyPanel);
    if let Some(tab) = panel_tab(id) {
        let event = if open {
            DailyEvent::SelectTab(tab)
        } else {
            DailyEvent::Open(tab)
        };
        return vec![ui::UiEvent::DailyPanel(event)];
    }
    let tab = match id {
        "welfare" => ActivityTab::Welfare,
        "weekly" => ActivityTab::Weekly,
        "dungeon" => ActivityTab::Dungeon,
        "guide" => ActivityTab::Guide,
        _ => return Vec::new(),
    };
    vec![
        ui::UiEvent::DailyPanel(DailyEvent::Close),
        ui::UiEvent::ActivityHub(ActivityHubEvent::SelectTab(tab)),
    ]
}

fn action_kind(action: &CardAction) -> &'static str {
    match action {
        CardAction::FindNpc { .. } => "walk",
        CardAction::Travel(_) => "travel",
        CardAction::Ambassador(_) => "ambassador",
        _ => "stay",
    }
}

/// Whether the sheet must close for `action` to be seen.
fn leaves_sheet(action: &CardAction) -> bool {
    matches!(action_kind(action), "walk" | "ambassador")
}

pub(crate) fn hash_view<H: Hasher>(model: &ui::UiModel, world: &ui::WorldSnapshot, h: &mut H) {
    model.is_open(ui::WindowId::DailyPanel).hash(h);
    world.char.map.hash(h);
    world.daily_offers.notice.hash(h);
    format!("{:?}", world.daily_offers.pending).hash(h);
    world.daily_offers.offers.len().hash(h);
    for item in &world.bag {
        item.name.hash(h);
        item.qty.hash(h);
        item.bound.hash(h);
    }
}

pub(crate) fn project(
    model: &ui::UiModel,
    world: &ui::WorldSnapshot,
    placements: &[MapNpcPlacement],
) -> Value {
    let view = daily_panel::project(model, world, placements);
    json!({
        "tabs": view.tabs.iter().map(|tab| sheet_tab(*tab)).collect::<Vec<_>>(),
        "loaded": view.loaded,
        "busy": view.busy,
        "notice": view.notice,
        "claimable": view.summary.claimable,
        "acceptable": view.summary.acceptable,
        "done": view.summary.done,
        "total": view.summary.total,
        "cards": cards(&view),
        "tasks": view.tasks.as_ref().map(tasks),
        "week": week(&view.calendar),
        "topics": view.topics.iter().map(|topic| json!({
            "title": topic.title,
            "lead": topic.lead,
            "lines": topic.lines,
        })).collect::<Vec<_>>(),
    })
}

fn cards(view: &DailyPanelView) -> Vec<Value> {
    view.cards
        .iter()
        .map(|card| {
            json!({
                "id": card.id,
                "title": card.title,
                "detail": card.detail,
                "reward": card.reward,
                "progress": card.progress,
                "required": card.required,
                "status": format!("{:?}", card.status).to_lowercase(),
                "statusLabel": card.status_label(),
                "button": card.action_label(),
                "leaves": card.action.as_ref().is_some_and(leaves_sheet),
            })
        })
        .collect()
}

fn tasks(tasks: &daily_panel::DailyTasksView) -> Value {
    json!({
        "picked": tasks.picked,
        "picks": tasks.picks,
        "done": tasks.done,
        "points": tasks.points,
        "reward": tasks.reward,
        "pending": tasks.pending,
        "notice": tasks.notice,
        "options": tasks.options.iter().map(|option| json!({
            "index": option.index,
            "deliver": option.deliver,
            "tag": option.tag,
            "title": option.title,
            "place": option.place,
            "progress": option.progress,
            "required": option.required,
            "state": match option.state {
                TaskState::Open => "open",
                TaskState::Closed => "closed",
                TaskState::Chosen => "chosen",
                TaskState::Done => "done",
            },
            "ready": option.ready(),
            "go": option.go.as_ref().map(action_kind),
        })).collect::<Vec<_>>(),
        "rewards": tasks.rewards.iter().map(|pick| json!({
            "deliver": pick.deliver,
            "count": pick.count,
            "choices": pick.choices,
        })).collect::<Vec<_>>(),
        "purchasesLeft": tasks.purchases_left,
        "purchases": tasks.purchases.iter().map(|row| json!({
            "index": row.index,
            "tag": row.tag,
            "rank": row.rank,
            "material": row.material,
            "place": row.place,
            "have": row.have,
            "count": row.count,
            "reward": row.reward,
            "petReward": row.pet_reward,
        })).collect::<Vec<_>>(),
    })
}

fn week(calendar: &daily_panel::WeekCalendar) -> Value {
    json!({
        "loaded": calendar.loaded,
        "banner": calendar.banner,
        "days": calendar.days.iter().map(|day| json!({
            "weekday": day.weekday,
            "label": day.label,
            "events": day.events,
            "today": day.today,
            "selected": day.selected,
        })).collect::<Vec<_>>(),
        "slots": calendar.slots.iter().map(|slot| json!({
            "hours": slot.hours,
            "names": slot.names,
            "places": slot.places,
            "weekly": slot.weekly,
            "status": match slot.status {
                SlotStatus::Running => "running",
                SlotStatus::Next => "next",
                SlotStatus::Later => "later",
                SlotStatus::Ended => "ended",
                SlotStatus::OtherDay => "other",
            },
            "statusLabel": slot.status.label(),
        })).collect::<Vec<_>>(),
    })
}

/// The button of card `id`, resolved against the state of now.
pub(crate) fn card_event(
    model: &ui::UiModel,
    world: &ui::WorldSnapshot,
    placements: &[MapNpcPlacement],
    id: &str,
) -> Option<DailyEvent> {
    let view = daily_panel::project(model, world, placements);
    let card = view.cards.into_iter().find(|card| card.id == id)?;
    card.action_label()?;
    Some(DailyEvent::Act(card.action?))
}

/// A 每日任务 / 收购 button: `verb` with the row `index` and reward `option`.
pub(crate) fn task_event(
    model: &ui::UiModel,
    world: &ui::WorldSnapshot,
    placements: &[MapNpcPlacement],
    verb: &str,
    index: u8,
    option: u8,
) -> Option<DailyEvent> {
    let command = match verb {
        "choose" => TaskCommand::Choose(index),
        "drop" => TaskCommand::Drop(index),
        "deliver" => TaskCommand::Deliver(index),
        "pick_kill" => TaskCommand::Pick {
            deliver: false,
            option,
        },
        "pick_deliver" => TaskCommand::Pick {
            deliver: true,
            option,
        },
        "sell" => TaskCommand::Sell { index, pet: false },
        "sell_pet" => TaskCommand::Sell { index, pet: true },
        "go" => {
            let tasks = daily_panel::project(model, world, placements).tasks?;
            let option = tasks
                .options
                .into_iter()
                .find(|option| option.index == index)?;
            return option.go.map(DailyEvent::Act);
        }
        _ => return None,
    };
    Some(DailyEvent::Task(command))
}

#[cfg(test)]
#[path = "daily_projection_tests.rs"]
mod tests;
