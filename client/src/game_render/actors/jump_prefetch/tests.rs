use xlqy_core::{Sprite, SpriteAction};

fn frame_urls(descriptor: &Sprite) -> Vec<String> {
    crate::game_render::sprite::describe_all(&super::frame_urls(descriptor))
}

fn player(action: &str) -> Sprite {
    Sprite {
        frame_base: "player/warrior-female".into(),
        fw: 320.0,
        fh: 240.0,
        dirs: 8,
        frames: 10,
        extra: "cloth=2&weapon=1".into(),
        actions: vec![SpriteAction {
            name: action.into(),
            frames: 10,
            dirs: 8,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn jump_plan_covers_every_frame_in_all_eight_directions() {
    // Arrange
    let descriptor = player("跳跃");

    // Act
    let urls = frame_urls(&descriptor);

    // Assert
    assert_eq!(urls.len(), 80);
    assert!(urls
        .iter()
        .all(|url| url.ends_with("&a=跳跃&cloth=2&weapon=1")));
}

#[test]
fn a_sprite_without_a_jump_clip_plans_nothing() {
    // Arrange
    let descriptor = player("跑步");

    // Act
    let urls = frame_urls(&descriptor);

    // Assert
    assert!(urls.is_empty());
}
