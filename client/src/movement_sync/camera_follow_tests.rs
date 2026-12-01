//! Deterministic 画面缩放 camera-follow harness.
//!
//! Drives the real `walk_system` and `camera_system` at 60 Hz on a long
//! multi-waypoint route (the 自动寻路 shape: task NPC, NPC search, minimap
//! click-to-walk) and on a server-authored assistant/travel Plan, at every
//! zoom step, and measures the hero's on-screen offset from the view centre
//! in screen (source-plane) pixels: `(pos - camera) * zoom`.
//!
//! Owner report (0.8.13): below 100% the hero drifts off centre and the view
//! re-centres in jumps. A follow is centred when the offset stays within a
//! small bound and never jumps by more than one hero step in one frame.

use bevy::ecs::schedule::{Schedule, SingleThreadedExecutor};
use bevy::prelude::*;
use std::time::Duration;
use xlqy_core::navigation::source_path::{ObstacleClass, SourceObstacleGrid};
use xlqy_core::system_settings::WorldZoom;
use xlqy_core::{ActorMotionPlan, ActorMotionTrack, MotionPlanSource};

use super::run_speed::TEST_SPEED;
use crate::{Actions, MapGrid, RenderTimeline, Walker};

const MAP: &str = "follow-map";
const COLS: usize = 160;
const ROWS: usize = 320;
const RTT: Duration = Duration::from_millis(120);
const FRAME: Duration = Duration::from_micros(16_667);

struct Harness {
    world: World,
    schedule: Schedule,
    now: Duration,
    replies: Vec<(Duration, Vec2)>,
    last_sent: Vec2,
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    moving: bool,
    /// Hero offset from the view centre in source-plane (screen) pixels.
    screen: Vec2,
    /// Whether the camera is held by the map-edge clamp this frame.
    edge: bool,
}

/// A wall column with one gap: the route turns through it (several points).
fn obstacles() -> Option<SourceObstacleGrid> {
    let mut classes = vec![ObstacleClass::Passable; COLS * ROWS];
    for row in 0..ROWS {
        if !(70..74).contains(&row) {
            classes[row * COLS + 40] = ObstacleClass::MapObstacle;
        }
    }
    SourceObstacleGrid::from_classes(COLS, ROWS, classes)
}

impl Harness {
    fn new(zoom: WorldZoom, speed: u8, start: Vec2) -> Self {
        TEST_SPEED.with(|cell| cell.set(Some(speed)));
        let mut world = World::new();
        world.insert_resource(RenderTimeline::new(true));
        world.insert_resource(Time::<()>::default());
        world.init_resource::<Actions>();
        let mut ui = crate::ui::UiRes::default();
        ui.0.system_options[crate::ui::SystemOption::SmoothScroll.index()] = true;
        ui.0.settings.restore_world_zoom(Some(zoom));
        world.insert_resource(ui);
        world.insert_resource(MapGrid {
            loaded_for: MAP.into(),
            cell_w: 64.0,
            cell_h: 32.0,
            world_w: (COLS * 64) as f32,
            world_h: (ROWS * 32) as f32,
            obstacles: obstacles(),
            ..Default::default()
        });
        world.insert_resource(Walker {
            motion: xlqy_movement::Walker {
                pos: start,
                have_pos: true,
                last_sent: start,
                last_server: start,
                last_map: MAP.into(),
                ..Default::default()
            },
            camera_focus: start,
            ..Default::default()
        });
        let mut schedule = Schedule::default();
        schedule.set_executor(SingleThreadedExecutor::new());
        schedule.add_systems((crate::walk_system, super::camera_system).chain());
        Self {
            world,
            schedule,
            now: Duration::ZERO,
            replies: Vec::new(),
            last_sent: start,
        }
    }

    fn step(&mut self) -> Sample {
        self.now += FRAME;
        {
            let mut timeline = self.world.resource_mut::<RenderTimeline>();
            timeline.now = self.now;
            timeline.delta = FRAME;
        }
        let now = self.now;
        let due: Vec<_> = self.replies.iter().filter(|(at, _)| *at <= now).cloned().collect();
        self.replies.retain(|(at, _)| *at > now);
        for (_, point) in due {
            let mut walker = self.world.resource_mut::<Walker>();
            super::apply_move_result(&mut walker, (point.x as u16, point.y as u16), true);
        }
        self.schedule.run(&mut self.world);
        let walker = self.world.resource::<Walker>();
        if walker.last_sent != self.last_sent {
            self.last_sent = walker.last_sent;
            self.replies.push((now + RTT, walker.last_sent));
        }
        let grid = self.world.resource::<MapGrid>();
        let free = walker
            .view
            .camera_center(walker.camera_focus, grid.world_w, grid.world_h);
        Sample {
            moving: walker.moving,
            screen: (walker.pos - walker.camera) * walker.view.zoom(),
            edge: free != walker.camera_focus,
        }
    }

    /// Source DoRun through the same entry as 寻路 / NavigateNpc.
    fn navigate(&mut self, destination: Vec2) {
        let mut walker = self.world.resource_mut::<Walker>();
        walker.pending = None;
        walker.pending_target = None;
        crate::request_walk_path(&mut walker, destination);
    }

    /// A server-authored assistant/travel Plan for the hero, as
    /// `motion_frame::update::apply_frame` installs it.
    fn server_plan(&mut self, waypoints: &[(u16, u16)], speed: u16) {
        let now_ms = self.now.as_millis() as u64;
        let mut walker = self.world.resource_mut::<Walker>();
        let plan = ActorMotionPlan {
            movement_id: 1,
            actor_id: "entity/player/hero".into(),
            map_id: MAP.into(),
            server_started_at_ms: now_ms,
            from_x: walker.pos.x as u16,
            from_y: walker.pos.y as u16,
            waypoints: waypoints.to_vec(),
            speed,
            direction: 0,
            mounted: false,
            source: MotionPlanSource::Assistant,
            run_id: 1,
            assistant_runtime_revision: 1,
            requested_destination: None,
        };
        walker.server_motion = ActorMotionTrack::new(plan, now_ms);
    }

    fn run_frames(&mut self, frames: usize) -> Vec<Sample> {
        (0..frames).map(|_| self.step()).collect()
    }
}

#[derive(Debug, Default)]
struct Follow {
    /// Largest on-screen distance from the view centre while moving.
    worst_offset: f32,
    /// Largest one-frame change of the on-screen offset (a re-centre jump).
    worst_jump: f32,
    /// Largest offset left once the hero has stood for a while.
    settled_offset: f32,
}

fn measure(label: &str, samples: &[Sample]) -> Follow {
    let mut follow = Follow::default();
    for pair in samples.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a.edge || b.edge {
            continue;
        }
        if b.moving {
            follow.worst_offset = follow.worst_offset.max(b.screen.length());
        }
        follow.worst_jump = follow.worst_jump.max((b.screen - a.screen).length());
    }
    if let Some(last) = samples.last() {
        follow.settled_offset = last.screen.length();
    }
    eprintln!("{label}: {follow:?}");
    follow
}

const START: Vec2 = Vec2::new(64.0 * 20.0 + 32.0, 32.0 * 40.0 + 16.0);
/// Through the wall gap and beyond: several hundred px, several points.
const DESTINATION: Vec2 = Vec2::new(64.0 * 62.0 + 32.0, 32.0 * 95.0 + 16.0);

fn auto_route(zoom: WorldZoom, speed: u8) -> Follow {
    // Arrange
    let mut harness = Harness::new(zoom, speed, START);
    harness.run_frames(30);

    // Act
    harness.navigate(DESTINATION);
    let samples = harness.run_frames(60 * 24);

    // Assert (by the caller)
    measure(&format!("auto-route {zoom:?} speed {speed}"), &samples)
}

fn assistant_plan(zoom: WorldZoom, speed: u8) -> Follow {
    // Arrange
    let mut harness = Harness::new(zoom, speed, START);
    harness.run_frames(30);
    let points = [
        (64 * 30 + 32, 32 * 40 + 16),
        (64 * 39 + 32, 32 * 71 + 16),
        (64 * 41 + 32, 32 * 71 + 16),
        (64 * 60 + 32, 32 * 90 + 16),
    ];

    // Act
    harness.server_plan(&points, u16::from(speed));
    let samples = harness.run_frames(60 * 24);

    // Assert (by the caller)
    measure(&format!("assistant plan {zoom:?} speed {speed}"), &samples)
}

/// One hero step plus the source dead zone, in screen pixels at 100%.
const CENTRED: f32 = 24.0;

fn assert_centred(follow: &Follow, step: f32) {
    assert!(follow.worst_offset <= CENTRED, "hero left the centre: {follow:?}");
    assert!(follow.worst_jump <= step, "view re-centred in a jump: {follow:?}");
    assert!(follow.settled_offset <= 1.0, "view never settled: {follow:?}");
}

#[test]
fn auto_route_keeps_the_hero_centred_at_every_zoom_on_foot() {
    let runs = WorldZoom::ALL.map(|zoom| auto_route(zoom, 4));
    runs.iter().for_each(|follow| assert_centred(follow, 8.0));
}

#[test]
fn auto_route_keeps_the_hero_centred_at_every_zoom_mounted() {
    let runs = WorldZoom::ALL.map(|zoom| auto_route(zoom, 10));
    runs.iter().for_each(|follow| assert_centred(follow, 20.0));
}

#[test]
fn assistant_plan_keeps_the_hero_centred_at_every_zoom_on_foot() {
    let runs = WorldZoom::ALL.map(|zoom| assistant_plan(zoom, 4));
    runs.iter().for_each(|follow| assert_centred(follow, 8.0));
}

#[test]
fn assistant_plan_keeps_the_hero_centred_at_every_zoom_mounted() {
    let runs = WorldZoom::ALL.map(|zoom| assistant_plan(zoom, 10));
    runs.iter().for_each(|follow| assert_centred(follow, 20.0));
}

#[test]
fn a_rejected_step_correction_is_smoothed_on_the_screen_scale() {
    for zoom in [WorldZoom::Full, WorldZoom::Seventy, WorldZoom::Fifty] {
        // Arrange: a standing hero snapped back 160 world px by MoveResult,
        // outside walk_system (not walking, so the view does not ride it).
        let mut harness = Harness::new(zoom, 4, START);
        harness.run_frames(30);
        harness.world.resource_mut::<Walker>().pos = START - Vec2::new(160.0, 0.0);

        // Act
        let samples = harness.run_frames(60 * 3);

        // Assert: MoveMap pans in source-plane steps (at most 2 * speed per
        // tick) and rests inside its 10x5 source-pixel dead zone.
        let follow = measure(&format!("correction {zoom:?}"), &samples);
        assert!(follow.worst_jump <= 8.01, "correction snapped: {follow:?}");
        assert!(follow.settled_offset <= 10.01, "never settled: {follow:?}");
        let first = samples.first().map_or(0.0, |s| s.screen.length());
        assert!(first > 10.0, "the correction was followed instantly: {first}");
    }
}
