use super::*;

fn released_stages(declaration: &SkillVisualDeclaration) -> Vec<SkillVisualInstance> {
    let mut machine = SkillVfxMachine::default();
    machine.apply(&event(SkillPresentationKind::Released), declaration, 0);
    machine.active().to_vec()
}

#[test]
fn objects_without_a_source_move_state_never_paint_their_fly_clip() {
    // Arrange: FIXED, LOCK, wall and SECTOR go SEND -> BLOW.
    let codes = [16, 12, 30, 26, 29];

    // Act
    let stages = codes.map(|code| {
        released_stages(&source_move(code, false))
            .iter()
            .map(|visual| visual.stage)
            .collect::<Vec<_>>()
    });

    // Assert
    for stages in stages {
        assert_eq!(stages, [SkillVisualStage::Cast, SkillVisualStage::Explode]);
    }
}

#[test]
fn owner_fly_stays_on_its_anchor_instead_of_travelling_to_the_target() {
    // Arrange
    let declaration = source_move(17, false);

    // Act
    let fly = released_stages(&declaration)
        .into_iter()
        .find(|visual| visual.stage == SkillVisualStage::Fly)
        .unwrap();

    // Assert
    assert_eq!(
        fly.placement_at(10_000, no_actor),
        SkillVisualPlacement {
            x: 100,
            y: 216,
            lift: 0
        }
    );
}

#[test]
fn non_offensive_owner_explodes_on_its_owner_not_the_target() {
    // Arrange
    let mut declaration = source_move(0, false);
    declaration.cast = None;
    let mut released = event(SkillPresentationKind::Released);
    released.target_id.clear();
    let mut machine = SkillVfxMachine::default();

    // Act
    machine.apply(&released, &declaration, 0);

    // Assert
    let explode = machine
        .active()
        .iter()
        .find(|visual| visual.stage == SkillVisualStage::Explode)
        .unwrap();
    assert_eq!(explode.origin, point(100, 216));
    assert_eq!(
        explode.motion,
        SkillVisualMotion::Actor {
            actor_id: "player/one".into(),
            offset_y: 16
        }
    );
}

#[test]
fn projectile_blow_plays_every_explode_frame_as_one_direction() {
    // Arrange: MagicBlow sets m_DirNum = 1, m_Dir = 0.
    let mut machine = SkillVfxMachine::default();

    // Act
    machine.apply(&event(SkillPresentationKind::Retired), &projectile(), 0);

    // Assert
    assert!(machine.active()[0].single_direction);
    assert_eq!(machine.active()[0].duration_ms, 48 * 40);
}

#[test]
fn owner_blow_keeps_its_directional_explode_rows() {
    // Arrange
    let mut machine = SkillVfxMachine::default();

    // Act
    machine.apply(
        &event(SkillPresentationKind::Retired),
        &source_move(0, true),
        0,
    );

    // Assert
    assert!(!machine.active()[0].single_direction);
    assert_eq!(machine.active()[0].duration_ms, 3 * 40);
}
