//! Source `KmEffect` attached with an explicit life (`KmNpc::AddEffect`).

use super::*;

/// `效果/聚气/001`: 运动 = 1 (EFFECT_TIME), fly image only.
fn gather_qi() -> SkillVisualDeclaration {
    SkillVisualDeclaration {
        skill_id: "效果/聚气/001".into(),
        offensive: false,
        projectile: true,
        move_code: 1,
        cast: None,
        fly: clip(20),
        explode: None,
        explode_all_frames: None,
        ..projectile()
    }
}

fn timed_effect(duration_ms: u32) -> SkillPresentation {
    SkillPresentation {
        cast_id: "item-prepare/少侠/1".into(),
        skill_id: "效果/聚气/001".into(),
        duration_ms,
        ..event(SkillPresentationKind::ActorEffect)
    }
}

#[test]
fn an_explicit_life_loops_the_time_effect_until_it_expires() {
    // Arrange
    let mut machine = SkillVfxMachine::default();

    // Act
    machine.apply(&timed_effect(4_000), &gather_qi(), 1_000);

    // Assert
    assert_eq!(machine.active().len(), 1);
    assert_eq!(
        machine.active()[0].playback,
        SkillVisualPlayback::LoopUntilExpired
    );
    machine.advance_to(4_999);
    assert_eq!(machine.active().len(), 1);
    machine.advance_to(5_000);
    assert!(machine.active().is_empty());
}

#[test]
fn an_actor_effect_without_a_life_still_plays_once() {
    // Arrange
    let mut machine = SkillVfxMachine::default();

    // Act
    machine.apply(&timed_effect(0), &gather_qi(), 1_000);

    // Assert
    assert_eq!(machine.active()[0].playback, SkillVisualPlayback::Once);
    assert_eq!(machine.active()[0].duration_ms, 20 * 40);
}

#[test]
fn cancellation_deletes_only_the_matching_attached_effect() {
    // Arrange
    let mut machine = SkillVfxMachine::default();
    let declaration = gather_qi();
    machine.apply(&timed_effect(4_000), &declaration, 1_000);
    let other = SkillPresentation {
        cast_id: "item-prepare/同伴/1".into(),
        ..timed_effect(4_000)
    };
    machine.apply(&other, &declaration, 1_000);
    let cancel = SkillPresentation {
        kind: SkillPresentationKind::Cancelled,
        ..timed_effect(0)
    };

    // Act
    machine.apply(&cancel, &declaration, 2_000);

    // Assert
    assert_eq!(machine.active().len(), 1);
    assert_eq!(machine.active()[0].cast_id, "item-prepare/同伴/1");
}

/// `效果/升级/001` has no `跟随` key, so `KmEffect::Activate` follows.
fn level_up_effect(follow_owner: bool) -> SkillVisualDeclaration {
    SkillVisualDeclaration {
        skill_id: "效果/升级/001".into(),
        move_code: 0,
        follow_owner,
        ..gather_qi()
    }
}

fn pet_level_effect() -> SkillPresentation {
    SkillPresentation {
        cast_id: "pet-level-up/1".into(),
        actor_id: "entity/pet/小白".into(),
        skill_id: "效果/升级/001".into(),
        ..event(SkillPresentationKind::ActorEffect)
    }
}

#[test]
fn a_following_actor_effect_is_drawn_on_its_moving_owner() {
    // Arrange
    let mut machine = SkillVfxMachine::default();
    machine.apply(&pet_level_effect(), &level_up_effect(true), 1_000);
    let visual = &machine.active()[0];

    // Act
    let placement = visual.placement_at(1_200, |id| {
        (id == "entity/pet/小白").then_some(point(420, 380))
    });

    // Assert
    assert_eq!(
        visual.motion,
        SkillVisualMotion::Actor {
            actor_id: "entity/pet/小白".into(),
            offset_y: 0
        }
    );
    assert_eq!((placement.x, placement.y, placement.lift), (420, 380, 0));
}

#[test]
fn a_following_actor_effect_falls_back_to_the_event_point_without_its_owner() {
    // Arrange
    let mut machine = SkillVfxMachine::default();
    machine.apply(&pet_level_effect(), &level_up_effect(true), 1_000);

    // Act
    let placement = machine.active()[0].placement_at(1_200, no_actor);

    // Assert
    assert_eq!((placement.x, placement.y), (100, 200));
}

#[test]
fn a_non_following_actor_effect_stays_where_it_started() {
    // Arrange: fireworks and item effects declare 跟随=0.
    let mut machine = SkillVfxMachine::default();
    machine.apply(&pet_level_effect(), &level_up_effect(false), 1_000);

    // Act
    let placement = machine.active()[0].placement_at(1_200, |_| Some(point(420, 380)));

    // Assert
    assert_eq!((placement.x, placement.y), (100, 200));
}

#[test]
fn timed_actor_effect_uses_declared_duration_seconds_when_event_duration_is_zero() {
    let mut machine = SkillVfxMachine::default();
    let declaration = SkillVisualDeclaration {
        skill_id: "效果/结婚/005".into(),
        move_code: 1,
        duration_seconds: 7,
        ground_offset: 16,
        ..gather_qi()
    };

    machine.apply(&timed_effect(0), &declaration, 1_000);

    assert_eq!(machine.active().len(), 1);
    assert_eq!(
        machine.active()[0].playback,
        SkillVisualPlayback::LoopUntilExpired
    );
    assert_eq!(machine.active()[0].duration_ms, 7_000);
    assert_eq!(
        machine.active()[0].actor_effect_layer,
        Some(ActorEffectLayer {
            owner_id: "player/one".into(),
            behind: false,
        })
    );
    machine.advance_to(7_999);
    assert_eq!(machine.active().len(), 1);
    machine.advance_to(8_000);
    assert!(machine.active().is_empty());
}

#[test]
fn behind_owner_actor_effect_records_behind_layer_and_stays_grounded() {
    let mut machine = SkillVfxMachine::default();
    let declaration = SkillVisualDeclaration {
        skill_id: "效果/出生/001下".into(),
        move_code: 0,
        ground_offset: 0,
        follow_owner: true,
        ..gather_qi()
    };

    machine.apply(&pet_level_effect(), &declaration, 1_000);

    let visual = &machine.active()[0];
    assert_eq!(
        visual.actor_effect_layer,
        Some(ActorEffectLayer {
            owner_id: "entity/pet/小白".into(),
            behind: true,
        })
    );
    let placed = visual.placement_with_lift_at(1_100, |_| Some((point(300, 400), 60)));
    assert_eq!((placed.x, placed.y, placed.lift), (300, 400, 0));
}

#[test]
fn release_clears_matching_gather_actor_effect_for_cast() {
    let mut machine = SkillVfxMachine::default();
    let gather_event = SkillPresentation {
        cast_id: "cast-1".into(),
        skill_id: "效果/聚气/001".into(),
        duration_ms: 2_000,
        ..event(SkillPresentationKind::ActorEffect)
    };
    machine.apply(&gather_event, &gather_qi(), 1_000);
    assert_eq!(machine.active().len(), 1);

    let mut release = event(SkillPresentationKind::Released);
    release.geometry_phase = 3;
    machine.apply(&release, &projectile(), 1_500);

    assert!(
        machine
            .active()
            .iter()
            .all(|visual| visual.skill_id != "效果/聚气/001"),
        "gather effect should be removed when cast releases"
    );
}
