use super::*;

fn owner_buff() -> SkillVisualDeclaration {
    let mut declaration = source_move(0, false);
    declaration.status_bound = true;
    declaration.duration_seconds = 60;
    declaration.cast = None;
    declaration.explode = None;
    declaration
}

#[test]
fn owner_buff_release_waits_for_status_instead_of_a_one_shot_fly() {
    // Arrange
    let declaration = owner_buff();
    let mut machine = SkillVfxMachine::default();

    // Act
    machine.apply(&event(SkillPresentationKind::Released), &declaration, 1_000);

    // Assert
    assert!(machine.active().is_empty());
}

#[test]
fn owner_buff_fly_is_reconciled_from_status_and_follows_actor_plus_ground_offset() {
    // Arrange
    let declaration = owner_buff();
    let mut machine = SkillVfxMachine::default();
    machine.reconcile_status_effects([&declaration], "武夷山", point(100, 200), 1_020);
    let created = machine.active().to_vec();

    // Act
    machine.reconcile_status_effects([&declaration], "武夷山", point(140, 230), 2_000);

    // Assert: OnFixedAttack MAGIC_MOVE draws at owner.y + m_Pos.
    assert_eq!(created.len(), 1);
    assert_eq!(
        created[0].playback,
        SkillVisualPlayback::LoopWhileStatusActive
    );
    assert_eq!(created[0].origin, point(100, 216));
    assert_eq!(machine.active()[0].origin, point(140, 246));
    assert_eq!(machine.active()[0].started_at_ms, 1_020);
}

#[test]
fn owner_buff_fly_is_removed_when_its_status_ends() {
    // Arrange
    let declaration = owner_buff();
    let mut machine = SkillVfxMachine::default();
    machine.reconcile_status_effects([&declaration], "武夷山", point(100, 200), 1_020);

    // Act
    machine.reconcile_status_effects(std::iter::empty(), "武夷山", point(100, 200), 2_020);

    // Assert
    assert!(machine.active().is_empty());
}

#[test]
fn cast_only_owner_buff_remains_a_finite_one_shot() {
    // Arrange
    let mut declaration = owner_buff();
    declaration.fly = None;

    // Act
    let loops = declaration.loops_while_status_active();

    // Assert
    assert!(!loops);
}

#[test]
fn owner_recovery_fly_is_a_finite_release_clip_even_with_duration() {
    // Arrange
    let mut declaration = owner_buff();
    declaration.status_bound = false;
    declaration.duration_seconds = 10;
    let mut machine = SkillVfxMachine::default();
    machine.apply(&event(SkillPresentationKind::Released), &declaration, 1_000);
    let released = machine.active().to_vec();

    // Act
    machine.advance_to(1_160);

    // Assert
    assert_eq!(released.len(), 1);
    assert_eq!(released[0].stage, SkillVisualStage::Fly);
    assert_eq!(released[0].playback, SkillVisualPlayback::Once);
    assert!(machine.active().is_empty());
}

#[test]
fn remote_player_owner_buff_loops_from_release_and_inherits_owner_lift() {
    let declaration = owner_buff();
    let mut machine = SkillVfxMachine::default();
    let remote_cast = SkillPresentation {
        actor_id: "entity/player/remote".into(),
        target_id: String::new(),
        ..event(SkillPresentationKind::Released)
    };

    machine.apply_with_local_actor(
        &remote_cast,
        &declaration,
        Some("entity/player/local"),
        1_000,
    );

    assert_eq!(machine.active().len(), 1);
    let visual = &machine.active()[0];
    assert_eq!(visual.stage, SkillVisualStage::Fly);
    assert_eq!(visual.playback, SkillVisualPlayback::LoopUntilExpired);
    assert_eq!(visual.duration_ms, 60_000);
    let placed = visual.placement_with_lift_at(2_000, |id| {
        (id == "entity/player/remote").then_some((point(250, 300), 60))
    });
    assert_eq!((placed.x, placed.y, placed.lift), (250, 316, 60));
}

#[test]
fn local_reconciled_status_effect_tracks_owner_lift() {
    let declaration = owner_buff();
    let mut machine = SkillVfxMachine::default();

    machine.reconcile_status_effects_with_lift([&declaration], "武夷山", point(100, 200), 60, 1_000);
    let placed = machine.active()[0].placement_with_lift_at(1_100, |_| None);

    assert_eq!((placed.x, placed.y, placed.lift), (100, 216, 60));
}

#[test]
fn repeated_owner_buff_casts_replace_instead_of_stacking_like_on_owner() {
    let declaration = owner_buff();
    let mut machine = SkillVfxMachine::default();
    let first = SkillPresentation {
        cast_id: "buff-10".into(),
        actor_id: "entity/player/remote".into(),
        target_id: String::new(),
        ..event(SkillPresentationKind::Released)
    };
    let recast = SkillPresentation {
        cast_id: "buff-11".into(),
        ..first.clone()
    };

    machine.apply_with_local_actor(&first, &declaration, Some("entity/player/local"), 1_000);
    machine.apply_with_local_actor(&recast, &declaration, Some("entity/player/local"), 5_000);

    assert_eq!(machine.active().len(), 1);
    assert_eq!(machine.active()[0].cast_id, "buff-11");
    assert_eq!(machine.active()[0].started_at_ms, 5_000);
}
