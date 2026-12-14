use super::*;

fn entity(id: &str, kind: &str, name: &str) -> xlqy_core::Entity {
    xlqy_core::Entity {
        id: id.into(),
        kind: kind.into(),
        name: name.into(),
        ..Default::default()
    }
}

fn world() -> xlqy_core::WorldSnapshot {
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.name = "我".into();
    world.entities = vec![
        entity("p/1", "player", "路人甲"),
        entity("p/2", "player", "路人乙"),
        entity("m/1", "monster", "野猪"),
    ];
    world
}

#[test]
fn ctrl_right_click_on_a_player_opens_the_popmenu_at_the_cursor() {
    // Arrange
    let world = world();

    // Act
    let menu = popmenu(
        true,
        &world,
        Some(&world.entities[1]),
        Vec2::new(412.4, 288.6),
    );

    // Assert
    assert_eq!(
        menu,
        Some(xlqy_core::PlayerMenu {
            source: xlqy_core::PlayerMenuSource::World {
                nearby_index: Some(1),
                friend: false,
            },
            name: "路人乙".into(),
            anchor: [412, 289],
        })
    );
}

#[test]
fn plain_right_click_keeps_casting() {
    // Arrange
    let world = world();

    // Act
    let menu = popmenu(false, &world, Some(&world.entities[0]), Vec2::ZERO);

    // Assert
    assert_eq!(menu, None);
}

#[test]
fn non_players_and_the_hero_do_not_open_the_popmenu() {
    // Arrange
    let world = world();
    let hero = entity("p/0", "player", "我");

    // Act
    let monster = popmenu(true, &world, Some(&world.entities[2]), Vec2::ZERO);
    let own = popmenu(true, &world, Some(&hero), Vec2::ZERO);
    let ground = popmenu(true, &world, None, Vec2::ZERO);

    // Assert
    assert_eq!((monster, own, ground), (None, None, None));
}

#[test]
fn the_menu_knows_whether_the_player_is_a_friend() {
    // Arrange
    let mut world = world();
    world.friends.push(xlqy_core::FriendRow {
        name: "路人乙".into(),
        ..Default::default()
    });

    // Act
    let friend = [0, 1].map(|index| {
        let menu = popmenu(true, &world, Some(&world.entities[index]), Vec2::ZERO);
        matches!(
            menu.map(|menu| menu.source),
            Some(xlqy_core::PlayerMenuSource::World { friend: true, .. })
        )
    });

    // Assert
    assert_eq!(friend, [false, true]);
}
