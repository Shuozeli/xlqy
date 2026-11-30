use super::*;

#[test]
fn release_then_retire_is_an_authoritative_three_stage_lifecycle() {
    // Arrange
    let mut machine = SkillVfxMachine::default();
    let declaration = projectile();
    machine.apply(&event(SkillPresentationKind::Released), &declaration, 1_000);
    let released = machine.active().to_vec();
    machine.advance_to(1_080);

    // Act
    machine.apply(&event(SkillPresentationKind::Retired), &declaration, 1_400);

    // Assert
    assert_eq!(released.len(), 2);
    assert_eq!(released[0].stage, SkillVisualStage::Cast);
    assert_eq!(released[0].started_at_ms, 1_000);
    assert_eq!(released[1].stage, SkillVisualStage::Fly);
    assert_eq!(released[1].started_at_ms, 1_080);
    assert_eq!(released[1].playback, SkillVisualPlayback::LoopUntilRetired);
    assert_eq!(machine.active().len(), 1);
    assert_eq!(machine.active()[0].stage, SkillVisualStage::Explode);
    assert_eq!(machine.active()[0].origin, point(290, 205));
    machine.advance_to(1_400 + 48 * 40);
    assert!(machine.active().is_empty());
}

#[test]
fn staggered_release_phases_each_send_their_own_object_after_the_launch_delay() {
    // Arrange: KmMagicList::OnFlyMultiTrace builds three delayed objects and
    // each draws its own SEND image once its m_Delay expires.
    let mut machine = SkillVfxMachine::default();
    let declaration = projectile();
    let first = event(SkillPresentationKind::Released);
    let mut second = first.clone();
    second.geometry_phase = 1;
    second.duration_ms = 200;
    second.actor_x = 450;
    second.target_x = 250;

    // Act
    machine.apply(&first, &declaration, 1_000);
    machine.apply(&second, &declaration, 1_000);

    // Assert
    let second_phase = machine
        .active()
        .iter()
        .filter(|visual| visual.geometry_phase == 1)
        .collect::<Vec<_>>();
    assert_eq!(machine.active().len(), 4);
    assert_eq!(second_phase[0].stage, SkillVisualStage::Cast);
    assert_eq!(second_phase[0].started_at_ms, 1_200);
    assert_eq!(second_phase[1].stage, SkillVisualStage::Fly);
    assert_eq!(second_phase[1].started_at_ms, 1_280);
    assert_eq!(second_phase[1].origin, point(450, 200));
}

#[test]
fn non_offensive_release_finishes_without_a_retirement_event() {
    // Arrange
    let mut declaration = source_move(0, false);
    declaration.owner_attached = false;
    let mut machine = SkillVfxMachine::default();
    machine.apply(&event(SkillPresentationKind::Released), &declaration, 0);
    let released = machine.active().to_vec();

    // Act
    machine.advance_to(360);

    // Assert
    assert_eq!(released.len(), 3);
    assert_eq!(released[2].stage, SkillVisualStage::Explode);
    assert_eq!(released[2].started_at_ms, 240);
    assert!(machine.active().is_empty());
}

#[test]
fn owner_area_skill_keeps_one_shot_fly_when_retirement_starts_explosion() {
    // Arrange
    let mut declaration = source_move(17, true);
    declaration.cast = None;
    let mut machine = SkillVfxMachine::default();
    machine.apply(&event(SkillPresentationKind::Released), &declaration, 0);
    let released = machine.active().to_vec();

    // Act
    machine.apply(&event(SkillPresentationKind::Retired), &declaration, 0);

    // Assert
    assert_eq!(released.len(), 1);
    assert_eq!(released[0].stage, SkillVisualStage::Fly);
    assert_eq!(released[0].playback, SkillVisualPlayback::Once);
    let stages = machine
        .active()
        .iter()
        .map(|visual| visual.stage)
        .collect::<Vec<_>>();
    assert_eq!(stages, [SkillVisualStage::Fly, SkillVisualStage::Explode]);
}

#[test]
fn actor_effect_uses_the_first_declared_source_stage_once() {
    // Arrange
    let mut declaration = projectile();
    declaration.cast = None;
    let mut machine = SkillVfxMachine::default();

    // Act
    machine.apply(&event(SkillPresentationKind::ActorEffect), &declaration, 50);

    // Assert
    assert_eq!(machine.active().len(), 1);
    assert_eq!(machine.active()[0].stage, SkillVisualStage::Fly);
    assert_eq!(machine.active()[0].playback, SkillVisualPlayback::Once);
    assert_eq!(machine.active()[0].origin, point(100, 200));
}
