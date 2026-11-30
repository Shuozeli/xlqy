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
        actions: ["攻01", "攻02"]
            .into_iter()
            .map(|name| SpriteAction {
                name: name.into(),
                frames: 10,
                dirs: 8,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn both_attacks_are_prepared_in_all_directions_before_first_swing() {
    // Arrange
    let descriptor = player();
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert_eq!(urls.len(), 160);
    for action in ["攻01", "攻02"] {
        for direction in 0..8 {
            for frame in 0..10 {
                assert!(urls
                    .iter()
                    .any(|url| url.contains(&format!("d={direction}&f={frame}&"))
                        && url.ends_with(&format!("&a={action}&cloth=1&weapon=0"))));
            }
        }
    }
}

#[test]
fn variant_and_equipment_identity_are_preserved() {
    // Arrange
    let mut descriptor = player();
    descriptor.frame_base = "player/warrior-female".into();
    descriptor.extra = "cloth=2&weapon=3".into();
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert_eq!(urls.len(), 160);
    assert!(urls
        .iter()
        .all(|url| url.contains("player/warrior-female?") && url.ends_with("&cloth=2&weapon=3")));
}

#[test]
fn absent_attack_is_not_invented_or_aliased() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].name = "攻击".into();
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert_eq!(urls.len(), 80);
    assert!(urls.iter().all(|url| url.contains("&a=攻02&")));
}

#[test]
fn no_attack_clips_produces_no_requests() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions.clear();
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn invalid_frames_reject_only_the_malformed_clip() {
    for frames in [0, -1, 17, 50_000] {
        // Arrange
        let mut descriptor = player();
        descriptor.actions[0].frames = frames;
        // Act
        let urls = frame_urls(&descriptor);
        // Assert
        assert_eq!(urls.len(), 80);
        assert!(urls.iter().all(|url| url.contains("&a=攻02&")));
    }
}

#[test]
fn excessive_directions_cannot_expand_budget() {
    // Arrange
    let mut descriptor = player();
    descriptor.actions[0].dirs = 50_000;
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert_eq!(urls.len(), 80);
    assert!(urls.iter().all(|url| url.contains("&a=攻02&")));
}

#[test]
fn maximum_plan_is_bounded_and_keeps_last_source_frame() {
    // Arrange
    let mut descriptor = player();
    for clip in &mut descriptor.actions {
        clip.frames = 16;
    }
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert_eq!(urls.len(), 256);
    assert!(urls
        .iter()
        .any(|url| url.contains("d=7&f=15&") && url.contains("&a=攻02&")));
}
