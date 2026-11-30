use super::pointer;
use crate::{Actions, QueuedAction, Walker};
use bevy::prelude::*;
use xlqy_app::{companions::CompanionCommand, ClientCommand};
use xlqy_core::WorldSnapshot;

#[test]
fn either_physical_shift_key_enqueues_only_the_typed_companion_move() {
    for key in [KeyCode::ShiftLeft, KeyCode::ShiftRight] {
        // Arrange
        let mut keys = ButtonInput::default();
        keys.press(key);
        let mut world = WorldSnapshot::default();
        world.char.map = "map".into();
        world.char.life = [100, 100];
        let mut walker = Walker::default();
        walker.pos = Vec2::new(160., 80.);
        let mut actions = Actions::default();
        // Act
        let consumed = pointer(
            &keys,
            &world,
            None,
            Vec2::new(200., 100.),
            &mut actions,
            &mut walker,
        );
        // Assert
        assert!(consumed);
        assert_eq!(walker.pos, Vec2::new(160., 80.));
        assert!(
            matches!(&actions.0[..], [QueuedAction::Typed(ClientCommand::Companion(
            CompanionCommand::Move {map_id,x:224,y:112}))] if map_id=="map")
        );
    }
}

#[test]
fn dead_owner_cannot_send_companion_order_from_pointer_adapter() {
    // Arrange
    let mut keys = ButtonInput::default();
    keys.press(KeyCode::ShiftLeft);
    let mut world = WorldSnapshot::default();
    world.char.map = "map".into();
    world.char.life = [100, 100];
    world.char.dead = true;
    let mut actions = Actions::default();
    let mut walker = Walker::default();
    // Act
    let consumed = pointer(
        &keys,
        &world,
        None,
        Vec2::new(200., 100.),
        &mut actions,
        &mut walker,
    );
    // Assert
    assert!(!consumed);
    assert!(actions.0.is_empty());
}

fn owner_with_pet() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "owner".into();
    world.char.map = "map".into();
    world.char.life = [100, 100];
    world.entities.push(xlqy_core::Entity {
        id: "entity/pet/owner".into(),
        kind: "pet".into(),
        owner_name: "owner".into(),
        hp: 100,
        state: 1,
        ..Default::default()
    });
    world
}

#[test]
fn plain_monster_click_sends_the_pet_before_the_owner_approaches() {
    // Arrange
    let world = owner_with_pet();
    let monster = xlqy_core::Entity {
        id: "entity/enemy/1".into(),
        kind: "enemy".into(),
        interaction: xlqy_core::EntityInteraction::PassiveAttack,
        hp: 100,
        state: 1,
        ..Default::default()
    };
    let mut actions = Actions::default();
    let mut walker = Walker::default();
    // Act
    let consumed = pointer(
        &ButtonInput::default(),
        &world,
        Some(&monster),
        Vec2::new(352., 80.),
        &mut actions,
        &mut walker,
    );
    // Assert: the ordinary owner approach still follows this click.
    assert!(!consumed);
    assert!(
        matches!(&actions.0[..], [QueuedAction::Typed(ClientCommand::Companion(
        CompanionCommand::CombatObject {map_id,target_id}))]
        if map_id=="map" && target_id=="entity/enemy/1")
    );
}

#[test]
fn plain_click_without_a_living_companion_sends_no_combat_object() {
    // Arrange
    let mut world = owner_with_pet();
    world.entities[0].hp = 0;
    let mut actions = Actions::default();
    let mut walker = Walker::default();
    // Act
    let consumed = pointer(
        &ButtonInput::default(),
        &world,
        None,
        Vec2::new(352., 80.),
        &mut actions,
        &mut walker,
    );
    // Assert
    assert!(!consumed);
    assert!(actions.0.is_empty());
}
