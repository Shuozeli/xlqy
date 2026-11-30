use super::super::is_local_death;

/// The plan's package frames in readable identity form (see `sprite::describe`).
fn frame_urls(descriptor: &Sprite, direction: Option<i64>) -> Vec<String> {
    crate::game_render::sprite::describe_all(&super::super::frame_urls(descriptor, direction))
}
use xlqy_core::{Sprite, SpriteAction};

fn sprite() -> Sprite {
    Sprite {
        frame_base: "player/taoist-female".into(),
        fw: 200.0,
        fh: 200.0,
        dirs: 8,
        extra: "cloth=1&weapon=0".into(),
        actions: vec![SpriteAction {
            name: "死亡".into(),
            frames: 10,
            dirs: 8,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn alive_prefetch_includes_all_eighty_exact_death_frames() {
    // Arrange
    let descriptor = sprite();
    // Act
    let urls = frame_urls(&descriptor, None);
    // Assert
    assert_eq!(urls.len(), 80);
    assert_eq!(
        urls[0],
        "player/taoist-female?d=0&f=0&a=死亡&cloth=1&weapon=0"
    );
    assert_eq!(
        urls[79],
        "player/taoist-female?d=7&f=9&a=死亡&cloth=1&weapon=0"
    );
    assert!(urls
        .iter()
        .all(|url| url.ends_with("&a=死亡&cloth=1&weapon=0")));
    assert_eq!(
        urls.iter().collect::<std::collections::HashSet<_>>().len(),
        80
    );
}

#[test]
fn readiness_checks_all_frames_of_normalized_current_direction() {
    // Arrange
    let descriptor = sprite();
    // Act
    let urls = frame_urls(&descriptor, Some(-1));
    // Assert
    assert_eq!(urls.len(), 10);
    assert!(urls.iter().all(|url| url.contains("d=7&")));
    assert!(urls[0].contains("&f=0&"));
    assert!(urls[9].contains("&f=9&"));
}

#[test]
fn missing_or_malformed_clips_do_not_speculate_unbounded_requests() {
    // Arrange
    let mut missing = sprite();
    missing.actions.clear();
    let mut huge = sprite();
    huge.actions[0].frames = 10_000;
    let mut invalid = sprite();
    invalid.actions[0].dirs = 900;
    // Act
    let plans = [missing, huge, invalid].map(|s| frame_urls(&s, None));
    // Assert
    assert!(plans.iter().all(Vec::is_empty));
}

#[test]
fn only_local_death_bypasses_cross_action_display_fallback() {
    // Arrange
    let inputs = [
        ("player.local", Some("死亡")),
        ("player.local", Some("跑步")),
        ("enemy/1", Some("死亡")),
        ("player/remote", Some("死亡")),
    ];
    // Act
    let guards = inputs.map(|(id, action)| is_local_death(id, action));
    // Assert
    assert_eq!(guards, [true, false, false, false]);
}
