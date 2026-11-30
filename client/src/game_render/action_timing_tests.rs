use super::*;

#[test]
fn original_attack_has_an_exact_twenty_ms_snapshot() {
    // Arrange
    let sprite = crate::ui::Sprite {
        actions: vec![crate::ui::SpriteAction {
            name: "攻01".into(),
            frames: 10,
            frame_ms: 80,
            first_frame_offset_y_by_direction: Vec::new(),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Act
    let actual = (0..=800)
        .step_by(20)
        .map(|time| source_actor_action_frame(Some(&sprite), "攻01", time))
        .collect::<Vec<_>>();
    let expected = (0..10)
        .flat_map(|frame| std::iter::repeat_n(Some(frame), 4))
        .chain([None])
        .collect::<Vec<_>>();

    // Assert
    assert_eq!(actual, expected);
}

#[test]
fn original_resource_action_loops_for_the_entire_preparation() {
    // Arrange
    let sprite = crate::ui::Sprite {
        actions: vec![crate::ui::SpriteAction {
            name: "采矿".into(),
            frames: 10,
            frame_ms: 80,
            first_frame_offset_y_by_direction: Vec::new(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut preparation = crate::preparation_lifecycle::CastPreparation {
        active: Some(crate::preparation_lifecycle::ActiveCastPreparation {
            cast_id: "resource/生活/挖矿/ore".into(),
            skill_id: "生活/挖矿".into(),
            skill_name: "采矿".into(),
            actor_action: "采矿".into(),
            started_at_ms: 1_000,
            duration_ms: 5_000,
        }),
        actor_animation: Default::default(),
    };

    // Act
    let frames = [1_000, 1_720, 1_800, 5_800]
        .map(|now_ms| preparation_actor_frame(Some(&sprite), &mut preparation, now_ms));

    // Assert
    assert_eq!(
        frames.map(|frame| frame.map(|frame| (frame.action_name, frame.frame, frame.phase))),
        [
            Some(("采矿".into(), 0, "resource-loop")),
            Some(("采矿".into(), 9, "resource-loop")),
            Some(("采矿".into(), 0, "resource-loop")),
            Some(("采矿".into(), 0, "resource-loop")),
        ]
    );
}

#[test]
fn released_spell_tail_renders_after_preparation_state_is_cleared() {
    // Arrange: delayed preparation held at N-4, then released cleanly into N-3..N-1.
    let sprite = crate::ui::Sprite {
        actions: vec![crate::ui::SpriteAction {
            name: "法术".into(),
            frames: 10,
            frame_ms: 100,
            first_frame_offset_y_by_direction: Vec::new(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut preparation = crate::preparation_lifecycle::CastPreparation::default();
    preparation.actor_animation.prepare("cast-1", 0);
    preparation.actor_animation.release("cast-1", 1_000);

    // Act
    let frames = [1_000, 1_100, 1_200, 1_300]
        .map(|now_ms| preparation_actor_frame(Some(&sprite), &mut preparation, now_ms));

    // Assert
    assert_eq!(
        frames.map(|frame| frame.map(|frame| (frame.action_name, frame.frame, frame.phase))),
        [
            Some(("法术".into(), 7, "release-tail")),
            Some(("法术".into(), 8, "release-tail")),
            Some(("法术".into(), 9, "release-tail")),
            None,
        ]
    );
}

#[test]
fn source_death_action_plays_once_and_holds_its_corpse_frame() {
    // Arrange
    let sprite = crate::ui::Sprite {
        actions: vec![crate::ui::SpriteAction {
            name: "死亡".into(),
            frames: 3,
            frame_ms: 80,
            first_frame_offset_y_by_direction: Vec::new(),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Act
    let frames = [0, 79, 80, 159, 160, 239, 240, 10_000]
        .map(|time| source_actor_action_frame_held(Some(&sprite), "死亡", time));

    // Assert
    assert_eq!(
        frames,
        [
            Some(0),
            Some(0),
            Some(1),
            Some(1),
            Some(2),
            Some(2),
            Some(2),
            Some(2)
        ]
    );
}

#[test]
fn actor_state_timeline_restarts_only_when_state_changes() {
    // Arrange
    let mut registry = WorldVisualRegistry::default();

    // Act
    let phases = [
        registry.actor_state_phase_ms("enemy/1", 0, 1_000),
        registry.actor_state_phase_ms("enemy/1", 0, 1_120),
        registry.actor_state_phase_ms("enemy/1", 8, 1_200),
        registry.actor_state_phase_ms("enemy/1", 8, 1_360),
    ];

    // Assert
    assert_eq!(phases, [0, 120, 0, 160]);
}

#[test]
fn reused_actor_id_restarts_death_timeline_after_a_live_snapshot() {
    // Arrange
    let mut registry = WorldVisualRegistry::default();

    // Act
    let phases = [
        registry.actor_state_phase_ms("enemy/reused", 8, 1_000),
        registry.actor_state_phase_ms("enemy/reused", 8, 1_800),
        registry.actor_state_phase_ms("enemy/reused", 0, 2_000),
        registry.actor_state_phase_ms("enemy/reused", 8, 2_100),
    ];

    // Assert
    assert_eq!(phases, [0, 800, 0, 0]);
}

#[test]
fn warrior_ultimate_action_selects_ultimate_clip_and_falls_back_when_absent() {
    let warrior_sprite = crate::ui::Sprite {
        actions: vec![
            crate::ui::SpriteAction {
                name: "法术".into(),
                frames: 10,
                frame_ms: 80,
                ..Default::default()
            },
            crate::ui::SpriteAction {
                name: "ultimate-03".into(),
                frames: 12,
                frame_ms: 80,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mage_sprite = crate::ui::Sprite {
        actions: vec![crate::ui::SpriteAction {
            name: "法术".into(),
            frames: 10,
            frame_ms: 80,
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut prep = crate::preparation_lifecycle::CastPreparation::default();
    prep.actor_animation
        .release_action("cast-ult", Some("ultimate-03"), 1_000);
    let hit = preparation_actor_frame(Some(&warrior_sprite), &mut prep, 1_880).unwrap();
    assert_eq!(hit.action_name, "ultimate-03");
    assert_eq!(hit.frame, 11);

    let mut fallback_prep = crate::preparation_lifecycle::CastPreparation::default();
    fallback_prep
        .actor_animation
        .release_action("cast-ult-2", Some("ultimate-03"), 1_000);
    let fallback = preparation_actor_frame(Some(&mage_sprite), &mut fallback_prep, 1_080).unwrap();
    assert_eq!(fallback.action_name, "法术");
    assert_eq!(fallback.frame, 1);
}
