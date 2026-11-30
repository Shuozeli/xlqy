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
            name: "采集".into(),
            frames: 10,
            dirs: 8,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn plan_requests_all_eighty_exact_gather_frames() {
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
        .all(|url| url.ends_with("&a=采集&cloth=1&weapon=0")));
}

#[test]
fn missing_gather_does_not_alias_mining_or_spell() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].name = "采矿".into();
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn equipment_identity_is_part_of_every_request() {
    // Arrange
    let mut descriptor = player();
    descriptor.extra = "cloth=2&weapon=3".into();
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert_eq!(urls.len(), 80);
    assert!(urls
        .iter()
        .all(|url| url.ends_with("&a=采集&cloth=2&weapon=3")));
}

#[test]
fn huge_frame_count_cannot_expand_prefetch_budget() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].frames = 50_000;
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn missing_frames_cannot_invent_a_clip() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].frames = 0;
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn invalid_direction_count_cannot_expand_prefetch_budget() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].dirs = 50_000;
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}
