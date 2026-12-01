//! Deterministic "抽搐" harness for the local hero's run.
//!
//! Drives the real `walk_system` and `camera_system` frame by frame at a
//! display refresh rate, re-clicks the ground every 200-500 ms like a player
//! steering, answers every checkpoint with an accepted `MoveResult` after a
//! realistic round trip, and samples what the renderer would draw: the
//! source action and its looping frame (`PoseClock`, the same call as
//! `actors::spawn`), the sheet direction, and the actor's screen position
//! (`walker.pos - walker.camera`). The mounted composite holds the rider and
//! the mount in one source frame, so one frame index covers both.
//!
//! Jitter is any of: the screen position stepping backwards along the run,
//! the action leaving the run clip, the frame index going backwards or
//! restarting at 0 without wrapping, or the direction changing on a
//! straight route.

use bevy::ecs::schedule::{Schedule, SingleThreadedExecutor};
use bevy::prelude::*;
use std::time::Duration;
use xlqy_core::navigation::source_path::{ObstacleClass, SourceObstacleGrid};

use super::run_speed::TEST_SPEED;
use crate::game_render::actors::pose_clock::{self, LocalPoseInput, PoseClock};
use crate::{Actions, MapGrid, RenderTimeline, Walker};

const MAP: &str = "harness-map";
const COLS: usize = 160;
const ROWS: usize = 320;
const RTT: Duration = Duration::from_millis(120);
/// Ground re-click spacing, cycled (200-500 ms).
const CLICK_GAPS_MS: [u64; 6] = [230, 410, 300, 480, 200, 350];

fn descriptor() -> crate::ui::Sprite {
    let clip = |name: &str, frame_ms| crate::ui::SpriteAction {
        name: name.into(),
        frames: 10,
        frame_ms,
        ..Default::default()
    };
    crate::ui::Sprite {
        frames: 10,
        frame_ms: 160,
        actions: vec![
            clip("站立", 160),
            clip("跑步", 90),
            clip("骑站", 160),
            clip("骑行", 90),
        ],
        ..Default::default()
    }
}

#[derive(Clone, Debug)]
struct Sample {
    ms: u64,
    moving: bool,
    action: String,
    frame: usize,
    direction: i64,
    world: Vec2,
    screen: Vec2,
}

struct Harness {
    world: World,
    schedule: Schedule,
    clock: PoseClock,
    mounted: bool,
    now: Duration,
    frame: Duration,
    replies: Vec<(Duration, Vec2)>,
    last_sent: Vec2,
}

impl Harness {
    fn new(mounted: bool, speed: u8, start: Vec2, frame: Duration) -> Self {
        TEST_SPEED.with(|cell| cell.set(Some(speed)));
        let mut world = World::new();
        world.insert_resource(RenderTimeline::new(true));
        world.insert_resource(Time::<()>::default());
        world.init_resource::<Actions>();
        let mut ui = crate::ui::UiRes::default();
        ui.0.system_options[crate::ui::SystemOption::SmoothScroll.index()] = true;
        world.insert_resource(ui);
        world.insert_resource(MapGrid {
            loaded_for: MAP.into(),
            cell_w: 64.0,
            cell_h: 32.0,
            world_w: (COLS * 64) as f32,
            world_h: (ROWS * 32) as f32,
            obstacles: SourceObstacleGrid::from_classes(
                COLS,
                ROWS,
                vec![ObstacleClass::Passable; COLS * ROWS],
            ),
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
            clock: PoseClock::default(),
            mounted,
            now: Duration::ZERO,
            frame,
            replies: Vec::new(),
            last_sent: start,
        }
    }

    /// A ground click snapped to its cell centre (GameMain.cpp:663-664).
    fn click(&mut self, target: Vec2) {
        let cell = Vec2::new(
            (target.x / 64.0).floor() * 64.0 + 32.0,
            (target.y / 32.0).floor() * 32.0 + 16.0,
        );
        let mut walker = self.world.resource_mut::<Walker>();
        walker.pending = None;
        crate::request_walk_path(&mut walker, cell);
    }

    fn step(&mut self) -> Sample {
        self.now += self.frame;
        {
            let mut timeline = self.world.resource_mut::<RenderTimeline>();
            timeline.now = self.now;
            timeline.delta = self.frame;
        }
        self.world.resource_mut::<Time>().advance_by(self.frame);
        let now = self.now;
        let due: Vec<_> = self
            .replies
            .iter()
            .filter(|(at, _)| *at <= now)
            .cloned()
            .collect();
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
        let (action, _) = pose_clock::local_action(LocalPoseInput {
            dead: false,
            on_sale: false,
            mounted: self.mounted,
            moving: walker.moving,
            preparation_action: None,
            act: &walker.act,
        });
        let ms = (self.now.as_secs_f64() * 1_000.0).round() as u64;
        let sample = Sample {
            ms,
            moving: walker.moving,
            action: action.to_owned(),
            frame: 0,
            direction: super::render_direction(walker.facing),
            world: walker.pos,
            screen: walker.pos - walker.camera,
        };
        let frame = self
            .clock
            .frame("player.local", &descriptor(), &sample.action, ms);
        Sample { frame, ..sample }
    }

    /// Idle, then run toward `heading` for `run_ms`, re-clicking further
    /// along the same line every 200-500 ms; then let the route finish.
    fn steer(&mut self, heading: Vec2, run_ms: u64) -> Vec<Sample> {
        // An arbitrary idle phase before the first click, as in play.
        for _ in 0..61 {
            self.step();
        }
        let mut samples = Vec::new();
        let mut next_click = Duration::ZERO;
        let mut gap = 0;
        let started = self.now;
        while self.now - started < Duration::from_millis(run_ms) {
            if self.now - started >= next_click {
                let pos = self.world.resource::<Walker>().pos;
                self.click(pos + heading * 900.0);
                next_click += Duration::from_millis(CLICK_GAPS_MS[gap % CLICK_GAPS_MS.len()]);
                gap += 1;
            }
            samples.push(self.step());
        }
        samples
    }
}

#[derive(Debug, Default)]
struct Jitter {
    screen_backsteps: usize,
    worst_screen_backstep: f32,
    world_backsteps: usize,
    pose_breaks: usize,
    frame_regressions: usize,
    direction_changes: usize,
}

/// Measure the run part of `samples` (from the first moving frame on).
fn measure(samples: &[Sample], heading: Vec2, run_clip: &str) -> Jitter {
    let start = samples
        .iter()
        .position(|s| s.moving)
        .expect("the hero never moved");
    let run = &samples[start..];
    let mut jitter = Jitter::default();
    let along = |v: Vec2| v.dot(heading.normalize());
    for pair in run.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let back = along(a.screen) - along(b.screen);
        if back > 0.01 {
            jitter.screen_backsteps += 1;
            jitter.worst_screen_backstep = jitter.worst_screen_backstep.max(back);
        }
        if along(b.world) + 0.01 < along(a.world) {
            jitter.world_backsteps += 1;
        }
        if b.action != run_clip {
            jitter.pose_breaks += 1;
        }
        let wrapped = a.frame == 9 && b.frame == 0;
        if b.frame != a.frame && b.frame != a.frame + 1 && !wrapped {
            jitter.frame_regressions += 1;
        }
        if b.direction != a.direction {
            jitter.direction_changes += 1;
        }
    }
    eprintln!(
        "{run_clip} {heading:?}: {} frames over {} ms: {jitter:?}",
        run.len(),
        run.last().map_or(0, |s| s.ms) - run[0].ms,
    );
    jitter
}

fn assert_smooth(jitter: &Jitter) {
    assert_eq!(jitter.pose_breaks, 0, "run clip left mid-route: {jitter:?}");
    assert_eq!(
        jitter.frame_regressions, 0,
        "frame restarted/went back: {jitter:?}"
    );
    assert_eq!(
        jitter.direction_changes, 0,
        "direction flipped on a straight route: {jitter:?}"
    );
    assert_eq!(
        jitter.world_backsteps, 0,
        "position snapped back: {jitter:?}"
    );
    assert_eq!(jitter.screen_backsteps, 0, "on-screen twitch: {jitter:?}");
}

fn run_case(mounted: bool, speed: u8, heading: Vec2, frame: Duration) -> Jitter {
    // Arrange
    let start = Vec2::new(64.0 * 20.0 + 32.0, 32.0 * 40.0 + 16.0);
    let mut harness = Harness::new(mounted, speed, start, frame);
    let clip = if mounted { "骑行" } else { "跑步" };

    // Act
    let samples = harness.steer(heading, 4_000);

    // Assert (by the caller)
    measure(&samples, heading, clip)
}

const SIXTY_HZ: Duration = Duration::from_micros(16_667);
const EAST: Vec2 = Vec2::new(1.0, 0.0);
/// One source cell diagonal (64 x 32): both axes reach each point together.
const SOUTH_EAST: Vec2 = Vec2::new(2.0, 1.0);

#[test]
fn mounted_run_east_with_reclicks_never_twitches() {
    assert_smooth(&run_case(true, 10, EAST, SIXTY_HZ));
}

#[test]
fn mounted_run_diagonal_with_reclicks_never_twitches() {
    assert_smooth(&run_case(true, 10, SOUTH_EAST, SIXTY_HZ));
}

#[test]
fn starter_mount_speed_nine_diagonal_never_twitches() {
    // 新手大礼包 sect mount: base 4 + bonus 5. 64/18 and 32/9 are not whole
    // ticks, so every cell ends on a clamped short tick.
    assert_smooth(&run_case(true, 9, SOUTH_EAST, SIXTY_HZ));
}

#[test]
fn mounted_run_at_144_hz_never_twitches() {
    assert_smooth(&run_case(true, 8, EAST, Duration::from_micros(6_944)));
}

#[test]
fn foot_run_east_with_reclicks_never_twitches() {
    assert_smooth(&run_case(false, 4, EAST, SIXTY_HZ));
}

#[test]
fn foot_run_diagonal_with_reclicks_never_twitches() {
    assert_smooth(&run_case(false, 4, SOUTH_EAST, SIXTY_HZ));
}
