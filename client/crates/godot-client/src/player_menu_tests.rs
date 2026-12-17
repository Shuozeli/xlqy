use super::*;
use crate::QueuedAction;

fn person(name: &str) -> ui::Entity {
    ui::Entity {
        id: format!("entity/player/{name}"),
        kind: "player".into(),
        name: name.into(),
        hp: 100,
        hp_max: 100,
        ..Default::default()
    }
}

fn world() -> ui::WorldSnapshot {
    let mut world = ui::WorldSnapshot::default();
    world.char.name = "我".into();
    world.entities = vec![person("路人甲"), person("路人乙")];
    world
}

fn opened(world: &ui::WorldSnapshot, name: &str) -> ui::UiModel {
    let mut model = ui::UiModel::default();
    model.player_menu = PlayerMenu::for_world_player(world, name, [300, 200]);
    model
}

fn team_commands(actions: &Actions) -> Vec<&TeamCommand> {
    actions
        .0
        .iter()
        .filter_map(|action| match action {
            QueuedAction::Typed(ClientCommand::Team(command)) => Some(command),
            _ => None,
        })
        .collect()
}

#[test]
fn an_invitation_without_a_team_founds_one_first() {
    // Arrange
    let mut actions = Actions::default();

    // Act
    invite(&world(), "路人乙".into(), &mut actions);

    // Assert
    let target = "路人乙".to_owned();
    assert_eq!(
        team_commands(&actions),
        [&TeamCommand::Create, &TeamCommand::Invite { target }]
    );
}

#[test]
fn an_invitation_from_a_team_only_invites() {
    // Arrange
    let mut world = world();
    world.team.members = vec![Default::default()];
    let mut actions = Actions::default();

    // Act
    invite(&world, "路人乙".into(), &mut actions);

    // Assert
    let target = "路人乙".to_owned();
    assert_eq!(team_commands(&actions), [&TeamCommand::Invite { target }]);
}

#[test]
fn the_section_lists_what_the_desktop_menu_offers() {
    // Arrange
    let world = world();
    let model = opened(&world, "路人乙");

    // Act
    let section = project(&world, &model);

    // Assert
    let labels: Vec<_> = section["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|action| action["label"].as_str().unwrap())
        .collect();
    assert_eq!(
        labels,
        ["组队", "交易", "好友", "私聊", "属性", "装备", "帮派", "资料", "申请"]
    );
    assert_eq!(section["name"], "路人乙");
    assert_eq!(section["at"], json!([300, 200]));
    assert_eq!(section["actions"][0]["id"], "team");
}

#[test]
fn choosing_team_without_one_founds_it_and_leaves_the_invitation_to_the_shared_menu() {
    // Arrange
    let world = world();
    let mut model = opened(&world, "路人乙");
    let (mut actions, mut events) = (Actions::default(), Vec::new());

    // Act
    choose("team", &world, &mut model, &mut actions, &mut events);

    // Assert
    assert_eq!(team_commands(&actions), [&TeamCommand::Create]);
    assert!(matches!(
        events.as_slice(),
        [
            ui::UiEvent::PlayerMenuOpened(_),
            ui::UiEvent::PlayerMenuAction(PlayerMenuAction::Team)
        ]
    ));
}

#[test]
fn choosing_trade_takes_the_row_the_player_has_now() {
    // Arrange: opened on row 1, then the player before him left.
    let mut world = world();
    let mut model = opened(&world, "路人乙");
    world.entities.remove(0);
    let (mut actions, mut events) = (Actions::default(), Vec::new());

    // Act
    choose("trade", &world, &mut model, &mut actions, &mut events);

    // Assert
    let row = PlayerMenuSource::World {
        nearby_index: Some(0),
        friend: false,
    };
    assert!(matches!(
        events.as_slice(),
        [ui::UiEvent::PlayerMenuOpened(menu), ui::UiEvent::PlayerMenuAction(_)]
            if menu.source == row
    ));
}

#[test]
fn choosing_trade_with_a_player_who_left_says_so() {
    // Arrange
    let mut world = world();
    let mut model = opened(&world, "路人乙");
    world.entities.clear();
    let (mut actions, mut events) = (Actions::default(), Vec::new());

    // Act
    choose("trade", &world, &mut model, &mut actions, &mut events);

    // Assert
    assert!(events.is_empty());
    assert_eq!(model.player_menu, None);
    assert_eq!(model.chat_notice.as_deref(), Some("路人乙已经不在这里了"));
}

#[test]
fn closing_one_players_menu_keeps_the_menu_of_another() {
    // Arrange: the tap that left 路人甲's menu has opened 路人乙's.
    let world = world();
    let mut model = opened(&world, "路人乙");

    // Act
    close("路人甲", &mut model);

    // Assert
    assert!(model.player_menu.is_some());
}

#[test]
fn a_stall_and_a_hidden_or_dead_player_open_no_menu() {
    let stall = ui::Entity {
        on_sale: true,
        ..person("路人乙")
    };
    let hidden = ui::Entity {
        hidden: true,
        ..person("路人乙")
    };
    let dead = ui::Entity {
        state: 8,
        ..person("路人乙")
    };
    for entity in [stall, hidden, dead] {
        // Arrange
        let world = world();

        // Act
        let menu = for_tap(&world, &entity, [0, 0]);

        // Assert
        assert_eq!(menu, None);
    }
}

#[test]
fn only_a_friends_profile_opens_a_window() {
    for (friend, window) in [(true, "social"), (false, "")] {
        // Arrange
        let mut world = world();
        if friend {
            world.friends = vec![ui::FriendRow {
                name: "路人乙".into(),
                ..Default::default()
            }];
        }
        let model = opened(&world, "路人乙");

        // Act
        let section = project(&world, &model);

        // Assert
        assert_eq!(section["actions"][7]["id"], "profile");
        assert_eq!(section["actions"][7]["window"], window);
    }
}
