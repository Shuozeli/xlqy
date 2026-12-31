//! Daily tasks, activities and rewards.

use super::{Context, MobileCmd};
use crate::ui;

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let world = context.world;
    let model = &mut *context.model;
    let grid = context.grid;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "activity_open" => {
            ui_events.push(xlqy_core::daily_panel::shortcut_event(
                xlqy_core::activity_shortcuts::ActivityShortcut::Main,
            ));
        }
        "activity_close" => {
            ui_events.push(ui::UiEvent::DailyPanel(
                xlqy_core::daily_panel::DailyEvent::Close,
            ));
        }
        "activity_tab" => {
            ui_events.extend(crate::daily_projection::select_tab(model, &cmd.arg));
        }
        // 每日日常: a card's button by card id.
        "daily_card" => {
            if let Some(event) =
                crate::daily_projection::card_event(model, world, &grid.npc_placements, &cmd.arg)
            {
                ui_events.push(ui::UiEvent::DailyPanel(event));
            }
        }
        "daily_accept_all" => {
            ui_events.push(ui::UiEvent::DailyPanel(
                xlqy_core::daily_panel::DailyEvent::AcceptAll,
            ));
        }
        // 每日任务 / 收购: `arg` the button, `a` the row, `b` the reward.
        "daily_task" => {
            if let (Ok(row), Ok(option)) = (u8::try_from(cmd.a), u8::try_from(cmd.b)) {
                if let Some(event) = crate::daily_projection::task_event(
                    model,
                    world,
                    &grid.npc_placements,
                    &cmd.arg,
                    row,
                    option,
                ) {
                    ui_events.push(ui::UiEvent::DailyPanel(event));
                }
            }
        }
        "daily_day" => {
            if let Ok(day) = u8::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::DailyPanel(
                    xlqy_core::daily_panel::DailyEvent::SelectDay(day),
                ));
            }
        }
        "activity_ambassador" => {
            if !cmd.arg.trim().is_empty() {
                ui_events.push(ui::UiEvent::ActivityHub(
                    xlqy_core::activity_hub::ActivityHubEvent::OpenAmbassadorPage(
                        cmd.arg.trim().to_string(),
                    ),
                ));
            }
        }
        "activity_abandon" => {
            if !cmd.arg.trim().is_empty() {
                let rev = u64::try_from(cmd.a.max(0)).unwrap_or(0);
                ui_events.push(ui::UiEvent::ActivityHub(
                    xlqy_core::activity_hub::ActivityHubEvent::AbandonActivity {
                        task_id: cmd.arg.trim().to_string(),
                        revision: rev,
                    },
                ));
            }
        }
        "activity_toggle_offline" => {
            ui_events.push(ui::UiEvent::ActivityHub(
                xlqy_core::activity_hub::ActivityHubEvent::ToggleOffline,
            ));
        }
        "activity_season_claim_all" => {
            ui_events.push(ui::UiEvent::ActivityHub(
                xlqy_core::activity_hub::ActivityHubEvent::ClaimSeasonAll,
            ));
        }
        "activity_achievement_claim" => {
            if !cmd.arg.trim().is_empty() {
                ui_events.push(ui::UiEvent::ActivityHub(
                    xlqy_core::activity_hub::ActivityHubEvent::ClaimAchievement(
                        cmd.arg.trim().to_string(),
                    ),
                ));
            }
        }
        "activity_trial_diff" => {
            let trial_index = usize::try_from(cmd.a.max(0)).unwrap_or(0).min(1);
            let difficulty = u8::try_from(cmd.b.clamp(0, 2)).unwrap_or(0);
            ui_events.push(ui::UiEvent::ActivityHub(
                xlqy_core::activity_hub::ActivityHubEvent::SelectTrialDifficulty {
                    trial_index,
                    difficulty,
                },
            ));
        }
        "activity_trial_enter" => {
            let trial_index = usize::try_from(cmd.a.max(0)).unwrap_or(0).min(1);
            ui_events.push(ui::UiEvent::ActivityHub(
                xlqy_core::activity_hub::ActivityHubEvent::EnterTrial(trial_index),
            ));
        }
        "activity_guide_select" => {
            let entry = u8::try_from(cmd.a.max(0)).unwrap_or(0);
            ui_events.push(ui::UiEvent::ActivityHub(
                xlqy_core::activity_hub::ActivityHubEvent::SelectGuideEntry(entry),
            ));
        }
        "welfare_signin" => {
            if let Ok(c) = xlqy_app::ClientCommand::try_from(ui::ServerAction::Welfare(
                xlqy_core::welfare::WelfareAction::SignIn,
            )) {
                actions.push_typed(c);
            }
        }
        "welfare_chest" => {
            if let Ok(tier) = u8::try_from(cmd.a) {
                if let Ok(c) = xlqy_app::ClientCommand::try_from(ui::ServerAction::Welfare(
                    xlqy_core::welfare::WelfareAction::ClaimChest(tier),
                )) {
                    actions.push_typed(c);
                }
            }
        }
        "welfare_weekly_chest" => {
            if let Ok(tier) = u8::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::ActivityHub(
                    xlqy_core::activity_hub::ActivityHubEvent::ClaimWeekly(tier),
                ));
            }
        }
        _ => return Some(cmd),
    }
    None
}
