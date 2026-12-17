use super::*;
use crate::{
    reduce, ChatChannel, ChatFocus, ServerAction, UiEvent, UiModel, WindowId, WorldSnapshot,
};
use PlayerMenuAction::*;

fn menu(source: PlayerMenuSource, name: &str) -> PlayerMenu {
    PlayerMenu {
        source,
        name: name.into(),
        anchor: [600, 60],
    }
}

fn hud(index: usize, name: &str) -> PlayerMenu {
    menu(
        PlayerMenuSource::TeamHud {
            member_index: index,
        },
        name,
    )
}

fn world_player(nearby: Option<usize>) -> PlayerMenu {
    menu(
        PlayerMenuSource::World {
            nearby_index: nearby,
            friend: false,
        },
        "路人乙",
    )
}

fn team_world(me: &str, leader: bool) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = me.into();
    world.team.is_leader = leader;
    world
}

fn act(menu: PlayerMenu, action: PlayerMenuAction) -> (UiModel, Vec<ServerAction>) {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::PlayerMenuOpened(menu));
    let emitted = reduce(&mut model, UiEvent::PlayerMenuAction(action));
    (model, emitted)
}

fn single(emitted: &[ServerAction]) -> (&str, &str, u64) {
    match emitted {
        [ServerAction::Act { verb, arg, idx }] => (verb.as_str(), arg.as_str(), *idx),
        other => panic!("expected one Act, got {} actions", other.len()),
    }
}

#[test]
fn world_menu_keeps_source_popmenu_order_then_apply() {
    // Arrange
    let world = team_world("我", false);

    // Act
    let actions = player_menu_actions(&world, &world_player(Some(2)));

    // Assert
    assert_eq!(
        actions,
        [Team, Trade, Friend, Whisper, Attributes, Equipment, Guild, Profile, Apply]
    );
    let labels: Vec<_> = actions.iter().map(|a| a.label()).collect();
    assert_eq!(
        labels,
        ["组队", "交易", "好友", "私聊", "属性", "装备", "帮派", "资料", "申请"]
    );
}

#[test]
fn world_menu_hides_trade_without_a_nearby_row() {
    // Arrange
    let world = team_world("我", false);

    // Act
    let actions = player_menu_actions(&world, &world_player(None));

    // Assert
    assert_eq!(
        actions,
        [Team, Friend, Whisper, Attributes, Equipment, Guild, Profile, Apply]
    );
}

#[test]
fn world_inspection_actions_emit_typed_name_addressed_verbs() {
    for (action, verb) in [
        (Attributes, "teaminspectattributes"),
        (Equipment, "teaminspectequipment"),
        (Guild, "inspectguild"),
        (Profile, "seefriend"),
    ] {
        let (model, emitted) = act(world_player(Some(2)), action);
        assert_eq!(single(&emitted), (verb, "路人乙", 0));
        assert_eq!(model.player_menu, None);
    }
}

#[test]
fn inspection_items_open_the_window_their_reply_fills() {
    for (action, friend, opens) in [
        (Attributes, false, true),
        (Equipment, false, true),
        (Profile, true, true),
        // A stranger's 资料 is answered with a chat line, never a profile.
        (Profile, false, false),
        (Whisper, true, false),
    ] {
        // Arrange
        let source = PlayerMenuSource::World {
            nearby_index: Some(2),
            friend,
        };

        // Act
        let (model, _) = act(menu(source, "路人乙"), action);

        // Assert
        assert_eq!(
            model.is_open(WindowId::UserData),
            opens,
            "{action:?} friend={friend}"
        );
        assert_eq!(model.z_order.contains(&WindowId::UserData), opens);
    }
}

#[test]
fn leader_hud_menu_on_another_member_offers_kick_and_transfer() {
    // Arrange
    let world = team_world("队长甲", true);

    // Act
    let actions = player_menu_actions(&world, &hud(1, "队员乙"));

    // Assert
    assert_eq!(actions, [Whisper, Kick, Transfer, Leave]);
}

#[test]
fn member_hud_menu_hides_leader_items_and_own_row_only_leaves() {
    // Arrange
    let world = team_world("队员乙", false);

    // Act
    let other = player_menu_actions(&world, &hud(0, "队长甲"));
    let own = player_menu_actions(&world, &hud(1, "队员乙"));

    // Assert
    assert_eq!(other, [Whisper, Leave]);
    assert_eq!(own, [Leave]);
}

#[test]
fn world_team_apply_and_friend_address_the_player_by_name() {
    for (action, verb) in [
        (Team, "teaminvite"),
        (Apply, "teamapply"),
        (Friend, "friendadd"),
    ] {
        // Arrange + Act
        let (model, emitted) = act(world_player(Some(2)), action);

        // Assert
        assert_eq!(single(&emitted), (verb, "路人乙", 0));
        assert_eq!(model.player_menu, None);
    }
}

#[test]
fn world_trade_uses_the_captured_nearby_row() {
    // Arrange + Act
    let (_, emitted) = act(world_player(Some(2)), Trade);

    // Assert
    assert_eq!(single(&emitted), ("tradereq", "", 2));
}

#[test]
fn trade_without_a_nearby_row_sends_nothing() {
    // Arrange + Act
    let (_, emitted) = act(world_player(None), Trade);

    // Assert
    assert!(emitted.is_empty());
}

#[test]
fn hud_kick_transfer_and_leave_use_the_roster_index() {
    for (action, verb, idx) in [
        (Kick, "kick", 2),
        (Transfer, "transferleader", 2),
        (Leave, "leaveteam", 0),
    ] {
        // Arrange + Act
        let (_, emitted) = act(hud(2, "队员丙"), action);

        // Assert
        assert_eq!(single(&emitted), (verb, "", idx));
    }
}

#[test]
fn kick_from_a_world_menu_sends_nothing() {
    // Arrange + Act
    let (_, emitted) = act(world_player(Some(0)), Kick);

    // Assert
    assert!(emitted.is_empty());
}

#[test]
fn whisper_selects_the_player_as_private_target() {
    // Arrange + Act
    let (model, emitted) = act(hud(1, "队员乙"), Whisper);

    // Assert
    assert!(emitted.is_empty());
    assert_eq!(model.chat_target, "队员乙");
    assert_eq!(model.chat_channel, ChatChannel::Private);
    assert_eq!(model.chat_focus, ChatFocus::Draft);
}

#[test]
fn opening_closes_the_chat_menu_and_ignores_blank_names() {
    // Arrange
    let mut model = UiModel::default();
    model.chat_player_menu = Some("社交乙".into());

    // Act
    reduce(&mut model, UiEvent::PlayerMenuOpened(hud(0, " ")));

    // Assert
    assert_eq!(model.player_menu, None);
    assert_eq!(model.chat_player_menu, None);
}

#[test]
fn an_action_without_an_open_menu_does_nothing() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let emitted = reduce(&mut model, UiEvent::PlayerMenuAction(Team));

    // Assert
    assert!(emitted.is_empty());
}

#[test]
fn closing_clears_the_menu() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::PlayerMenuOpened(world_player(None)));

    // Act
    reduce(&mut model, UiEvent::PlayerMenuClosed);

    // Assert
    assert_eq!(model.player_menu, None);
}

fn passer_by(name: &str) -> crate::Entity {
    crate::Entity {
        id: format!("entity/player/{name}"),
        kind: "player".into(),
        name: name.into(),
        ..Default::default()
    }
}

#[test]
fn a_world_menu_knows_the_nearby_row_and_the_friend() {
    // Arrange
    let mut world = team_world("我", false);
    world.entities = vec![passer_by("路人甲"), passer_by("路人乙")];
    world.friends = vec![crate::FriendRow {
        name: "路人乙".into(),
        ..Default::default()
    }];

    // Act
    let menu = PlayerMenu::for_world_player(&world, "路人乙", [600, 60]);

    // Assert
    let source = PlayerMenuSource::World {
        nearby_index: Some(1),
        friend: true,
    };
    assert_eq!(
        menu,
        Some(super::PlayerMenu {
            source,
            name: "路人乙".into(),
            anchor: [600, 60],
        })
    );
}

#[test]
fn the_local_character_has_no_world_menu() {
    // Arrange
    let world = team_world("我", false);

    // Act
    let menu = PlayerMenu::for_world_player(&world, "我", [0, 0]);

    // Assert
    assert_eq!(menu, None);
}

#[test]
fn a_refreshed_world_menu_follows_the_player_to_another_row() {
    // Arrange: opened on row 2; the two players before him have left.
    let mut world = team_world("我", false);
    world.entities = vec![passer_by("路人乙")];

    // Act
    let menu = world_player(Some(2)).refreshed(&world).unwrap();

    // Assert
    let source = PlayerMenuSource::World {
        nearby_index: Some(0),
        friend: false,
    };
    assert_eq!(menu.source, source);
}

#[test]
fn a_refreshed_team_menu_ends_when_the_member_has_left() {
    // Arrange
    let mut world = team_world("队长甲", true);
    world.team.members = vec![crate::TeamMember {
        name: "队长甲".into(),
        ..Default::default()
    }];

    // Act
    let menu = hud(1, "队员乙").refreshed(&world);

    // Assert
    assert_eq!(menu, None);
}
