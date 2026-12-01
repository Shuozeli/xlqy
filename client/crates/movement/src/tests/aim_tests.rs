use glam::Vec2;
use xlqy_core::{Entity, EntityInteraction, WorldSnapshot};

use crate::{auto_target, AutoTarget};

fn monster(id: &str, x: i64, y: i64) -> Entity {
    Entity {
        id: id.into(),
        kind: "enemy".into(),
        interaction: EntityInteraction::PassiveAttack,
        hp: 30,
        hp_max: 30,
        state: 1,
        x,
        y,
        ..Default::default()
    }
}

fn world(entities: Vec<Entity>) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "hero".into();
    world.char.x = 1_000;
    world.char.y = 1_000;
    world.entities = entities;
    world
}

const HERO: Vec2 = Vec2::new(1_000.0, 1_000.0);

#[test]
fn the_locked_target_wins_while_inside_the_window() {
    // Arrange
    let world = world(vec![
        monster("near", 1_050, 1_000),
        monster("locked", 1_300, 1_200),
    ]);

    // Act
    let target = auto_target(&world, Some("locked"), HERO);

    // Assert
    assert!(matches!(target, AutoTarget::Locked(entity) if entity.id == "locked"));
}

#[test]
fn a_lock_beyond_400_by_300_falls_back_to_the_nearest_hostile() {
    // Arrange
    let world = world(vec![
        monster("far-lock", 1_401, 1_000),
        monster("near", 1_100, 1_050),
    ]);

    // Act
    let target = auto_target(&world, Some("far-lock"), HERO);

    // Assert
    assert!(matches!(target, AutoTarget::Nearest(entity) if entity.id == "near"));
}

#[test]
fn the_nearest_living_hostile_in_the_window_is_chosen() {
    // Arrange
    let mut dead = monster("dead", 1_010, 1_000);
    dead.hp = 0;
    let mut npc = monster("npc", 1_020, 1_000);
    npc.kind = "npc".into();
    npc.interaction = EntityInteraction::Talk;
    let world = world(vec![
        dead,
        npc,
        monster("second", 1_200, 1_000),
        monster("first", 1_000, 1_120),
        monster("outside", 1_000, 1_301),
    ]);

    // Act
    let target = auto_target(&world, None, HERO);

    // Assert
    assert!(matches!(target, AutoTarget::Nearest(entity) if entity.id == "first"));
}

#[test]
fn nothing_hostile_in_the_window_targets_the_hero() {
    // Arrange
    let world = world(vec![monster("outside", 1_500, 1_000)]);

    // Act
    let target = auto_target(&world, None, HERO);

    // Assert
    assert_eq!(target, AutoTarget::Hero);
}

#[test]
fn the_server_combat_target_counts_as_the_lock() {
    // Arrange
    let mut world = world(vec![
        monster("near", 1_050, 1_000),
        monster("fighting", 1_200, 1_100),
    ]);
    world.combat = Some(xlqy_core::Combat {
        target_id: "fighting".into(),
        ..Default::default()
    });

    // Act
    let target = auto_target(&world, None, HERO);

    // Assert
    assert!(matches!(target, AutoTarget::Locked(entity) if entity.id == "fighting"));
}
