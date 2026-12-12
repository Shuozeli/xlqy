//! `KmObj::PtInObj` frame boxes: the whole drawn frame is clickable.

use super::{hover_target_for_world, ActorFrame, ActorFrames};
use bevy::prelude::Vec2;

/// Camera that puts world (1000, 1000) at source (400, 300).
const CAMERA: Vec2 = Vec2::new(1000.0, 1000.0);

fn monster() -> crate::ui::Entity {
    crate::ui::Entity {
        id: "enemy/1".into(),
        kind: "enemy".into(),
        name: "树妖".into(),
        interaction: crate::ui::EntityInteraction::PassiveAttack,
        hp: 100,
        hp_max: 100,
        x: 1000,
        y: 1000,
        ..Default::default()
    }
}

fn world() -> crate::ui::WorldSnapshot {
    crate::ui::WorldSnapshot {
        entities: vec![monster()],
        ..Default::default()
    }
}

/// A 100 x 140 frame standing on the feet, a little right of centre.
fn frames() -> ActorFrames {
    let mut frames = ActorFrames::default();
    frames.insert(
        "enemy/1",
        ActorFrame {
            feet: Vec2::new(1000.0, 1000.0),
            min: Vec2::new(-46.0, -136.0),
            max: Vec2::new(54.0, 4.0),
        },
    );
    frames
}

fn pick(frames: &ActorFrames, x: f32, y: f32) -> Option<String> {
    let world = world();
    hover_target_for_world(&world, frames, CAMERA, x, y).map(|entity| entity.id.clone())
}

#[test]
fn clicking_the_body_selects_the_monster() {
    // Arrange
    let frames = frames();

    // Act: 40 px right of the feet line, 60 px up (outside the 40 x 80 box).
    let picked = pick(&frames, 440.0, 240.0);

    // Assert
    assert_eq!(picked.as_deref(), Some("enemy/1"));
}

#[test]
fn clicking_the_head_selects_the_monster() {
    // Arrange
    let frames = frames();

    // Act: 125 px above the feet.
    let picked = pick(&frames, 400.0, 175.0);

    // Assert
    assert_eq!(picked.as_deref(), Some("enemy/1"));
}

#[test]
fn clicking_the_feet_selects_the_monster() {
    // Arrange
    let frames = frames();

    // Act: 2 px below the feet, still inside the drawn shadow/feet rows.
    let picked = pick(&frames, 400.0, 302.0);

    // Assert
    assert_eq!(picked.as_deref(), Some("enemy/1"));
}

#[test]
fn clicking_empty_space_beside_the_frame_selects_nothing() {
    // Arrange
    let frames = frames();

    // Act: 60 px left of the feet (the frame starts 46 px left).
    let picked = pick(&frames, 340.0, 260.0);

    // Assert
    assert_eq!(picked, None);
}

#[test]
fn clicking_empty_space_above_the_frame_selects_nothing() {
    // Arrange: the name strip of "树妖" is 24 px wide, 12 px tall.
    let frames = frames();

    // Act: 30 px right of centre, above the frame top (y = 164).
    let picked = pick(&frames, 430.0, 158.0);

    // Assert
    assert_eq!(picked, None);
}

#[test]
fn the_name_strip_sits_on_the_frame_top() {
    // Arrange
    let frames = frames();

    // Act: inside the 12 px strip above the frame top (164 - 12 .. 164).
    let picked = pick(&frames, 400.0, 158.0);

    // Assert
    assert_eq!(picked.as_deref(), Some("enemy/1"));
}

#[test]
fn the_box_follows_where_the_actor_was_drawn() {
    // Arrange: drawn 30 px right of the snapshot point while walking.
    let mut frames = frames();
    frames.insert(
        "enemy/1",
        ActorFrame {
            feet: Vec2::new(1030.0, 1000.0),
            min: Vec2::new(-20.0, -60.0),
            max: Vec2::new(20.0, 0.0),
        },
    );

    // Act
    let picked = pick(&frames, 445.0, 270.0);

    // Assert
    assert_eq!(picked.as_deref(), Some("enemy/1"));
}

#[test]
fn without_a_drawn_frame_the_source_40_by_80_box_applies() {
    // Arrange
    let frames = ActorFrames::default();

    // Act
    let body = pick(&frames, 410.0, 260.0);
    let head = pick(&frames, 400.0, 205.0);

    // Assert: `m_X - 20 .. m_X + 20`, `m_Y - 80 .. m_Y`.
    assert_eq!(body.as_deref(), Some("enemy/1"));
    assert_eq!(head, None);
}
