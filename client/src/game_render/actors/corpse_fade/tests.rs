use super::{fade, Presentation, Tracker};

const STAND: i64 = 1;
const DEAD: i64 = 8;

#[test]
fn a_live_chest_opening_fades_from_source_alpha_31_and_is_removed_after_30_ticks() {
    // Arrange
    let mut tracker = Tracker::default();
    tracker.observe("chest", STAND, true, 0);
    tracker.observe("chest", DEAD, true, 1_000);

    // Act
    let samples = [1_000, 1_040, 2_160, 2_200].map(|now| tracker.observe("chest", DEAD, true, now));

    // Assert
    assert_eq!(
        samples,
        [
            Presentation::Fading(31.0 / 32.0),
            Presentation::Fading(30.0 / 32.0),
            Presentation::Fading(2.0 / 32.0),
            Presentation::Removed,
        ]
    );
}

#[test]
fn a_chest_introduced_already_open_holds_its_opened_frame() {
    // Arrange: NM_MAP_NPC with NPC_DIE never sets the alpha flag.
    let mut tracker = Tracker::default();

    // Act
    let first = tracker.observe("chest", DEAD, true, 0);
    let later = tracker.observe("chest", DEAD, true, 60_000);

    // Assert
    assert_eq!((first, later), (Presentation::Opaque, Presentation::Opaque));
}

#[test]
fn a_persistent_corpse_never_fades() {
    // Arrange: source default 尸体=1.
    let mut tracker = Tracker::default();
    tracker.observe("wolf", STAND, false, 0);

    // Act
    let dead = tracker.observe("wolf", DEAD, false, 5_000);

    // Assert
    assert_eq!(dead, Presentation::Opaque);
}

#[test]
fn a_relived_chest_is_opaque_again_and_its_next_opening_restarts_the_fade() {
    // Arrange
    let mut tracker = Tracker::default();
    tracker.observe("chest", STAND, true, 0);
    tracker.observe("chest", DEAD, true, 10);
    tracker.observe("chest", STAND, true, 3_600_000);

    // Act
    let relived = tracker.observe("chest", STAND, true, 3_600_010);
    let reopened = tracker.observe("chest", DEAD, true, 3_700_000);

    // Assert
    assert_eq!(relived, Presentation::Opaque);
    assert_eq!(reopened, fade(0));
}

fn chest() -> crate::ui::Entity {
    crate::ui::Entity {
        id: "entity/task/土宝箱".into(),
        name: "土宝箱".into(),
        kind: "task".into(),
        state: DEAD,
        sprite: Some(crate::ui::Sprite {
            frame_base: "sprite/npcs/14a0b83ae11386ea".into(),
            fw: 100.0,
            fh: 100.0,
            dirs: 1,
            frames: 1,
            frame_ms: 160,
            corpse_fades: true,
            actions: vec![xlqy_core::SpriteAction {
                name: "死亡".into(),
                frames: 1,
                frame_ms: 160,
                frame_base: "sprite/npcs/openedlid".into(),
                fw: 100.0,
                fh: 100.0,
                dirs: 1,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn an_opened_chest_renders_its_source_death_lid_not_the_closed_sheet() {
    // Arrange
    let entity = chest();
    let action = super::super::remote_entity_action(&entity);

    // Act
    let held =
        crate::game_render::source_actor_action_frame_held(entity.sprite.as_ref(), "死亡", 10_000);
    let url = crate::game_render::sprite::frame_url_with_override(
        entity.sprite.as_ref().unwrap(),
        entity.direction,
        action,
        10.0,
        held,
    )
    .unwrap();

    // Assert
    assert_eq!((action, held), (Some("死亡"), Some(0)));
    assert!(url.contains("sprite/npcs/openedlid/"), "{url}");
    assert!(!url.contains("14a0b83ae11386ea"), "{url}");
}
