/// The plan's package frames in readable identity form (see `sprite::describe`).
fn frame_urls(descriptor: &xlqy_core::Sprite, mounted: bool) -> Vec<String> {
    crate::game_render::sprite::describe_all(&super::frame_urls(descriptor, mounted))
}

use xlqy_core::{Sprite, SpriteAction};

fn mount() -> Sprite {
    Sprite {
        frame_base: "mount/法师-9-女".into(),
        fw: 515.0,
        fh: 490.0,
        dirs: 8,
        frames: 10,
        extra: "cloth=1&weapon=0".into(),
        actions: vec![SpriteAction {
            name: "骑行".into(),
            frames: 10,
            dirs: 8,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn idle_mount_plan_contains_every_moving_frame_in_every_direction() {
    // Arrange
    let descriptor = mount();
    // Act
    let urls = frame_urls(&descriptor, true);
    // Assert
    assert_eq!(urls.len(), 80);
    assert!(urls[0].contains("d=0&f=0&"));
    assert!(urls[79].contains("d=7&f=9&"));
    assert!(urls
        .iter()
        .all(|url| url.ends_with("&a=骑行&cloth=1&weapon=0")));
}

#[test]
fn missing_locomotion_does_not_prefetch_unrelated_actions() {
    // Arrange
    let descriptor = mount();
    // Act
    let urls = frame_urls(&descriptor, false);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn changed_equipment_produces_distinct_movement_requests() {
    // Arrange
    let original = frame_urls(&mount(), true);
    let descriptor = Sprite {
        extra: "cloth=2&weapon=7".into(),
        ..mount()
    };
    // Act
    let changed = frame_urls(&descriptor, true);
    // Assert
    assert_eq!(changed.len(), 80);
    assert!(changed.iter().all(|url| !original.contains(url)));
}

#[test]
fn malformed_frame_count_has_no_unbounded_prefetch() {
    // Arrange
    let mut descriptor = mount();
    descriptor.actions[0].frames = 50_000;
    // Act
    let urls = frame_urls(&descriptor, true);
    // Assert
    assert!(urls.is_empty());
}
