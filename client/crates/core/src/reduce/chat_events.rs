//! The chat window's events.
use super::chat::{insert_text, open_partner, open_tab, show, submit_chat, switch_channel};
use super::*;
use crate::event::{ChatFocus, ChatHistoryKind};

/// Whether `action` of the item menu was 「展示」, which this does.
pub(crate) fn show_from_menu(model: &mut UiModel, menu: &crate::ItemMenuState, action: u8) -> bool {
    if action != crate::view::ITEM_MENU_SHOW {
        return false;
    }
    if let Some(place) = menu.shown_place() {
        show(model, place, &menu.item.name);
    }
    true
}

pub(super) fn reduce(model: &mut UiModel, event: UiEvent, out: &mut Vec<ServerAction>) {
    match event {
        UiEvent::ChatChannel(c) => {
            // Status.cpp SetChannel (left button / Alt+N): selecting a muted
            // channel also re-opens it and logs the change.
            model.chat_channel = c;
            model.chat_window.chosen_channel = None;
            model.chat_channel_menu_open = false;
            open_chat_channel(model, c.source_id());
        }
        UiEvent::ChatSystemChannel => {
            // Alt+7 is SetChannel(6): it re-opens the system log. The typed
            // chat protocol has no system send channel, so the send channel
            // is left unchanged.
            model.chat_channel_menu_open = false;
            open_chat_channel(model, 6);
        }
        UiEvent::ChatChannelMenu => {
            model.chat_channel_menu_open = !model.chat_channel_menu_open;
            model.chat_color_menu_open = false;
        }
        UiEvent::ChatChannelFilter(channel @ 0..=6) => {
            // Status.cpp SetChannel right button toggles and logs either way.
            let enabled = &mut model.chat_channel_enabled[usize::from(channel)];
            *enabled = !*enabled;
            let verb = if *enabled { crate::tr!("打开") } else { crate::tr!("关闭") };
            model.chat_notice = Some(crate::tr!(
                "你{verb}了{}聊",
                SOURCE_CHANNEL_SHORT[usize::from(channel)]
            ));
        }
        UiEvent::ChatChannelFilter(_) => {}
        UiEvent::ChatChannelSwitch(channel) => switch_channel(model, channel),
        UiEvent::ChatTab(tab) => open_tab(model, tab),
        UiEvent::ChatPartner(partner) => open_partner(model, partner),
        UiEvent::ChatLootInOverview => {
            model.chat_window.loot_in_overview = !model.chat_window.loot_in_overview;
        }
        UiEvent::ChatPhraseMenu => {
            model.chat_window.phrases_open = !model.chat_window.phrases_open;
        }
        UiEvent::ChatNextTextSize => model.chat_window.next_text_size(),
        UiEvent::ChatPeople => model.chat_window.people_open = true,
        UiEvent::ChatSearch(words) => model.chat_window.search = words,
        UiEvent::ChatOnlyKind(kind) => model.chat_window.only_kind = kind,
        UiEvent::ChatPopupPlace(place) => model.chat_window.popup = place,
        UiEvent::HudChatPlace(place) => model.chat_window.set_hud_place(place),
        UiEvent::SystemBoxRows(rows) => model.chat_window.set_hud_rows(rows),
        UiEvent::HudChatCompact(on) => model.chat_window.hud.active_mut().compact = on,
        UiEvent::HudChatFold(on) => {
            model.chat_window.hud.active_mut().folded = on;
            model.chat_window.system_box.menu_open = false;
        }
        UiEvent::SideChatOpen(open) => {
            model.chat_window.hud.side_open = open;
            model.chat_window.system_box.menu_open = false;
        }
        UiEvent::SystemBoxKind(kind) => model.chat_window.system_box.toggle(kind),
        UiEvent::SystemBoxShort => model.chat_window.system_box.toggle_short(),
        UiEvent::SystemBoxPreset(preset) => model.chat_window.system_box.apply_preset(preset),
        UiEvent::SystemBoxMenu => {
            let menu = &mut model.chat_window.system_box.menu_open;
            *menu = !*menu;
        }
        UiEvent::SystemBoxClear => {
            model.chat_notice = None;
            model.system_log_scroll = 0;
            model.chat_window.clear_system_box();
        }
        // Both need the world: see `reduce_with_world`.
        UiEvent::ChatPlace(_) | UiEvent::ChatInsertMyPlace => {}
        UiEvent::ChatInsertText(text) => insert_text(model, &text),
        UiEvent::ChatMention(name) => mention(model, &name),
        UiEvent::ChatShow { place, name } => show(model, place, &name),
        UiEvent::ChatFocus(focus) => model.chat_focus = focus,
        UiEvent::ChatTargetChanged(target) => {
            model.chat_target = target;
            if !model.chat_target.trim().is_empty() {
                model.chat_notice = None;
            }
        }
        UiEvent::ChatPlayerMenuOpened { name, x, y } => {
            model.chat_player_menu = (!name.trim().is_empty()).then_some(name);
            model.chat_player_menu_anchor = [x, y];
            model.player_menu = None;
            model.chat_channel_menu_open = false;
            model.chat_color_menu_open = false;
            model.chat_history_menu = None;
        }
        UiEvent::ChatPlayerMenuClosed => model.chat_player_menu = None,
        UiEvent::ChatPlayerAction(action) => {
            crate::chat_player_menu::reduce(model, action, out)
        }
        UiEvent::ChatScroll(line) => model.chat_scroll = line,
        UiEvent::ChatHistoryMenu(kind) => {
            model.chat_history_menu = (model.chat_history_menu != Some(kind)).then_some(kind);
            model.chat_player_menu = None;
            model.chat_channel_menu_open = false;
            model.chat_color_menu_open = false;
        }
        UiEvent::ChatHistorySelected { kind, index } => {
            let selected = match kind {
                ChatHistoryKind::Target => model.chat_target_history.get(index),
                ChatHistoryKind::Draft => model.chat_draft_history.get(index),
            }
            .cloned();
            if let Some(selected) = selected {
                match kind {
                    ChatHistoryKind::Target => {
                        model.chat_target = selected;
                        model.chat_focus = ChatFocus::Target;
                    }
                    ChatHistoryKind::Draft => {
                        model.chat_draft = selected;
                        model.chat_focus = ChatFocus::Draft;
                    }
                }
            }
            model.chat_history_menu = None;
        }
        UiEvent::ChatHistoryClosed => model.chat_history_menu = None,
        UiEvent::ChatHistoryRecall { kind, older } => recall_chat_history(model, kind, older),
        UiEvent::ChatDraftChanged(text) => model.chat_draft = text,
        UiEvent::ChatSubmit(text) => submit_chat(model, text, None, out),
        UiEvent::ChatClearRequested => model.chat_clear_confirmation = true,
        UiEvent::ChatClearConfirmed => {
            model.chat_clear_confirmation = false;
            model.chat_notice = None;
            model.chat_window.log_cleared();
        }
        UiEvent::ChatClearCancelled => model.chat_clear_confirmation = false,
        UiEvent::ChatColorMenu => {
            model.chat_color_menu_open = !model.chat_color_menu_open;
            model.chat_channel_menu_open = false;
        }
        UiEvent::ChatColorSelected(index @ 0..=27) => {
            model.chat_colors[model.chat_channel.source_id() as usize] = index;
            model.chat_color_menu_open = false;
        }
        UiEvent::ChatColorSelected(_) => {}
        _ => {}
    }
}
