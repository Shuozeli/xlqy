use super::{configure, WorldFrameSet};
use crate::{Actions, MapGrid, RemoteMotions, RenderTimeline, ServerTimeline, Walker};
use bevy::prelude::*;
use xlqy_core::{
    ActorMotionEvent, ActorMotionPlan, ActorMotionStopped, MotionPlanSource, MotionStopReason,
    WorldSnapshot,
};

#[derive(Resource)]
struct ReceivedMotion {
    world: WorldSnapshot,
    events: Vec<ActorMotionEvent>,
}

#[derive(Resource, Default)]
struct ObservedPose(Vec<String>);

fn drain(
    mut inbox: ResMut<ReceivedMotion>,
    mut walker: ResMut<Walker>,
    mut remote: ResMut<RemoteMotions>,
    server: Res<ServerTimeline>,
    mut actions: ResMut<Actions>,
    timeline: Res<RenderTimeline>,
) {
    let events = std::mem::take(&mut inbox.events);
    crate::movement_sync::motion_frame::apply_frame(
        crate::movement_sync::motion_frame::MotionFrame {
            world: &inbox.world,
            placement_revision: 1,
            now_ms: timeline.now.as_millis() as u64,
            events,
        },
        &mut walker,
        &mut remote,
        &server,
        &mut actions,
    );
}

fn project(walker: Res<Walker>, mut observed: ResMut<ObservedPose>) {
    observed.0.push(walker.act.clone());
}

fn plan(id: u64) -> ActorMotionPlan {
    ActorMotionPlan {
        movement_id: id,
        actor_id: "entity/player/hero".into(),
        map_id: "trial".into(),
        server_started_at_ms: 1000,
        from_x: 100,
        from_y: 100,
        waypoints: vec![(1000, 100)],
        speed: 4,
        direction: 6,
        mounted: false,
        source: MotionPlanSource::Assistant,
        run_id: 1,
        assistant_runtime_revision: 1,
        requested_destination: None,
    }
}

#[test]
fn received_stop_then_sit_survives_frame_order_and_fresh_run_cancels_it() {
    let _serial = crate::runtime::inbox::LOCAL_ACTION_TEST_SERIAL
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    for render_registered_first in [true, false] {
        // Arrange: previous frame was moving. This browser batch contains
        // Stand, MotionStopped, Sit (trace seq 36..38); Sit is the final pose.
        let mut world = WorldSnapshot::default();
        world.char.name = "hero".into();
        world.char.map = "trial".into();
        let mut timeline = RenderTimeline::new(true);
        timeline.now = std::time::Duration::from_millis(1500);
        let mut server = ServerTimeline::default();
        server.0.observe(1500, 1500);
        let mut app = App::new();
        app.insert_resource(Walker::from(xlqy_movement::Walker {
            have_pos: true,
            last_map: "trial".into(),
            applied_placement_revision: 1,
            moving: true,
            server_motion: xlqy_core::ActorMotionTrack::new(plan(89), 1000),
            ..Default::default()
        }))
        .insert_resource(timeline)
        .insert_resource(server)
        .init_resource::<Actions>()
        .init_resource::<MapGrid>()
        .init_resource::<RemoteMotions>()
        .init_resource::<ObservedPose>()
        .insert_resource(ReceivedMotion {
            world,
            events: vec![ActorMotionEvent::Stopped(ActorMotionStopped {
                movement_id: 89,
                actor_id: "entity/player/hero".into(),
                map_id: "trial".into(),
                server_time_ms: 1500,
                x: 200,
                y: 100,
                direction: 6,
                reason: MotionStopReason::Replanned,
            })],
        });
        configure(&mut app);
        let rendering = (
            super::super::advance_actor_action.in_set(WorldFrameSet::ActorAction),
            project.in_set(WorldFrameSet::Projection),
        )
            .chain();
        let movement = (drain, crate::walk_system.in_set(WorldFrameSet::Movement)).chain();
        if render_registered_first {
            app.add_systems(Update, rendering)
                .add_systems(Update, movement);
        } else {
            app.add_systems(Update, movement)
                .add_systems(Update, rendering);
        }
        *crate::PENDING_ANIM.lock().unwrap() = Some(crate::PendingActorAction {
            action: "打坐".into(),
            direction: None,
        });
        // Act: run the actual action reducer, motion adapter and walk system.
        app.update();
        // Assert: a stale previous-frame Run cannot swallow the received Sit.
        let walker = app.world().resource::<Walker>();
        assert!(!walker.moving);
        assert!(walker.server_motion.is_none());
        assert_eq!(
            walker.act, "打坐",
            "render_registered_first={render_registered_first}"
        );
        assert!(walker.act_until.is_infinite());

        // Act: later idle frames must retain this held, non-expiring pose.
        app.world_mut().resource_mut::<RenderTimeline>().now = std::time::Duration::from_secs(9);
        app.update();
        // Assert
        assert_eq!(app.world().resource::<ObservedPose>().0, ["打坐", "打坐"]);

        // Act: a fresh authoritative Run really does cancel the held pose.
        let mut next = plan(90);
        next.server_started_at_ms = 9000;
        app.world_mut()
            .resource_mut::<ReceivedMotion>()
            .events
            .push(ActorMotionEvent::Plan(next));
        app.update();
        // Assert
        let walker = app.world().resource::<Walker>();
        assert!(walker.moving);
        assert!(walker.act.is_empty());
        assert_eq!(
            app.world().resource::<ObservedPose>().0,
            ["打坐", "打坐", ""]
        );
    }
}
