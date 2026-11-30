//! A flying object's image reaches each server collision slice at the same
//! activation, and its BLOW replaces the fly image when that ray retires.

use super::*;

/// 天默人间: 运动 4, 速度 16, 距离 400, no 发出 image, 120 ms SEND cycle.
fn circle_fly() -> SkillVisualDeclaration {
    SkillVisualDeclaration {
        move_code: 4,
        projectile_speed: 16,
        max_distance: 400,
        send_frame_ms: 120,
        cast: None,
        ..source_move(4, true)
    }
}

fn ray(phase: u16) -> SkillPresentation {
    SkillPresentation {
        geometry_phase: phase,
        actor_x: 1_000,
        actor_y: 1_000,
        ..event(SkillPresentationKind::Released)
    }
}

fn fly_of(machine: &SkillVfxMachine, phase: u16) -> Option<&SkillVisualInstance> {
    machine
        .active()
        .iter()
        .find(|visual| visual.stage == SkillVisualStage::Fly && visual.geometry_phase == phase)
}

#[test]
fn fly_image_reaches_the_end_of_the_servers_collision_slice_each_activation() {
    // Arrange: the server checks action 10 of a ray at activation 10
    // (3 SEND + 10 - 3), i.e. 400 ms, ending at Dt = 11 * 16 - 1.
    let mut machine = SkillVfxMachine::default();
    machine.apply(&ray(24), &circle_fly(), 0);

    // Act
    let placement = fly_of(&machine, 24).unwrap().placement_at(400, no_actor);

    // Assert
    assert_eq!((placement.x, placement.y), (1_000 + 175, 1_000));
}

#[test]
fn imageless_send_delays_the_fly_image_by_one_send_cycle() {
    // Arrange
    let mut machine = SkillVfxMachine::default();

    // Act
    machine.apply(&ray(0), &circle_fly(), 0);

    // Assert
    assert_eq!(fly_of(&machine, 0).unwrap().started_at_ms, 120);
}

#[test]
fn a_ray_that_hits_stops_flying_and_blows_at_its_impact_time() {
    // Arrange
    let mut machine = SkillVfxMachine::default();
    machine.apply(&ray(24), &circle_fly(), 0);
    machine.apply(&ray(25), &circle_fly(), 0);
    let hit = SkillPresentation {
        kind: SkillPresentationKind::Retired,
        retire_x: 1_162,
        retire_y: 1_000,
        explode: true,
        ..ray(24)
    };

    // Act
    machine.apply(&hit, &circle_fly(), 400);

    // Assert: only the hitting ray is replaced by its explosion.
    assert!(fly_of(&machine, 24).is_none());
    assert!(fly_of(&machine, 25).is_some());
    let blow = machine
        .active()
        .iter()
        .find(|visual| visual.stage == SkillVisualStage::Explode)
        .unwrap();
    assert_eq!((blow.geometry_phase, blow.started_at_ms), (24, 400));
    assert_eq!((blow.origin.x, blow.origin.y), (1_162, 1_000));
}

#[test]
fn a_ray_that_reaches_its_distance_vanishes_without_a_blow() {
    // Arrange
    let mut machine = SkillVfxMachine::default();
    machine.apply(&ray(0), &circle_fly(), 0);
    let ended = SkillPresentation {
        kind: SkillPresentationKind::Retired,
        explode: false,
        ..ray(0)
    };

    // Act
    machine.apply(&ended, &circle_fly(), 1_000);

    // Assert
    assert!(machine.active().is_empty());
}
