use super::{apply_frame, MotionFrame};
use crate::{Actions, RemoteMotions, ServerTimeline, Walker};
use bevy::prelude::Vec2;
use xlqy_core::{
    ActorMotionEvent, ActorMotionPlan, ActorRunReaffirmed, MotionPlanSource, RemoteMotionPoint,
    WorldSnapshot,
};

fn world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "hero".into();
    world.char.map = "new-map".into();
    world.char.x = 100;
    world.char.y = 100;
    world
}

fn plan() -> ActorMotionPlan {
    ActorMotionPlan {
        movement_id: 2,
        actor_id: "entity/player/hero".into(),
        map_id: "new-map".into(),
        server_started_at_ms: 1000,
        from_x: 100,
        from_y: 100,
        waypoints: vec![(300, 100)],
        speed: 4,
        direction: 6,
        mounted: false,
        source: MotionPlanSource::Assistant,
        run_id: 1,
        assistant_runtime_revision: 1,
        requested_destination: None,
    }
}

fn frame(walker: &mut Walker, world: &WorldSnapshot, revision: u64, events: Vec<ActorMotionEvent>) {
    let mut timeline = ServerTimeline::default();
    timeline.0.observe(1500, 1500);
    apply_frame(
        MotionFrame {
            world,
            placement_revision: revision,
            now_ms: 1500,
            events,
        },
        walker,
        &mut RemoteMotions::default(),
        &timeline,
        &mut Actions::default(),
    );
}

#[test]
fn map_entry_and_local_plan_in_one_frame_preserve_the_new_route() {
    // Arrange
    let mut walker = Walker::from(xlqy_movement::Walker {
        last_map: "old-map".into(),
        have_pos: true,
        ..Default::default()
    });
    let world = world();
    // Act
    frame(
        &mut walker,
        &world,
        2,
        vec![ActorMotionEvent::Reset, ActorMotionEvent::Plan(plan())],
    );
    // Assert
    assert_eq!(walker.last_map, "new-map");
    assert!(
        walker.server_motion.is_some(),
        "new map plan must not be checked against old map"
    );
    assert_eq!(walker.pos, Vec2::new(200.0, 100.0));
    assert_eq!(walker.applied_placement_revision, 2);
}

#[test]
fn same_map_teleport_baseline_must_not_overwrite_a_new_plan_sample() {
    // Arrange
    let mut walker = Walker::from(xlqy_movement::Walker {
        last_map: "new-map".into(),
        have_pos: true,
        ..Default::default()
    });
    let world = world();
    // Act
    frame(
        &mut walker,
        &world,
        2,
        vec![ActorMotionEvent::Reset, ActorMotionEvent::Plan(plan())],
    );
    // Assert
    assert!(walker.server_motion.is_some());
    assert_eq!(
        walker.pos,
        Vec2::new(200.0, 100.0),
        "placement must precede the route sample"
    );
}

#[test]
fn ordinary_business_snapshot_preserves_prediction_and_pending_interaction() {
    // Arrange
    let mut walker = Walker::from(xlqy_movement::Walker {
        last_map: "new-map".into(),
        have_pos: true,
        applied_placement_revision: 2,
        pos: Vec2::new(250.0, 100.0),
        pending: Some(("talk".into(), "npc".into(), 0)),
        pending_target: Some(Vec2::new(300.0, 100.0)),
        ..Default::default()
    });
    let world = world();
    // Act
    frame(&mut walker, &world, 2, vec![]);
    // Assert
    assert_eq!(walker.pos, Vec2::new(250.0, 100.0));
    assert_eq!(walker.pending, Some(("talk".into(), "npc".into(), 0)));
    assert_eq!(walker.pending_target, Some(Vec2::new(300.0, 100.0)));
}

#[test]
fn new_placement_without_another_plan_clears_the_previous_map_route() {
    // Arrange
    let mut walker = Walker::from(xlqy_movement::Walker {
        last_map: "old-map".into(),
        have_pos: true,
        moving: true,
        server_motion: xlqy_core::ActorMotionTrack::new(plan(), 1000),
        ..Default::default()
    });
    let world = world();
    // Act
    frame(&mut walker, &world, 2, vec![]);
    // Assert
    assert!(walker.server_motion.is_none());
    assert!(!walker.moving);
    assert_eq!(walker.pos, Vec2::new(100.0, 100.0));
}

#[test]
fn placement_baselines_apply_all_eight_source_facings() {
    for direction in 0..8 {
        // Arrange: cover both cross-map and same-map teleport baselines.
        for prior_map in ["old-map", "new-map"] {
            let mut walker = Walker::from(xlqy_movement::Walker {
                last_map: prior_map.into(),
                have_pos: true,
                facing: Vec2::new(0.0, 1.0),
                ..Default::default()
            });
            let mut world = world();
            world.char.direction = Some(direction);
            // Act
            frame(&mut walker, &world, 2, vec![]);
            // Assert
            assert_eq!(walker.facing, crate::source_direction_vector(direction));
        }
    }
}

#[test]
fn business_snapshots_and_legacy_placements_do_not_invent_a_facing() {
    for (revision, direction) in [(2, Some(5)), (3, None)] {
        // Arrange
        let facing = crate::source_direction_vector(3);
        let mut walker = Walker::from(xlqy_movement::Walker {
            last_map: "new-map".into(),
            have_pos: true,
            applied_placement_revision: 2,
            facing,
            ..Default::default()
        });
        let mut world = world();
        world.char.direction = direction;
        // Act
        frame(&mut walker, &world, revision, vec![]);
        // Assert
        assert_eq!(walker.facing, facing);
    }
}

#[test]
fn business_snapshot_and_plan_keep_the_pending_npc_interaction() {
    // Arrange
    let mut walker = Walker::from(xlqy_movement::Walker {
        last_map: "new-map".into(),
        have_pos: true,
        applied_placement_revision: 2,
        pending: Some(("talk".into(), "npc".into(), 0)),
        pending_target: Some(Vec2::new(300.0, 100.0)),
        ..Default::default()
    });
    let world = world();
    // Act
    frame(&mut walker, &world, 2, vec![ActorMotionEvent::Plan(plan())]);
    // Assert
    assert!(walker.server_motion.is_some());
    assert_eq!(walker.pos, Vec2::new(200.0, 100.0));
    assert_eq!(walker.pending, Some(("talk".into(), "npc".into(), 0)));
    assert_eq!(walker.pending_target, Some(Vec2::new(300.0, 100.0)));
}

#[test]
fn accepted_reaffirm_updates_the_local_active_track_without_restarting_it() {
    // Arrange: the local owner has reached x=150 at speed 2 on movement 2.
    let mut slower = plan();
    slower.speed = 2;
    let mut walker = Walker::from(xlqy_movement::Walker {
        last_map: "new-map".into(),
        have_pos: true,
        applied_placement_revision: 2,
        server_motion: xlqy_core::ActorMotionTrack::new(slower.clone(), 1_000),
        ..Default::default()
    });
    let event = ActorRunReaffirmed {
        movement_id: slower.movement_id,
        reaffirm_seq: 1,
        actor_id: slower.actor_id,
        map_id: slower.map_id,
        server_time_ms: 1_500,
        x: 150,
        y: 100,
        dest_x: 300,
        dest_y: 100,
        speed: 4,
        run_id: slower.run_id,
        assistant_runtime_revision: slower.assistant_runtime_revision,
    };

    // Act
    frame(
        &mut walker,
        &world(),
        2,
        vec![ActorMotionEvent::Reaffirmed(event)],
    );

    // Assert
    let track = walker.server_motion.as_ref().unwrap();
    assert_eq!(track.movement_id(), 2);
    assert_eq!(
        track.sample(1_500).position,
        RemoteMotionPoint { x: 150.0, y: 100.0 }
    );
    assert_eq!(
        track.sample(1_750).position,
        RemoteMotionPoint { x: 200.0, y: 100.0 }
    );
}
