/// The plan's package frames in readable identity form (see `sprite::describe`).
fn frame_urls(descriptor: &xlqy_core::Sprite, mounted: bool) -> Vec<String> {
    crate::game_render::sprite::describe_all(&super::frame_urls(descriptor, mounted))
}

use xlqy_core::{Sprite, SpriteAction};

fn player() -> Sprite {
    Sprite {
        frame_base: "player/taoist-female".into(),
        fw: 320.0,
        fh: 240.0,
        frames: 10,
        dirs: 8,
        extra: "cloth=1&weapon=0".into(),
        ..Default::default()
    }
}

#[test]
fn standing_frames_are_ready_for_every_turn_direction() {
    // Arrange
    let descriptor = player();
    // Act
    let urls = frame_urls(&descriptor, false);
    // Assert
    assert_eq!(urls.len(), 80);
    assert_eq!(urls[79], "player/taoist-female?d=7&f=9&cloth=1&weapon=0");
    assert!(urls.iter().all(|url| !url.contains("&a=")));
}

#[test]
fn mounted_idle_uses_declared_mount_clip_not_character_standing() {
    // Arrange
    let descriptor = Sprite {
        actions: vec![SpriteAction {
            name: "骑站".into(),
            frame_base: "mount/道士-1-女".into(),
            fw: 515.0,
            fh: 490.0,
            frames: 6,
            dirs: 4,
            ..Default::default()
        }],
        ..player()
    };
    // Act
    let urls = frame_urls(&descriptor, true);
    // Assert
    assert_eq!(urls.len(), 24);
    assert_eq!(urls[23], "mount/道士-1-女?d=3&f=5&a=骑站&cloth=1&weapon=0");
    assert!(urls
        .iter()
        .all(|url| url.ends_with("&a=骑站&cloth=1&weapon=0")));
}

#[test]
fn equipment_change_cannot_reuse_old_idle_urls() {
    // Arrange
    let before = frame_urls(&player(), false);
    let descriptor = Sprite {
        extra: "cloth=2&weapon=7".into(),
        ..player()
    };
    // Act
    let after = frame_urls(&descriptor, false);
    // Assert
    assert_eq!(after.len(), 80);
    assert!(after.iter().all(|url| !before.contains(url)));
}

#[test]
fn invalid_idle_descriptor_does_not_schedule_speculative_loads() {
    // Arrange
    let descriptors = [
        Sprite {
            frames: 50_000,
            ..player()
        },
        Sprite {
            dirs: 9,
            ..player()
        },
        Sprite {
            fw: f32::NAN,
            ..player()
        },
        Sprite {
            fh: 0.0,
            ..player()
        },
    ];
    // Act
    let plans: Vec<_> = descriptors.iter().map(|d| frame_urls(d, false)).collect();
    // Assert
    assert!(plans.iter().all(Vec::is_empty));
}
