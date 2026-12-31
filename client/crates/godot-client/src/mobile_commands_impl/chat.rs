//! Chat.

use super::{Context, MobileCmd};
use crate::{social_commands, ui};

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let state = &mut *context.state;
    let world = context.world;
    let model = &mut *context.model;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "chat_send" => {
            let text = cmd.arg.trim().to_string();
            if !text.is_empty() {
                let ch = social_commands::channel_of(cmd.a).unwrap_or(model.chat_channel);
                // The tab gives the chosen channel back; choosing the same again forgets it.
                if ch != model.chat_channel {
                    ui_events.push(ui::UiEvent::ChatChannel(ch));
                }
                ui_events.push(ui::UiEvent::ChatSubmit(text));
            }
        }
        "chat_tab" | "chat_partner" | "chat_older" | "chat_channel" | "chat_loot"
        | "chat_text_size" | "chat_draft" | "chat_insert" | "chat_mention" | "chat_my_place"
        | "chat_place" | "chat_show" | "chat_search" | "chat_people" | "chat_kind"
        | "chat_box_kind" | "chat_box_short" | "chat_box_preset" | "chat_box_clear" => {
            ui_events.extend(state.chat_page.events(&cmd, world).unwrap_or_default());
        }
        "chat_target" => {
            ui_events.push(ui::UiEvent::ChatTargetChanged(cmd.arg));
        }
        "chat_clear" => ui_events.push(ui::UiEvent::ChatClearRequested),
        "chat_clear_decide" => ui_events.push(if cmd.a != 0 {
            ui::UiEvent::ChatClearConfirmed
        } else {
            ui::UiEvent::ChatClearCancelled
        }),
        "chat_menu" => social_commands::chat_menu_open(&cmd.arg, world, ui_events),
        "chat_menu_act" => social_commands::chat_menu_act(cmd.a, world, actions, ui_events),
        "chat_menu_close" => ui_events.push(ui::UiEvent::ChatPlayerMenuClosed),
        "chat_filter" => {
            if let Ok(channel) = u8::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::ChatChannelFilter(channel));
            }
        }
        // The palette colours the channel one is speaking on.
        "chat_color" => {
            social_commands::chat_color(cmd.a, cmd.b, ui_events);
        }
        _ => return Some(cmd),
    }
    None
}
