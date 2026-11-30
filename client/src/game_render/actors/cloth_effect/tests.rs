use super::placement;
use crate::ui;

fn sprite(frame_base: &str, extra: &str) -> ui::Sprite {
    ui::Sprite {
        frame_base: frame_base.into(),
        frame_ms: 160,
        extra: extra.into(),
        actions: vec![ui::SpriteAction {
            name: "跑步".into(),
            frames: 10,
            frame_ms: 80,
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn divine_clothes_aura_loops_fifteen_frames_on_the_action_clock() {
    // Arrange
    let body = sprite("player/warrior-male", "cloth=2&weapon=1&cloth_class=4");

    // Act
    let aura = placement(&body, Some("跑步"), 1.6).unwrap();

    // Assert
    // 1600 ms / 80 ms = 20 body ticks; 20 % 15 = frame 5.
    assert_eq!(aura.sheet, "player/effects/clothes-004.png");
    assert_eq!((aura.rect.min.x, aura.rect.width()), (5.0 * 300.0, 300.0));
    assert_eq!(
        (aura.center.x, aura.center.y, aura.drop_y),
        (149.0, 299.0, 0.0)
    );
}

#[test]
fn sitting_drops_the_aura_and_riding_raises_it() {
    // Arrange
    let body = sprite("player/mage-female", "cloth=1&weapon=0&cloth_class=1");
    let mount = sprite("mount/法师-2-女", "cloth=1&weapon=0&cloth_class=1");

    // Act
    let sitting = placement(&body, Some("打坐"), 0.0).unwrap();
    let riding = placement(&mount, Some("骑行"), 0.0).unwrap();

    // Assert
    assert_eq!(sitting.drop_y, 40.0);
    assert_eq!(riding.drop_y, -60.0);
}

#[test]
fn ordinary_clothes_and_non_player_actors_have_no_aura() {
    // Arrange
    let ordinary = sprite("player/warrior-male", "cloth=2&weapon=1");
    let enemy = sprite("sprite/enemies/abc", "cloth=2&weapon=1&cloth_class=4");
    let malformed = sprite("player/warrior-male", "cloth=2&weapon=1&cloth_class=9");

    // Act
    let results = [ordinary, enemy, malformed].map(|body| placement(&body, None, 3.0));

    // Assert
    assert_eq!(results, [None, None, None]);
}
