//! The desktop's player menu (`xlqy_core::player_menu`) on the phone, and the
//! invitation a player without a team can send.

use serde_json::{json, Value};
use xlqy_app::{ClientCommand, TeamCommand};
use xlqy_core::{player_menu_actions, PlayerMenu, PlayerMenuAction, PlayerMenuSource};

use crate::{ui, Actions};

/// The name an action has between the menu and its command.
fn action_id(action: PlayerMenuAction) -> String {
    format!("{action:?}").to_lowercase()
}

/// The phone window that shows what the action asks for.
fn window(action: PlayerMenuAction, menu: &PlayerMenu) -> &'static str {
    let friend = matches!(menu.source, PlayerMenuSource::World { friend: true, .. });
    match action {
        PlayerMenuAction::Whisper => "chat",
        PlayerMenuAction::Attributes | PlayerMenuAction::Equipment => "social",
        // A stranger's 资料 is answered with a chat line.
        PlayerMenuAction::Profile if friend => "social",
        PlayerMenuAction::Guild => "guild",
        _ => "",
    }
}

/// The `playerMenu` section: the open menu with the items the desktop offers.
pub fn project(world: &ui::WorldSnapshot, model: &ui::UiModel) -> Value {
    let Some(menu) = &model.player_menu else {
        return Value::Null;
    };
    let actions: Vec<Value> = player_menu_actions(world, menu)
        .into_iter()
        .map(|action| {
            json!({
                "id": action_id(action),
                "label": action.label(),
                "window": window(action, menu),
            })
        })
        .collect();
    json!({ "name": menu.name, "at": menu.anchor, "actions": actions })
}

/// Choose an item. The list index is looked up again by name, because the
/// menu stays open while players come and go.
pub fn choose(
    id: &str,
    world: &ui::WorldSnapshot,
    model: &mut ui::UiModel,
    actions: &mut Actions,
    ui_events: &mut Vec<ui::UiEvent>,
) {
    let Some(shown) = model.player_menu.take() else {
        return;
    };
    let offered = shown.refreshed(world).and_then(|menu| {
        let action = player_menu_actions(world, &menu)
            .into_iter()
            .find(|action| action_id(*action) == id)?;
        Some((menu, action))
    });
    let Some((menu, action)) = offered else {
        model.chat_notice = Some(format!("{}已经不在这里了", shown.name));
        return;
    };
    if action == PlayerMenuAction::Team {
        create_team_first(world, actions);
    }
    ui_events.push(ui::UiEvent::PlayerMenuOpened(menu));
    ui_events.push(ui::UiEvent::PlayerMenuAction(action));
}

/// Close the menu of `name`. A tap on another player opens that player's menu
/// before the press outside the old one is handled, so the name decides.
pub fn close(name: &str, model: &mut ui::UiModel) {
    model.player_menu.take_if(|menu| menu.name == name);
}

/// The menu a tap on `entity` opens: a player standing there who can not be
/// attacked now. In 切磋 and 仇杀 the tap only picks the opponent.
pub fn for_tap(world: &ui::WorldSnapshot, entity: &ui::Entity, at: [i16; 2]) -> Option<PlayerMenu> {
    let person = entity.kind == "player"
        && !entity.on_sale
        && !entity.hidden
        && entity.state != 8
        && crate::world_entity_interaction(world, entity).is_none();
    if !person {
        return None;
    }
    PlayerMenu::for_world_player(world, &entity.name, at)
}

/// Invite `target`. The server only takes an invitation from a team leader
/// (`你还没有创建队伍`) and handles the commands of one connection in order, so a
/// player without a team founds one in the same breath.
pub fn invite(world: &ui::WorldSnapshot, target: String, actions: &mut Actions) {
    create_team_first(world, actions);
    actions.push_typed(ClientCommand::Team(TeamCommand::Invite { target }));
}

/// 组队 of any menu or list: see [`invite`].
pub fn create_team_first(world: &ui::WorldSnapshot, actions: &mut Actions) {
    if world.team.members.is_empty() {
        actions.push_typed(ClientCommand::Team(TeamCommand::Create));
    }
}

#[cfg(test)]
#[path = "player_menu_tests.rs"]
mod tests;
