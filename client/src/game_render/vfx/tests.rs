use super::*;
use bevy::sprite::Anchor;
use xlqy_core::{SkillPresentation, SkillPresentationKind};

fn released_event(actor_id: &str) -> SkillPresentation {
    SkillPresentation {
        kind: SkillPresentationKind::Released,
        cast_id: "cast-1".into(),
        geometry_seed: String::new(),
        actor_id: actor_id.into(),
        target_id: "entity/enemy/1".into(),
        skill_id: "道家/符术/001".into(),
        level: 1,
        actor_x: 100,
        actor_y: 100,
        target_x: 200,
        target_y: 150,
        direction: 7,
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: "trial".into(),
        timer_carry: 0,
        duration_ms: 0,
    }
}

#[test]
fn authoritative_local_spell_direction_overrides_the_previous_run_facing() {
    // Arrange: the owner approached from direction 5, but the accepted
    // source spell is released toward direction 7.
    let event = released_event("entity/player/hero");

    // Act
    let actual = local_spell_facing(&event, "entity/player/hero");

    // Assert
    assert_eq!(actual, Some(crate::source_direction_vector(7)));
}

#[test]
fn remote_spell_direction_does_not_change_the_local_facing() {
    // Arrange
    let event = released_event("entity/player/another-player");

    // Act
    let actual = local_spell_facing(&event, "entity/player/hero");

    // Assert
    assert_eq!(actual, None);
}

#[test]
fn cancelled_local_spell_does_not_change_the_local_facing() {
    // Arrange
    let mut event = released_event("entity/player/hero");
    event.kind = SkillPresentationKind::Cancelled;

    // Act
    let actual = local_spell_facing(&event, "entity/player/hero");

    // Assert
    assert_eq!(actual, None);
}

#[test]
fn effect_anchor_puts_the_source_centre_point_on_the_ground() {
    // Arrange: 天降怒雷 explode stage (assets/skills/manifest.json).
    let stage = super::StageGeometry {
        width: Some(520.0),
        height: Some(500.0),
        center_x: Some(260.0),
        center_y: Some(421.0),
        ..Default::default()
    };

    // Act
    let anchor = source_anchor(&stage);

    // Assert: horizontally centred, 171 px of the frame below the middle.
    assert!((anchor.0.x - 0.0).abs() < 1e-6);
    assert!((anchor.0.y - (0.5 - 421.0 / 500.0)).abs() < 1e-6);
}

#[test]
fn effect_anchor_without_a_centre_point_stays_centred() {
    // Arrange
    let stage = super::StageGeometry {
        width: Some(320.0),
        height: Some(240.0),
        ..Default::default()
    };

    // Act
    let anchor = source_anchor(&stage);

    // Assert
    assert_eq!(anchor, Anchor::CENTER);
}
