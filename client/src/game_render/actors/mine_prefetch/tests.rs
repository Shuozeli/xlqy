/// The plan's package frames in readable identity form (see `sprite::describe`).
fn frame_urls(descriptor: &xlqy_core::Sprite) -> Vec<String> {
    crate::game_render::sprite::describe_all(&super::frame_urls(descriptor))
}

use xlqy_core::{Sprite, SpriteAction};

fn player() -> Sprite {
    Sprite {
        frame_base: "player/mage-female".into(),
        fw: 320.0,
        fh: 240.0,
        dirs: 8,
        frames: 10,
        extra: "cloth=1&weapon=0".into(),
        actions: vec![SpriteAction {
            name: "采矿".into(),
            frames: 10,
            dirs: 8,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn prepares_eighty_exact_mining_frames_before_first_interaction() {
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
        .all(|url| url.ends_with("&a=采矿&cloth=1&weapon=0")));
}

#[test]
fn gathering_is_never_used_as_a_mining_alias() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].name = "采集".into();
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn male_and_equipment_identity_are_preserved() {
    // Arrange
    let mut descriptor = player();
    descriptor.frame_base = "player/mage-male".into();
    descriptor.extra = "cloth=2&weapon=3".into();
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert_eq!(urls.len(), 80);
    assert!(urls
        .iter()
        .all(|url| url.contains("player/mage-male?") && url.ends_with("&a=采矿&cloth=2&weapon=3")));
}

#[test]
fn invalid_frame_count_does_not_schedule_requests() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].frames = 50_000;
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn zero_frames_cannot_invent_a_mining_clip() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].frames = 0;
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn invalid_direction_count_does_not_expand_the_budget() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].dirs = 50_000;
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}
