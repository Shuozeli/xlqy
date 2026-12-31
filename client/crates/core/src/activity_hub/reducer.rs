//! Reducer for the standalone modern Activity Hub and minimap shortcuts.

use crate::activity_shortcuts::ActivityShortcut;
use crate::daily_panel::{DailyEvent, DailyTab};
use crate::afk::{AfkAction, AfkRequest};
use crate::event::ServerAction;
use crate::model::{UiModel, WindowId};
use crate::welfare::WelfareAction;

use super::{ActivityHubEvent, ActivityTab};

/// Trial ids of the 试炼副本 cards [灵兽谷, 御风台] (`pet_mount::Trial::id`),
/// used until the server's trial list arrives.
const TRIAL_IDS: [&str; 2] = ["beast_valley", "wind_terrace"];

fn raise_window(model: &mut UiModel, id: WindowId) {
    model.z_order.retain(|existing| *existing != id);
    if model.is_open(id) {
        model.z_order.push(id);
    }
}

/// Clicking any of the six minimap-adjacent shortcuts opens the standalone
/// modern Activity Hub on the matching tab and refreshes welfare + AFK status.
pub fn open_shortcut(model: &mut UiModel, shortcut: ActivityShortcut) -> Vec<ServerAction> {
    model.hud_popup = None;
    model.item_menu = None;
    let tab = ActivityTab::from_shortcut(shortcut);
    let already_open = model.is_open(WindowId::ActivityHub);
    if already_open && model.activity_hub.active_tab == tab && shortcut != ActivityShortcut::Main {
        model.win_mut(WindowId::ActivityHub).set_open(false);
        raise_window(model, WindowId::ActivityHub);
        return Vec::new();
    }
    model.activity_hub.active_tab = tab;
    model.win_mut(WindowId::ActivityHub).set_open(true);
    raise_window(model, WindowId::ActivityHub);
    vec![
        ServerAction::Welfare(WelfareAction::Status),
        ServerAction::Afk(AfkRequest::new(AfkAction::Status)),
    ]
}

/// Reduce one semantic event from the Activity Hub or floating Daily Tracker.
pub fn reduce_event(model: &mut UiModel, event: ActivityHubEvent) -> Vec<ServerAction> {
    match event {
        ActivityHubEvent::SelectTab(tab) => {
            model.activity_hub.active_tab = tab;
            model.activity_hub.special_hall_open = false;
            if !model.is_open(WindowId::ActivityHub) {
                model.win_mut(WindowId::ActivityHub).set_open(true);
                raise_window(model, WindowId::ActivityHub);
            }
            vec![
                ServerAction::Welfare(WelfareAction::Status),
                ServerAction::Afk(AfkRequest::new(AfkAction::Status)),
            ]
        }
        ActivityHubEvent::Close => {
            model.activity_hub.special_hall_open = false;
            model.win_mut(WindowId::ActivityHub).set_open(false);
            raise_window(model, WindowId::ActivityHub);
            Vec::new()
        }
        ActivityHubEvent::ToggleTracker => {
            model.activity_hub.tracker_expanded = !model.activity_hub.tracker_expanded;
            Vec::new()
        }
        ActivityHubEvent::WelfareStatus(status) => {
            if !status.message.is_empty() {
                model.activity_hub.notice = status.message.clone();
            }
            model.activity_hub.welfare = Some(*status);
            Vec::new()
        }
        ActivityHubEvent::ClaimChest(tier) => {
            vec![ServerAction::Welfare(WelfareAction::ClaimChest(tier))]
        }
        ActivityHubEvent::SignIn => vec![ServerAction::Welfare(WelfareAction::SignIn)],
        ActivityHubEvent::ClaimWeekly(tier) => {
            vec![ServerAction::Welfare(WelfareAction::ClaimWeekly(tier))]
        }
        ActivityHubEvent::ClaimSeasonAll => {
            vec![ServerAction::Welfare(WelfareAction::ClaimSeason(0))]
        }
        ActivityHubEvent::ClaimAchievement(id) => {
            vec![ServerAction::Welfare(WelfareAction::ClaimAchievement(id))]
        }
        ActivityHubEvent::ToggleOffline => {
            let enabled = model
                .assistant
                .tasks
                .afk
                .as_ref()
                .is_some_and(|afk| afk.offline_enabled);
            vec![ServerAction::Afk(AfkRequest::offline(!enabled))]
        }
        ActivityHubEvent::AbandonActivity { task_id, revision } => {
            // 重置 of the 任务 window asks first, wherever the quest is listed.
            model.modal_draft.clear();
            model.modal = Some(crate::Modal::Confirm {
                owner: crate::ModalOwner::Shared,
                msg: crate::tr!("确定重置该任务吗？").into(),
                on_ok: ServerAction::act("abandon_task", &task_id, revision),
            });
            Vec::new()
        }
        ActivityHubEvent::ChooseDailyTasks => {
            crate::daily_panel::reduce_event(model, DailyEvent::Open(DailyTab::Tasks))
        }
        // Accepting answers the 活动大使 page, which needs the world
        // (`reduce::dispatch`).
        ActivityHubEvent::AcceptActivityOffer(_) => Vec::new(),
        ActivityHubEvent::ToggleSpecialHall => {
            model.activity_hub.special_hall_open = !model.activity_hub.special_hall_open;
            Vec::new()
        }
        ActivityHubEvent::OpenAmbassadorPage(page) => {
            vec![ServerAction::Welfare(WelfareAction::OpenAmbassador(page))]
        }
        ActivityHubEvent::EnterTrial(trial_index) => {
            let id = model
                .activity_hub
                .welfare
                .as_ref()
                .and_then(|welfare| welfare.trials.get(trial_index))
                .map(|trial| trial.id.clone())
                .or_else(|| TRIAL_IDS.get(trial_index).map(|id| (*id).to_owned()));
            let difficulty = model
                .activity_hub
                .trial_difficulty
                .get(trial_index)
                .copied()
                .unwrap_or(0);
            match id {
                Some(id) => vec![ServerAction::Welfare(WelfareAction::OpenAmbassador(
                    format!("trial:{id}:{difficulty}"),
                ))],
                None => Vec::new(),
            }
        }
        ActivityHubEvent::SelectTrialDifficulty {
            trial_index,
            difficulty,
        } => {
            if let Some(slot) = model.activity_hub.trial_difficulty.get_mut(trial_index) {
                *slot = difficulty.min(2);
            }
            Vec::new()
        }
        ActivityHubEvent::SelectGuideEntry(entry) => {
            let last = super::guide_entries().len().saturating_sub(1);
            model.activity_hub.guide_entry = entry.min(u8::try_from(last).unwrap_or(u8::MAX));
            model.activity_hub.guide_page = 0;
            Vec::new()
        }
        ActivityHubEvent::SelectGuidePage(page) => {
            model.activity_hub.guide_page = page;
            Vec::new()
        }
    }
}
