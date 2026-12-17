//! 交互键 = 周围玩家列表 (Status.cpp button[12] → MpcList)。选玩家 → 组队/交易/
//! 好友/私聊 (PopMenu.cpp)。断言 ViewState + 发出的 ServerAction。
mod common;
use common::sim;
use xlqy_core::{
    build_view, reduce, reduce_with_world, ChatChannel, ChatFocus, Entity, SocialAct, UiEvent,
    UiModel, WindowId, WorldSnapshot,
};

#[test]
fn interact_opens_nearby_players_list() {
    let mut s = sim();
    s.dispatch("open:Nearby");
    assert!(s.view().windows_open.contains(&WindowId::Nearby));
    let n = s.view().nearby.unwrap();
    assert_eq!(n.players.len(), 3);
    assert_eq!(n.players[0].name, "风清扬");
    assert_eq!(n.players[0].level, 25);
    // `MpcList.cpp` 的十个交互动作按原版顺序完整投影。
    assert_eq!(
        n.actions,
        vec![
            "组队", "交易", "好友", "跟随", "资料", "私聊", "属性", "装备", "帮派", "看摊",
        ]
    );
    assert!(s.actions_sent().is_empty(), "开窗不发服务器");
}

#[test]
fn nearby_and_team_replace_the_same_original_right_dock() {
    let mut s = sim();
    s.dispatch("open:Nearby");
    assert!(s.view().windows_open.contains(&WindowId::Nearby));
    s.dispatch("open:Team");
    let view = s.view();
    assert!(view.windows_open.contains(&WindowId::Team));
    assert!(!view.windows_open.contains(&WindowId::Nearby));
    s.dispatch("open:Nearby");
    let view = s.view();
    assert!(view.windows_open.contains(&WindowId::Nearby));
    assert!(!view.windows_open.contains(&WindowId::Team));
}

#[test]
fn select_row_marks_selected() {
    let mut s = sim();
    s.dispatch("open:Nearby");
    s.dispatch("nearrow:2");
    let n = s.view().nearby.unwrap();
    assert_eq!(n.selected, 2);
    assert!(n.players[2].selected);
    assert!(!n.players[0].selected);
}

#[test]
fn social_actions_target_selected_player() {
    let mut s = sim();
    s.dispatch("open:Nearby");
    s.dispatch("nearrow:1"); // 任盈盈
    s.clear_sent();

    s.dispatch("social:组队");
    s.dispatch("social:交易");
    s.dispatch("social:好友");

    assert_eq!(s.verbs_sent(), vec!["teaminvite", "tradereq", "friendadd"]);
    // 每个动作都带选中行 idx=1
    for action in s.actions_sent() {
        let xlqy_core::ServerAction::Act { idx, .. } = action else {
            panic!("nearby action must use the routed action boundary")
        };
        assert_eq!(*idx, 1);
    }
}

#[test]
fn whisper_aims_the_chat_box_at_the_selected_player() {
    // Arrange
    let player = |name: &str| Entity {
        kind: "player".into(),
        name: name.into(),
        ..Default::default()
    };
    let mut world = WorldSnapshot::default();
    world.entities = vec![player("风清扬"), player("任盈盈")];
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Nearby));
    reduce(&mut model, UiEvent::SelectNearby(1));

    // Act
    let sent = reduce_with_world(&mut model, UiEvent::Social(SocialAct::Whisper), &world);

    // Assert: nothing for the server; the next line goes to him.
    assert_eq!(sent, []);
    assert_eq!(model.chat_target, "任盈盈");
    assert_eq!(model.chat_channel, ChatChannel::Private);
    assert_eq!(model.chat_focus, ChatFocus::Draft);
}

#[test]
fn nearby_players_are_derived_from_visible_typed_player_entities() {
    let mut world = WorldSnapshot::default();
    world.char.name = "本地玩家".into();
    world.entities.extend([
        Entity {
            id: "entity/player/remote".into(),
            name: "远端玩家".into(),
            kind: "player".into(),
            level: 90,
            profession: "道家".into(),
            ..Default::default()
        },
        Entity {
            id: "entity/player/local".into(),
            name: "本地玩家".into(),
            kind: "player".into(),
            ..Default::default()
        },
        Entity {
            id: "entity/npc/vendor".into(),
            name: "商人".into(),
            kind: "npc".into(),
            ..Default::default()
        },
    ]);
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Nearby));

    let view = build_view(&model, &world);
    let nearby = view.nearby.expect("nearby window projection");
    assert_eq!(nearby.players.len(), 1);
    assert_eq!(nearby.players[0].name, "远端玩家");
    assert_eq!(nearby.players[0].level, 90);
    assert_eq!(nearby.players[0].prof, "道家");
}

/// Source KmTeam::Update (Team.cpp:234-254) fills the team window's left
/// m_MpcList from the map's players in or out of a team, and 邀请加入
/// (Team.cpp:63-70) invites the selected row.
#[test]
fn team_window_lists_map_players_for_inviting_while_in_a_team() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.char.name = "队长".into();
    world.team.leader = "队长".into();
    world.team.is_leader = true;
    world.team.members = vec![xlqy_core::TeamMember {
        name: "队长".into(),
        is_leader: true,
        ..Default::default()
    }];
    world.entities.extend([
        Entity {
            id: "entity/player/a".into(),
            name: "路人甲".into(),
            kind: "player".into(),
            ..Default::default()
        },
        Entity {
            id: "entity/player/b".into(),
            name: "路人乙".into(),
            kind: "player".into(),
            ..Default::default()
        },
    ]);
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Team));
    reduce(&mut model, UiEvent::SelectNearby(1));

    // Act
    let team = build_view(&model, &world)
        .team
        .expect("team window projection");
    let mut out = reduce(&mut model, UiEvent::TeamAction(xlqy_core::TeamAct::Invite));

    // Assert
    let names: Vec<_> = team
        .nearby
        .iter()
        .map(|player| player.name.as_str())
        .collect();
    assert_eq!(names, ["路人甲", "路人乙"]);
    assert!(team.nearby[1].selected);
    let action = out.pop().expect("invite action");
    let xlqy_core::ServerAction::Act { verb, idx, .. } = action else {
        panic!("team invite uses the routed action boundary")
    };
    assert_eq!((verb.as_str(), idx), ("teaminvite", 1));
}
