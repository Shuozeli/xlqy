use super::*;
use xlqy_core::SpriteAction;

const FRAMES: i64 = 10;

fn sprite(base: &str, actions: &[&str]) -> Sprite {
    Sprite {
        frame_base: base.into(),
        fw: 320.0,
        fh: 240.0,
        dirs: 8,
        frames: FRAMES,
        extra: "cloth=7&weapon=7".into(),
        actions: actions
            .iter()
            .map(|name| SpriteAction {
                name: (*name).into(),
                dirs: 8,
                frames: FRAMES,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn character() -> CharSnap {
    CharSnap {
        sprite: Some(sprite(
            "player/taoist-female",
            &["站立", "跑步", "攻01", "攻02", "法术", "跳跃", "死亡"],
        )),
        mount_sprite: Some(sprite("mount/道士-5-女", &["骑站", "骑行"])),
        ..Default::default()
    }
}

fn count(urls: &[String], action: &str) -> usize {
    crate::game_render::sprite::describe_all(urls)
        .iter()
        .filter(|url| match action {
            // The default player action carries no `&a=` segment.
            "站立" => url.starts_with("player/") && !url.contains("&a="),
            _ => url.contains(&format!("&a={action}")),
        })
        .count()
}

#[test]
fn on_foot_plan_covers_every_direction_of_stand_run_spell_attacks_and_jump() {
    // Arrange
    let character = character();

    // Act
    let urls = plan(&character);

    // Assert
    for action in ["站立", "跑步", "法术", "攻01", "攻02", "跳跃"] {
        assert_eq!(count(&urls, action), 8 * 10, "{action}");
    }
    assert_eq!(urls.len(), MAX_WARM_FRAMES);
    assert_eq!(count(&urls, "死亡"), 0);
}

#[test]
fn mounted_plan_warms_the_mounted_stand_and_ride_clips() {
    // Arrange
    let mut character = character();
    character.mount = true;

    // Act
    let urls = plan(&character);

    // Assert
    assert_eq!(count(&urls, "骑站"), 8 * 10);
    assert_eq!(count(&urls, "骑行"), 8 * 10);
    assert_eq!(count(&urls, "跑步"), 0);
    assert_eq!(count(&urls, "跳跃"), 0);
    assert_eq!(count(&urls, "法术"), 8 * 10);
}

#[test]
fn plan_never_exceeds_the_retained_frame_bound() {
    // Arrange: 16-frame clips would make 768 warm frames.
    let mut character = character();
    if let Some(body) = character.sprite.as_mut() {
        body.frames = 16;
        for clip in &mut body.actions {
            clip.frames = 16;
        }
    }

    // Act
    let urls = plan(&character);

    // Assert
    assert_eq!(urls.len(), MAX_WARM_FRAMES);
    assert_eq!(retained_bytes(urls.len()), 480 * 320 * 240 * 4);
}

#[test]
fn equipment_change_invalidates_the_planned_appearance() {
    // Arrange
    let mut character = character();
    let appearance = Appearance::of(&character, ArtSet::Original);

    // Act
    if let Some(body) = character.sprite.as_mut() {
        body.extra = "cloth=8&weapon=7".into();
    }

    // Assert
    assert!(!appearance.matches(&character, ArtSet::Original));
}

#[test]
fn the_other_picture_set_invalidates_the_planned_appearance() {
    // Arrange
    let character = character();
    let appearance = Appearance::of(&character, ArtSet::Original);

    // Act
    let same = [ArtSet::Original, ArtSet::Enlarged].map(|art| appearance.matches(&character, art));

    // Assert
    assert_eq!(same, [true, false]);
}
