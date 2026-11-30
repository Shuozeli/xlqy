/// The plan's package frames in readable identity form (see `sprite::describe`).
fn frame_urls(descriptor: &xlqy_core::Sprite) -> Vec<String> {
    crate::game_render::sprite::describe_all(&super::frame_urls(descriptor))
}

use xlqy_core::{Sprite, SpriteAction};

fn player() -> Sprite {
    Sprite {
        frame_base: "player/taoist-male".into(),
        fw: 320.0,
        fh: 240.0,
        dirs: 8,
        frames: 10,
        extra: "cloth=1&weapon=0".into(),
        actions: vec![SpriteAction {
            name: "法术".into(),
            frames: 10,
            dirs: 8,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn idle_plan_contains_every_opening_hold_and_release_frame_in_all_directions() {
    // Arrange
    let descriptor = player();
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert_eq!(urls.len(), 80);
    for direction in 0..8 {
        for frame in 0..10 {
            assert!(urls
                .iter()
                .any(|url| url.contains(&format!("d={direction}&f={frame}&"))));
        }
    }
    assert!(urls
        .iter()
        .all(|url| url.ends_with("&a=法术&cloth=1&weapon=0")));
}

#[test]
fn absent_spell_does_not_guess_attack_or_idle_as_a_spell() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].name = "攻02".into();
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn changed_equipment_has_distinct_exact_frame_requests() {
    // Arrange
    let original = frame_urls(&player());
    let descriptor = Sprite {
        extra: "cloth=2&weapon=3".into(),
        ..player()
    };
    // Act
    let changed = frame_urls(&descriptor);
    // Assert
    assert_eq!(changed.len(), 80);
    assert!(changed.iter().all(|url| !original.contains(url)));
}

#[test]
fn invalid_frame_count_does_not_create_speculative_work() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].frames = 50_000;
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn zero_frame_count_is_rejected_instead_of_inventing_a_clip() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].frames = 0;
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn invalid_direction_count_does_not_expand_request_budget() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].dirs = 50_000;
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}
