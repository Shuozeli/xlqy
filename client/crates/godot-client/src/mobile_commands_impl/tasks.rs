//! Tasks, finding the way and dialogues.

use super::{Context, MobileCmd};
use crate::ui;

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let world = context.world;
    let model = &mut *context.model;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    let dialogue_state = &mut *context.dialogue_state;
    match cmd.verb.as_str() {
        "task_hint" => {
            if let Ok(idx) = usize::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::SelectTask(idx));
            }
            ui_events.push(ui::UiEvent::TaskAction(ui::TaskAct::Hint));
        }
        "auto_find_task" => {
            if let Ok(idx) = usize::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::SelectTask(idx));
                ui_events.push(ui::UiEvent::AutoFindTask);
            }
        }
        "abandon_task" => {
            if let Ok(idx) = usize::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::SelectTask(idx));
                ui_events.push(ui::UiEvent::TaskAction(ui::TaskAct::Reset));
            }
        }
        "request_task_query" => {
            ui_events.push(ui::UiEvent::TaskAction(ui::TaskAct::Query));
        }
        "auto_find_query" => {
            if let Ok(idx) = usize::try_from(cmd.a) {
                actions.push_task_navigation(idx);
            }
        }

        "dialogue_continue" => {
            if let Some(convo) = world.convo.as_ref() {
                if dialogue_state.advance(convo) {
                    ui_events.push(ui::UiEvent::DialogueContinue);
                }
            }
        }
        "dialogue_choose" => {
            if let Ok(idx) = u32::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::DialogueChoose(idx));
            }
        }
        "dialogue_submit" => {
            let limit = world
                .convo
                .as_ref()
                .map_or(0, |convo| convo.input_max_bytes);
            let text = xlqy_core::truncate_source_bytes(&cmd.arg, usize::from(limit));
            ui_events.push(ui::UiEvent::DialogueSubmit(text.to_owned()));
        }
        "dialogue_close" => {
            if let Some(convo) = world.convo.as_ref() {
                match crate::dialogue_projection::close_event(convo) {
                    Some(event) => ui_events.push(event),
                    None => model.chat_notice = Some("先选一项，对话才会结束".into()),
                }
            }
        }
        _ => return Some(cmd),
    }
    None
}
