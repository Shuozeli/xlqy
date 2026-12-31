use super::ChatPlayerAction;
use crate::{ChatChannel, ServerAction, UiModel};

/// Applies one ChatMenu choice to the sender captured when the menu opened.
/// 私聊 mirrors `m_NameBox.SetText` + `SetChannel(CH_PRIVATE)`; every other
/// item addresses the server by the sender's name.
pub(crate) fn reduce(model: &mut UiModel, action: ChatPlayerAction, out: &mut Vec<ServerAction>) {
    let Some(name) = model.chat_player_menu.take() else {
        return;
    };
    match action.verb() {
        Some(verb) => out.push(ServerAction::act(verb, &name, 0)),
        None if action == ChatPlayerAction::Mention => crate::reduce::mention(model, &name),
        None => select_private_target(model, name),
    }
}

/// Source 私聊: the name becomes the private target and the draft takes focus.
pub(crate) fn select_private_target(model: &mut UiModel, name: String) {
    model.chat_window.tab = crate::chat_window::ChatTab::Private;
    model.chat_window.people_open = false;
    model.chat_window.partner = Some(name.clone());
    model.chat_target = name;
    model.chat_channel = ChatChannel::Private;
    crate::reduce::write_on(model);
    model.chat_notice = None;
}
