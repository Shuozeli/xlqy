/// The plan's package frames in readable identity form (see `sprite::describe`).
fn frame_urls(descriptor: &xlqy_core::Sprite) -> Vec<String> {
    crate::game_render::sprite::describe_all(&super::frame_urls(descriptor))
}

use xlqy_core::{Sprite, SpriteAction};

fn actor() -> Sprite {
    Sprite {
        frame_base: "player/mage-female".into(),
        fw: 320.0,
        fh: 240.0,
        dirs: 8,
        extra: "cloth=1&weapon=0".into(),
        actions: vec![SpriteAction {
            name: "打坐".into(),
            frames: 1,
            dirs: 8,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn sitting_prepares_exactly_one_pose_in_all_eight_directions() {
    // Arrange
    let descriptor = actor();
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert_eq!(urls.len(), 8);
    for (direction, url) in urls.iter().enumerate() {
        assert!(url.contains(&format!("d={direction}&f=0&")));
        assert!(url.ends_with("&a=打坐&cloth=1&weapon=0"));
    }
}

#[test]
fn malformed_or_missing_sitting_does_not_create_speculative_requests() {
    // Arrange
    let mut descriptor = actor();
    descriptor.actions[0].frames = 10;
    // Act
    let urls = frame_urls(&descriptor);
    // Assert
    assert!(urls.is_empty());
}

#[test]
fn changed_equipment_changes_sitting_identity() {
    // Arrange
    let before = frame_urls(&actor());
    let descriptor = Sprite {
        extra: "cloth=2&weapon=3".into(),
        ..actor()
    };
    // Act
    let after = frame_urls(&descriptor);
    // Assert
    assert_eq!(after.len(), 8);
    assert!(after.iter().all(|url| !before.contains(url)));
}
