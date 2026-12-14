use super::{PlayerMenu, PlayerMenuAction, PlayerMenuSource};
use crate::{ServerAction, UiModel, WindowId};

/// Opens `menu` and closes the other cursor menus; a blank name opens nothing.
pub(crate) fn open(model: &mut UiModel, menu: PlayerMenu) {
    model.player_menu = (!menu.name.trim().is_empty()).then_some(menu);
    model.chat_player_menu = None;
    model.chat_channel_menu_open = false;
    model.chat_color_menu_open = false;
    model.chat_history_menu = None;
}

/// Applies one item to the player captured when the menu opened. Name-based
/// verbs carry the name; 踢出/移交/交易 reuse the Team and nearby windows'
/// index-addressed commands with the index captured at open time.
pub(crate) fn reduce(model: &mut UiModel, action: PlayerMenuAction, out: &mut Vec<ServerAction>) {
    let Some(PlayerMenu { source, name, .. }) = model.player_menu.take() else {
        return;
    };
    let member = match source {
        PlayerMenuSource::TeamHud { member_index } => Some(member_index as u64),
        PlayerMenuSource::World { .. } => None,
    };
    let nearby = match source {
        PlayerMenuSource::World { nearby_index, .. } => nearby_index.map(|index| index as u64),
        PlayerMenuSource::TeamHud { .. } => None,
    };
    // The reply only fills the 用户资料 window; opening it is up to the client,
    // as for the Team and Friend windows' own buttons.
    let friend = matches!(source, PlayerMenuSource::World { friend: true, .. });
    let shows_window = matches!(
        action,
        PlayerMenuAction::Attributes | PlayerMenuAction::Equipment
    ) || (friend && action == PlayerMenuAction::Profile);
    if shows_window {
        model.win_mut(WindowId::UserData).set_open(true);
        crate::reduce::relayer(model, WindowId::UserData);
    }
    let action = match action {
        PlayerMenuAction::Whisper => {
            return crate::chat_player_menu::select_private_target(model, name)
        }
        PlayerMenuAction::Team => ServerAction::act("teaminvite", &name, 0),
        PlayerMenuAction::Apply => ServerAction::act("teamapply", &name, 0),
        PlayerMenuAction::Friend => ServerAction::act("friendadd", &name, 0),
        PlayerMenuAction::Attributes => ServerAction::act("teaminspectattributes", &name, 0),
        PlayerMenuAction::Equipment => ServerAction::act("teaminspectequipment", &name, 0),
        PlayerMenuAction::Guild => {
            model.see_group_player.clone_from(&name);
            ServerAction::act("inspectguild", &name, 0)
        }
        PlayerMenuAction::Profile => ServerAction::act("seefriend", &name, 0),
        PlayerMenuAction::Leave => ServerAction::act("leaveteam", "", 0),
        PlayerMenuAction::Trade => match nearby {
            Some(index) => ServerAction::act("tradereq", "", index),
            None => return,
        },
        PlayerMenuAction::Kick | PlayerMenuAction::Transfer => {
            let Some(index) = member else { return };
            let verb = if action == PlayerMenuAction::Kick {
                "kick"
            } else {
                "transferleader"
            };
            ServerAction::act(verb, "", index)
        }
    };
    out.push(action);
}
