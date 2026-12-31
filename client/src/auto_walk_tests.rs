use bevy::prelude::Vec2;
use xlqy_core::wayfinding::QuestText;
use xlqy_core::WorldSnapshot;

use super::AutoWalk;
use crate::action_queue::QueuedAction;

fn world_on(map: &str) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.map = map.to_owned();
    world
}

/// The link the prologue's text gives its 韩闯.
fn prologue_link() -> xlqy_core::wayfinding::LinkTarget {
    let text = QuestText {
        quest: "序言",
        description: "巧遇故人<color=10,250,200>韩闯[30,143]</color>!",
        ..Default::default()
    };
    text.links().remove(0)
}

#[test]
fn a_name_on_this_map_starts_the_walk_without_a_word() {
    // Arrange
    let mut walk = AutoWalk::default();

    // Act
    let said = walk.go_to(&prologue_link(), &world_on("杭州城"), Vec2::new(8_300.0, 7_700.0));

    // Assert
    assert_eq!(said, None);
    let trip = walk.trip.as_ref().expect("a trip");
    assert_eq!(trip.map, "杭州城");
    let (x, y) = trip.point.expect("a place");
    assert_eq!((x as i32 / 128, y as i32 / 64), (30, 143));
}

#[test]
fn a_name_on_another_map_starts_the_walk_and_says_where_to() {
    // Arrange
    let mut walk = AutoWalk::default();

    // Act
    let said = walk.go_to(&prologue_link(), &world_on("仙霞岭"), Vec2::new(8_000.0, 8_000.0));

    // Assert
    assert_eq!(said.as_deref(), Some("前往杭州城找韩闯"));
    assert!(walk.active());
}

#[test]
fn the_players_own_command_ends_the_walk_and_a_potion_does_not() {
    for (verb, goes_on) in [("attack", false), ("talk", false), ("use", true)] {
        // Arrange
        let mut walk = AutoWalk::default();
        walk.go_to(&prologue_link(), &world_on("杭州城"), Vec2::new(8_300.0, 7_700.0));

        // Act
        walk.yield_to(&QueuedAction::Routed(verb.into(), String::new(), 0));

        // Assert
        assert_eq!(walk.active(), goes_on, "{verb}");
    }
}

#[test]
fn sitting_down_ends_the_walk_unless_the_walk_asked_for_it() {
    for (own, goes_on) in [(1, true), (0, false)] {
        // Arrange
        let mut walk = AutoWalk::default();
        walk.go_to(&prologue_link(), &world_on("杭州城"), Vec2::new(8_300.0, 7_700.0));
        walk.own = own;

        // Act
        walk.yield_to(&QueuedAction::Typed(xlqy_app::ClientCommand::Sit));

        // Assert
        assert_eq!((walk.active(), walk.own), (goes_on, 0));
    }
}

#[test]
fn a_click_on_the_ground_ends_the_walk_also_before_its_first_run() {
    let (old, clicked) = (Some(Vec2::new(5.0, 5.0)), Some(Vec2::new(900.0, 5.0)));
    for (before, assistant) in [(None, false), (old, false), (old, true)] {
        // Arrange
        let mut walk = AutoWalk::default();
        assert!(!walk.moved_otherwise(before, assistant));

        // Act
        let same = walk.moved_otherwise(before, false);
        let elsewhere = walk.moved_otherwise(clicked, false);

        // Assert
        assert_eq!((same, elsewhere), (false, true));
    }
}

#[test]
fn a_person_of_the_query_nothing_leads_to_is_said() {
    // Arrange
    let mut walk = AutoWalk::default();
    let mut world = world_on("杭州城");
    world.task_query = vec![xlqy_core::world::QueryRow {
        npc: "某人".into(),
        ..Default::default()
    }];

    // Act
    let said = walk.go_to_row(&world, 0, Vec2::ZERO);

    // Assert
    assert_eq!(said.as_deref(), Some("走不到某人那里"));
    assert!(!walk.active());
}

#[test]
fn monsters_all_over_the_map_are_outside_the_city() {
    // Arrange
    let link = QuestText { quest: "【启缘篇】消灭害虫", npc: "严老汉", ..Default::default() }
        .objective("花蝴蝶")
        .expect("a monster");
    let grid = crate::MapGrid {
        world_w: 32_000.0,
        world_h: 16_000.0,
        loaded_for: "杭州城".into(),
        ..Default::default()
    };
    let (inside, outside) = (Vec2::new(14_100.0, 9_100.0), Vec2::new(1_000.0, 1_000.0));

    // Act
    let results = [inside, outside].map(|pos| {
        let mut walk = AutoWalk::default();
        let said = walk.go_to_or_out(&link, &world_on("杭州城"), pos, &grid);
        (walk.trip.and_then(|trip| trip.point), said)
    });

    // Assert
    let [(out, None), (None, Some(said))] = results else { panic!("{results:?}") };
    let out = out.expect("a place");
    assert!(!xlqy_core::wayfinding::places::in_city("杭州城", out), "{out:?}");
    assert_eq!(said, "花蝴蝶在杭州城四处走动，请在附近找找");
}
