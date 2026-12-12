use super::{frame_plan_key, frame_urls};
use crate::ui::Entity;
use std::collections::HashSet;
use xlqy_core::{Sprite, SpriteAction};

fn bat(id: &str, x: i64, direction: i64) -> Entity {
    Entity {
        id: id.into(),
        kind: "enemy".into(),
        hp: 50,
        hp_max: 100,
        state: 1,
        x,
        direction,
        sprite: Some(Sprite {
            frame_base: "sprite/enemies/bat/stand".into(),
            fw: 100.0,
            fh: 80.0,
            frames: 6,
            dirs: 8,
            frame_ms: 120,
            actions: ["跑步", "攻击", "死亡"]
                .into_iter()
                .map(|name| SpriteAction {
                    name: name.into(),
                    frame_base: format!("sprite/enemies/bat/{name}"),
                    frames: 6,
                    dirs: 8,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn url_set(urls: Vec<String>) -> HashSet<String> {
    urls.into_iter().collect()
}

#[test]
fn equal_keys_plan_the_same_urls_at_any_clock() {
    // Arrange
    let entities = [bat("a", 10, 2), bat("b", 300, 5)];
    // Act
    let (early, late) = (
        frame_plan_key(&entities, (0.0, 0.0), &[]),
        frame_plan_key(&entities, (0.0, 0.0), &[]),
    );
    // Assert: the key has no clock; only the order of the URLs moves.
    assert_eq!(early, late);
    assert_eq!(
        url_set(frame_urls(&entities, (0.0, 0.0), &[], 0.0)),
        url_set(frame_urls(&entities, (0.0, 0.0), &[], 7.3)),
    );
}

#[test]
fn a_turn_changes_the_key() {
    // Arrange
    let before = [bat("a", 10, 2)];
    let after = [bat("a", 10, 3)];
    // Act
    let keys = (
        frame_plan_key(&before, (0.0, 0.0), &[]),
        frame_plan_key(&after, (0.0, 0.0), &[]),
    );
    // Assert
    assert_ne!(keys.0, keys.1);
}

#[test]
fn a_state_change_changes_the_key() {
    // Arrange
    let standing = [bat("a", 10, 2)];
    let mut running = bat("a", 10, 2);
    running.state = 2;
    // Act
    let keys = (
        frame_plan_key(&standing, (0.0, 0.0), &[]),
        frame_plan_key(&[running], (0.0, 0.0), &[]),
    );
    // Assert
    assert_ne!(keys.0, keys.1);
}

#[test]
fn leaving_the_view_changes_the_key() {
    // Arrange
    let inside = [bat("a", 10, 2)];
    let outside = [bat("a", 5_000, 2)];
    // Act
    let keys = (
        frame_plan_key(&inside, (0.0, 0.0), &[]),
        frame_plan_key(&outside, (0.0, 0.0), &[]),
    );
    // Assert
    assert_ne!(keys.0, keys.1);
}

#[test]
fn a_different_sprite_changes_the_key() {
    // Arrange
    let original = [bat("a", 10, 2)];
    let mut recoloured = bat("a", 10, 2);
    recoloured.sprite.as_mut().unwrap().extra = "tint=2".into();
    // Act
    let keys = (
        frame_plan_key(&original, (0.0, 0.0), &[]),
        frame_plan_key(&[recoloured], (0.0, 0.0), &[]),
    );
    // Assert
    assert_ne!(keys.0, keys.1);
}

#[test]
fn a_new_nearest_actor_changes_the_key() {
    // Arrange
    let one = [bat("a", 100, 2)];
    let two = [bat("a", 100, 2), bat("b", 20, 2)];
    // Act
    let keys = (
        frame_plan_key(&one, (0.0, 0.0), &[]),
        frame_plan_key(&two, (0.0, 0.0), &[]),
    );
    // Assert
    assert_ne!(keys.0, keys.1);
}

#[test]
fn a_bound_summon_changes_the_key() {
    // Arrange
    let entities = [bat("a", 10, 2)];
    let summon = bat("s", 0, 0).sprite.unwrap();
    // Act
    let keys = (
        frame_plan_key(&entities, (0.0, 0.0), &[]),
        frame_plan_key(&entities, (0.0, 0.0), &[&summon]),
    );
    // Assert
    assert_ne!(keys.0, keys.1);
}

#[test]
fn moving_without_reordering_or_leaving_the_view_keeps_the_key() {
    // Arrange
    let before = [bat("a", 10, 2), bat("b", 300, 5)];
    let after = [bat("a", 40, 2), bat("b", 290, 5)];
    // Act
    let keys = (
        frame_plan_key(&before, (0.0, 0.0), &[]),
        frame_plan_key(&after, (0.0, 0.0), &[]),
    );
    // Assert: same order, same visibility, so the same plan.
    assert_eq!(keys.0, keys.1);
    assert_eq!(
        frame_urls(&before, (0.0, 0.0), &[], 0.0),
        frame_urls(&after, (0.0, 0.0), &[], 0.0),
    );
}
