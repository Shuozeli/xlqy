use super::*;
use crate::{dispatch_with_world, Entity, FriendRow, GuildMember, TeamMember};

fn player(name: &str) -> Entity {
    Entity {
        id: format!("entity/player/{name}"),
        kind: "player".into(),
        name: name.into(),
        ..Default::default()
    }
}

/// 甲, 乙 and 丙 stand here, are friends and are in the team.
fn world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "我".into();
    for name in ["甲", "乙", "丙"] {
        world.entities.push(player(name));
        world.friends.push(FriendRow {
            name: name.into(),
            online: true,
            ..Default::default()
        });
        world.team.members.push(TeamMember {
            name: name.into(),
            ..Default::default()
        });
    }
    world
}

fn answer(world: &mut WorldSnapshot, name: &str, page: SheetPage) {
    world.userdata = UserData {
        name: name.into(),
        level: 77,
        inspection_kind: page.kind(),
        ..Default::default()
    };
}

/// Picks row `row` in both lists, opens the menu of that player and presses.
fn press(
    model: &mut UiModel,
    world: &mut WorldSnapshot,
    row: usize,
    button: UiEvent,
) -> Vec<ServerAction> {
    dispatch_with_world(model, UiEvent::SelectNearby(row), world);
    dispatch_with_world(model, UiEvent::SelectTeamMember(row), world);
    if matches!(button, UiEvent::PlayerMenuAction(_)) {
        let name = world.entities[row].name.clone();
        let menu = PlayerMenu::for_world_player(world, &name, [0, 0]).unwrap();
        dispatch_with_world(model, UiEvent::PlayerMenuOpened(menu), world);
    }
    dispatch_with_world(model, button, world)
}

fn sheet(model: &UiModel, world: &WorldSnapshot) -> UserDataView {
    crate::build_view(model, world)
        .user_data
        .expect("用户资料 is open")
}

#[test]
fn every_way_opens_the_window_and_shows_the_page_of_the_player_who_was_picked() {
    use SheetPage::{Attributes, Coordinates, Equipment, Profile};
    for (way, page, button) in [
        ("附近", Profile, UiEvent::Social(SocialAct::Profile)),
        ("附近", Attributes, UiEvent::Social(SocialAct::Attributes)),
        ("附近", Equipment, UiEvent::Social(SocialAct::Equipment)),
        ("好友", Profile, UiEvent::FriendInspect(1)),
        (
            "队伍",
            Attributes,
            UiEvent::TeamAction(TeamAct::InspectAttributes),
        ),
        ("队伍", Coordinates, UiEvent::TeamAction(TeamAct::Locate)),
        (
            "队伍",
            Equipment,
            UiEvent::TeamAction(TeamAct::InspectEquipment),
        ),
        (
            "菜单",
            Profile,
            UiEvent::PlayerMenuAction(PlayerMenuAction::Profile),
        ),
        (
            "菜单",
            Attributes,
            UiEvent::PlayerMenuAction(PlayerMenuAction::Attributes),
        ),
        (
            "菜单",
            Equipment,
            UiEvent::PlayerMenuAction(PlayerMenuAction::Equipment),
        ),
    ] {
        // Arrange: the window still holds somebody else.
        let (mut model, mut world) = (UiModel::default(), world());
        answer(&mut world, "甲", page);

        // Act
        let sent = press(&mut model, &mut world, 1, button);
        let waiting = sheet(&model, &world);
        answer(&mut world, "乙", page);
        let shown = sheet(&model, &world);

        // Assert
        assert_eq!(
            sent,
            [ServerAction::act(page.verb(), "乙", 0)],
            "{way} {page:?}"
        );
        assert_eq!(
            model.z_order.last(),
            Some(&WindowId::UserData),
            "{way} {page:?}"
        );
        assert!(waiting.name.is_empty(), "{way} {page:?}");
        assert!(
            waiting.notice.unwrap().contains("正在读取乙"),
            "{way} {page:?}"
        );
        assert_eq!(
            (shown.name.as_str(), shown.notice),
            ("乙", None),
            "{way} {page:?}"
        );
        assert_eq!(shown.inspection_kind, page.kind());
    }
}

#[test]
fn the_phones_buttons_ask_by_name() {
    for page in SheetPage::ALL {
        // Arrange
        let (mut model, mut world) = (UiModel::default(), world());

        // Act
        let sent = dispatch_with_world(
            &mut model,
            UiEvent::SeePlayer(page, " 丙 ".into()),
            &mut world,
        );

        // Assert
        assert_eq!(sent, [ServerAction::act(page.verb(), "丙", 0)]);
        assert!(sheet(&model, &world).notice.is_some());
    }
}

#[test]
fn of_two_quick_clicks_the_last_one_counts() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world());
    press(
        &mut model,
        &mut world,
        0,
        UiEvent::Social(SocialAct::Equipment),
    );
    press(
        &mut model,
        &mut world,
        1,
        UiEvent::Social(SocialAct::Attributes),
    );

    // Act + Assert: the first answer is not what is asked for now.
    answer(&mut world, "甲", SheetPage::Equipment);
    assert!(sheet(&model, &world).notice.is_some());
    answer(&mut world, "乙", SheetPage::Equipment);
    assert!(sheet(&model, &world).notice.is_some());
    answer(&mut world, "乙", SheetPage::Attributes);
    let shown = sheet(&model, &world);
    assert_eq!((shown.name.as_str(), shown.notice), ("乙", None));
}

#[test]
fn without_an_answer_the_window_says_so_and_a_late_one_still_counts() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world());
    model.clock_ms = 1_000;
    press(
        &mut model,
        &mut world,
        0,
        UiEvent::TeamAction(TeamAct::InspectEquipment),
    );

    // Act
    model.clock_ms = 1_000 + ANSWER_WAIT_MS;
    let silent = sheet(&model, &world);
    answer(&mut world, "甲", SheetPage::Equipment);
    let late = sheet(&model, &world);

    // Assert
    assert!(silent.notice.unwrap().contains("已经下线"));
    assert_eq!(late.notice, None);
}

#[test]
fn a_late_answer_does_not_open_a_window_that_was_closed() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world());
    press(
        &mut model,
        &mut world,
        0,
        UiEvent::Social(SocialAct::Equipment),
    );

    // Act
    dispatch_with_world(
        &mut model,
        UiEvent::CloseWindow(WindowId::UserData),
        &mut world,
    );
    answer(&mut world, "甲", SheetPage::Equipment);

    // Assert
    assert!(crate::build_view(&model, &world).user_data.is_none());
}

#[test]
fn what_the_server_never_answers_is_explained_and_not_asked() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world());
    world.friends.clear();
    world.team.members[0].name = "我".into();

    // Act
    let stranger = press(
        &mut model,
        &mut world,
        0,
        UiEvent::Social(SocialAct::Profile),
    );
    let profile = sheet(&model, &world).notice.unwrap();
    let own = press(
        &mut model,
        &mut world,
        0,
        UiEvent::TeamAction(TeamAct::InspectEquipment),
    );
    let oneself = sheet(&model, &world).notice.unwrap();

    // Assert
    assert_eq!((stranger, own), (vec![], vec![]));
    assert!(profile.contains("甲不是你的好友"));
    assert!(oneself.contains("这是你自己"));
}

#[test]
fn the_picked_player_stays_picked_when_the_list_moves() {
    // Arrange: 乙 is picked, then 甲 leaves.
    let (mut model, mut world) = (UiModel::default(), world());
    dispatch_with_world(&mut model, UiEvent::SelectNearby(1), &mut world);
    dispatch_with_world(&mut model, UiEvent::SelectTeamMember(1), &mut world);
    world.entities.remove(0);
    world.team.members.remove(0);

    // Act
    dispatch_with_world(
        &mut model,
        UiEvent::OpenWindow(WindowId::Nearby),
        &mut world,
    );
    let nearby = crate::build_view(&model, &world).nearby.unwrap();
    dispatch_with_world(&mut model, UiEvent::OpenWindow(WindowId::Team), &mut world);
    let team = crate::build_view(&model, &world).team.unwrap();
    let trade = dispatch_with_world(&mut model, UiEvent::Social(SocialAct::Trade), &mut world);
    let kick = dispatch_with_world(&mut model, UiEvent::TeamAction(TeamAct::Kick), &mut world);
    let look = dispatch_with_world(
        &mut model,
        UiEvent::Social(SocialAct::Equipment),
        &mut world,
    );

    // Assert
    assert!(nearby.players[0].selected && !nearby.players[1].selected);
    assert!(team.members[0].selected && !team.members[1].selected);
    assert_eq!(trade, [ServerAction::act("tradereq", "", 0)]);
    assert_eq!(kick, [ServerAction::act("kick", "", 0)]);
    assert_eq!(look, [ServerAction::act("teaminspectequipment", "乙", 0)]);
}

#[test]
fn a_command_about_somebody_who_left_reaches_nobody_else() {
    for (label, event) in [
        ("组队", UiEvent::Social(SocialAct::Team)),
        ("交易", UiEvent::Social(SocialAct::Trade)),
        ("私聊", UiEvent::Social(SocialAct::Whisper)),
        ("邀请加入", UiEvent::TeamAction(TeamAct::Invite)),
        ("踢出队伍", UiEvent::TeamAction(TeamAct::Kick)),
        ("移交队长", UiEvent::TeamAction(TeamAct::Transfer)),
    ] {
        // Arrange
        let (mut model, mut world) = (UiModel::default(), world());
        dispatch_with_world(&mut model, UiEvent::SelectNearby(1), &mut world);
        dispatch_with_world(&mut model, UiEvent::SelectTeamMember(1), &mut world);
        world.entities.remove(1);
        world.team.members.remove(1);

        // Act
        let sent = dispatch_with_world(&mut model, event, &mut world);

        // Assert
        assert_eq!(sent, [], "{label}");
        let line = world.chat_log.last().map(|line| line.text.clone());
        assert!(
            line.is_some_and(|line| line.contains("乙已经不在这里了")),
            "{label}"
        );
    }
}

#[test]
fn with_nobody_there_every_button_says_to_pick_somebody() {
    for act in [
        SocialAct::Team,
        SocialAct::Trade,
        SocialAct::Friend,
        SocialAct::Follow,
        SocialAct::Profile,
        SocialAct::Whisper,
        SocialAct::Attributes,
        SocialAct::Equipment,
        SocialAct::Guild,
        SocialAct::Stall,
    ] {
        // Arrange
        let (mut model, mut world) = (UiModel::default(), WorldSnapshot::default());

        // Act
        let sent = dispatch_with_world(&mut model, UiEvent::Social(act), &mut world);

        // Assert
        assert_eq!(sent, [], "{act:?}");
        assert_eq!(world.chat_log.len(), 1, "{act:?}");
        assert!(!model.is_open(WindowId::UserData), "{act:?}");
    }
}

#[test]
fn the_menus_trade_and_kick_follow_the_player_to_his_row() {
    // Arrange
    let (mut model, mut world) = (UiModel::default(), world());
    let menu = PlayerMenu::for_world_player(&world, "乙", [0, 0]).unwrap();
    dispatch_with_world(
        &mut model,
        UiEvent::PlayerMenuOpened(menu.clone()),
        &mut world,
    );
    world.entities.remove(0);

    // Act
    let trade = UiEvent::PlayerMenuAction(PlayerMenuAction::Trade);
    let moved = dispatch_with_world(&mut model, trade.clone(), &mut world);
    dispatch_with_world(&mut model, UiEvent::PlayerMenuOpened(menu), &mut world);
    world.entities.remove(0);
    let left = dispatch_with_world(&mut model, trade, &mut world);

    // Assert
    assert_eq!(moved, [ServerAction::act("tradereq", "", 0)]);
    assert_eq!(left, []);
    assert!(world
        .chat_log
        .last()
        .unwrap()
        .text
        .contains("乙已经不在这里了"));
}

#[test]
fn a_guild_is_shown_only_for_the_player_asked_about_last() {
    for event in [
        UiEvent::Social(SocialAct::Guild),
        UiEvent::PlayerMenuAction(PlayerMenuAction::Guild),
    ] {
        // Arrange
        let (mut model, mut world) = (UiModel::default(), world());
        let guild = |member: &str| GuildSnap {
            name: format!("{member}的帮派"),
            members: vec![GuildMember {
                name: member.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        world.inspected_guild = Some(guild("甲"));
        model.see_group_player = "甲".into();
        dispatch_with_world(&mut model, UiEvent::SelectNearby(1), &mut world);
        let menu = PlayerMenu::for_world_player(&world, "乙", [0, 0]).unwrap();
        dispatch_with_world(&mut model, UiEvent::PlayerMenuOpened(menu), &mut world);

        // Act
        let sent = dispatch_with_world(&mut model, event, &mut world);
        let before = shown_guild(&model, &world).is_none();
        world.inspected_guild = Some(guild("甲"));
        let other = shown_guild(&model, &world).is_none();
        world.inspected_guild = Some(guild("乙"));
        let apply = UiEvent::SeeGroupAction { invite: false };
        let applied = dispatch_with_world(&mut model, apply, &mut world);

        // Assert
        assert_eq!(sent, [ServerAction::act("inspectguild", "乙", 0)]);
        assert!(before && other);
        assert_eq!(shown_guild(&model, &world).unwrap().name, "乙的帮派");
        assert_eq!(applied, [ServerAction::act("guild-apply", "乙", 0)]);
    }
}
