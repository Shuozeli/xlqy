//! The assistant window.

use super::{Context, MobileCmd};
use crate::{
    assistant_commands::{self, Shown},
    ui,
};

/// The settings are on their way to or from the server.
pub(super) fn assistant_saving() -> bool {
    let view = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
    view.config_editor.saving || view.config_editor.syncing
}

pub(super) fn assistant_conflict() -> bool {
    crate::runtime::inbox::ASSISTANT_SERVER_VIEW
        .lock()
        .unwrap()
        .config_editor
        .conflict
}

pub(super) fn assistant_shown_running() -> bool {
    crate::runtime::inbox::ASSISTANT_SERVER_VIEW
        .lock()
        .unwrap()
        .shown_running()
}

pub fn assistant_dirty() -> bool {
    crate::runtime::inbox::ASSISTANT_SERVER_VIEW
        .lock()
        .unwrap()
        .config_editor
        .dirty
}

/// Why 挂机 can neither start nor stop now, for a tap on the HUD button.
pub(super) fn assistant_blocked() -> Option<String> {
    let status = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
    let run = crate::assistant_projection::run_control(&status);
    let under_way = status.asked.doing();
    (!run.enabled).then(|| {
        if under_way.is_empty() {
            run.reason
        } else {
            under_way.into()
        }
    })
}

/// The shared window takes commands only while it is open, and 应用设置 closes
/// it. Its own opening would fetch the settings again and throw changes away;
/// the phone does that once, when the sheet opens.
pub(super) fn open_assistant(model: &mut ui::UiModel) {
    model
        .windows
        .entry(ui::WindowId::Assistant)
        .or_default()
        .open = true;
}

/// 应用设置: the source window only accepts commands while it is open.
pub(super) fn push_assistant_apply(model: &mut ui::UiModel, ui_events: &mut Vec<ui::UiEvent>) {
    open_assistant(model);
    ui_events.push(ui::UiEvent::AssistantWindow(
        xlqy_core::assistant::window::WindowEvent::Command(
            xlqy_core::assistant::window::WindowCommand::Apply,
        ),
    ));
}

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let state = &mut *context.state;
    let world = context.world;
    let model = &mut *context.model;
    let ui_events = &mut *context.ui_events;
    let apply_queued = &mut *context.apply_queued;
    match cmd.verb.as_str() {
        "assistant_run" => {
            if cmd.a != 0 && (*apply_queued || assistant_saving()) {
                state.pending_run_after_save = Some(true);
            } else {
                state.pending_run_after_save = None;
                open_assistant(model);
                ui_events.push(ui::UiEvent::AssistantWindow(
                    xlqy_core::assistant::window::WindowEvent::Command(
                        xlqy_core::assistant::window::WindowCommand::Run(cmd.a != 0),
                    ),
                ));
            }
        }
        "assistant_open" => {
            // The panel never opens the source window, whose opening
            // collects the carried medicines for the 药名 lists.
            xlqy_core::assistant::medicine::append_item_choices(
                &mut model.assistant.medicine_choices,
                &world.quick_items,
                &world.bag,
                &world.item_defs,
            );
        }
        "assistant_set" => {
            let saving = *apply_queued || assistant_saving();
            if !state.assistant_held.hold_if_saving(&cmd, saving) {
                let shown = Shown {
                    show_life: xlqy_core::assistant::project_assistant(&model.assistant).show_life,
                };
                if let Some(events) = assistant_commands::set_event(&cmd.arg, cmd.a, &shown) {
                    if !events.is_empty() {
                        // 生命显示 drafts live in the source window.
                        open_assistant(model);
                        ui_events.extend(events);
                    }
                }
            }
        }
        "assistant_learn" => {
            use xlqy_core::assistant::basic::LearningDiscipline;
            let disc = match cmd.a {
                0 => Some(LearningDiscipline::Buddhist),
                1 => Some(LearningDiscipline::Confucian),
                2 => Some(LearningDiscipline::Taoist),
                3 => Some(LearningDiscipline::Life),
                _ => None,
            };
            if let Some(d) = disc {
                ui_events.push(ui::UiEvent::AssistantLearning(d));
            }
        }
        "assistant_file" => {
            state.assistant_held.clear();
            use xlqy_core::assistant::window::{WindowCommand, WindowEvent};
            let wc = match cmd.arg.as_str() {
                "import" => Some(WindowCommand::ImportFile),
                "export" => Some(WindowCommand::ExportFile),
                "reload" => Some(WindowCommand::Reload),
                _ => None,
            };
            if let Some(w) = wc {
                open_assistant(model);
                ui_events.push(ui::UiEvent::AssistantWindow(WindowEvent::Command(w)));
            }
        }
        "assistant_exchange_select" => {
            use xlqy_core::assistant::basic::ExchangeKind;
            let kind = match cmd.a {
                1 => ExchangeKind::DemonSoul,
                2 => ExchangeKind::TrialStone,
                _ => ExchangeKind::ImmortalDew,
            };
            ui_events.push(ui::UiEvent::AssistantExchangeSelection(kind));
        }
        "assistant_exchange" => {
            use xlqy_core::assistant::basic::{ExchangeCommand, ExchangeKind};
            if cmd.a < 0 {
                ui_events.push(ui::UiEvent::AssistantExchange(ExchangeCommand::Stop));
            } else {
                let kind = match cmd.a {
                    1 => ExchangeKind::DemonSoul,
                    2 => ExchangeKind::TrialStone,
                    _ => ExchangeKind::ImmortalDew,
                };
                ui_events.push(ui::UiEvent::AssistantExchangeSelection(kind));
                ui_events.push(ui::UiEvent::AssistantExchange(ExchangeCommand::Start(kind)));
            }
        }
        "assistant_items_op" => {
            use xlqy_core::assistant::items::{ItemContainer, ItemListEvent, ItemOperation};
            let view = xlqy_core::assistant::items::project_items(&model.assistant.items, world);
            match cmd.arg.as_str() {
                "container" => {
                    if let Some(&c) = usize::try_from(cmd.a.max(0))
                        .ok()
                        .and_then(|i| ItemContainer::ALL.get(i))
                    {
                        ui_events.push(ui::UiEvent::AssistantItems(ItemListEvent::Container(c)));
                    }
                }
                "select" => {
                    if let Some(row) = usize::try_from(cmd.a.max(0))
                        .ok()
                        .and_then(|i| view.rows.get(i))
                    {
                        ui_events.push(ui::UiEvent::AssistantItems(ItemListEvent::Select(
                            row.selection.clone(),
                        )));
                    }
                }
                "shop" => {
                    if let Some(&shop) = usize::try_from(cmd.a)
                        .ok()
                        .and_then(|i| xlqy_core::assistant::items::AssistantShop::ALL.get(i))
                    {
                        ui_events
                            .push(ui::UiEvent::AssistantItems(ItemListEvent::SelectShop(shop)));
                    }
                }
                "storage" => {
                    ui_events.push(ui::UiEvent::OpenWindow(ui::WindowId::Storage));
                }
                "use" | "sell" => {
                    let op = if cmd.arg == "sell" {
                        ItemOperation::Sell
                    } else {
                        ItemOperation::Use
                    };
                    let target_sel = usize::try_from(cmd.a)
                        .ok()
                        .and_then(|i| view.rows.get(i).map(|r| r.selection.clone()))
                        .or(view.selected);
                    if let Some(expected) = target_sel {
                        ui_events.push(ui::UiEvent::AssistantItems(ItemListEvent::Select(
                            expected.clone(),
                        )));
                        ui_events.push(ui::UiEvent::AssistantItems(ItemListEvent::Activate {
                            operation: op,
                            expected,
                        }));
                    }
                }
                _ => {}
            }
        }
        "assistant_tasks_op" => {
            use xlqy_core::assistant::tasks::TaskPageEvent;
            let tv = xlqy_core::assistant::tasks::project_tasks(&model.assistant.tasks, world);
            match cmd.arg.as_str() {
                "refresh" => {
                    ui_events.push(ui::UiEvent::AssistantTasks(TaskPageEvent::Refresh));
                }
                _ if cmd.arg.starts_with("select:") => {
                    let name = cmd.arg.trim_start_matches("select:").to_string();
                    ui_events.push(ui::UiEvent::AssistantTasks(TaskPageEvent::Select {
                        map: tv.listed_map,
                        name,
                    }));
                }
                _ if cmd.arg.starts_with("nav:") => {
                    let name = cmd.arg.trim_start_matches("nav:").to_string();
                    let target = if name.is_empty() {
                        tv.selected.unwrap_or_default()
                    } else {
                        name
                    };
                    if !target.is_empty() {
                        ui_events.push(ui::UiEvent::AssistantTasks(TaskPageEvent::Navigate {
                            map: tv.listed_map,
                            name: target,
                        }));
                    }
                }
                _ => {}
            }
        }
        "assistant_stats" => {
            use xlqy_core::assistant::statistics::Action;
            let act_kind = if cmd.arg == "clear" {
                Action::Clear
            } else {
                Action::Refresh
            };
            let (busy, cur_seq) = {
                let av = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
                (
                    av.statistics_pending.is_some() || !av.synchronized || !av.statistics_ready,
                    av.statistics.sequence,
                )
            };
            state.pending_stats_action = Some(act_kind);
            state.pending_stats_retries = 8;
            state.pending_stats_base_seq = cur_seq;
            if busy {
                state.pending_stats_unsent = true;
            } else {
                state.pending_stats_unsent = false;
                ui_events.push(ui::UiEvent::AssistantStatistics(act_kind));
            }
        }
        "assistant_apply" => {
            if !*apply_queued && !assistant_saving() {
                *apply_queued = true;
                push_assistant_apply(model, ui_events);
            }
        }
        _ => return Some(cmd),
    }
    None
}
