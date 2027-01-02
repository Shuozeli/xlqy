//! Deterministic "放技能鬼畜" harness for the local hero's cast.
//!
//! Drives the real `walk_system`, `camera_system`, local action advance and
//! `advance_vfx` (which owns the 法术 animation) frame by frame at 60 Hz,
//! against a small simulated server with a 120 ms round trip that follows the
//! remake server's `UseSkill` rules (stand at its last accepted checkpoint,
//! interrupt a basic attack, refuse while casting or cooling down, ignore
//! position packets while standing). Every frame samples what
//! `actors::spawn` would draw: the source action, its frame, the sheet
//! direction and the screen position (`walker.pos - walker.camera`).
//!
//! Source behaviour it is checked against (blade2 KmNpc.cpp, GameMain.cpp,
//! KmSpc.cpp): `KmGame::UseQuickSkill` casts only in NPC_STAND and, while
//! NPC_RUN, only shortens the path to its next point; `KmSpc::UseSkill`
//! refuses while NPC_MAGIC or cooling down; `KmNpc::DoMagic` faces the aim
//! point at once and `ChangeState(NPC_MAGIC)` replaces an attack pose.

use std::sync::Mutex;
use std::time::Duration;

use bevy::ecs::schedule::{Schedule, SingleThreadedExecutor};
use bevy::prelude::*;
use xlqy_core::navigation::source_path::{ObstacleClass, SourceObstacleGrid};
use xlqy_core::{SkillPresentation, SkillPresentationKind};

use crate::game_render::actors::pose_clock::{self, LocalPoseInput, PoseClock, PoseSource};
use crate::preparation_lifecycle::CastPreparation;
use crate::{Actions, MapGrid, RenderTimeline, Walker};

/// The harness owns process globals (world, inboxes): one at a time.
static SERIAL: &Mutex<()> = &crate::runtime::inbox::LOCAL_ACTION_TEST_SERIAL;

const MAP: &str = "cast-map";
const HERO: &str = "hero";
const MONSTER: &str = "entity/npc/target";
const COLS: usize = 160;
const ROWS: usize = 320;
const HALF_RTT: Duration = Duration::from_millis(60);
const FRAME: Duration = Duration::from_micros(16_667);
const SKILL_COOLDOWN: Duration = Duration::from_millis(1_500);
/// Server Magic tail of an immediate cast (three 100 ms frames).
const SERVER_TAIL: Duration = Duration::from_millis(300);
const SWING_MS: u64 = 800;

fn clip(name: &str, frames: i64, frame_ms: i64) -> crate::ui::SpriteAction {
    crate::ui::SpriteAction {
        name: name.into(),
        frames,
        frame_ms,
        ..Default::default()
    }
}

fn world_snapshot(start: Vec2, monster: Vec2) -> crate::ui::WorldSnapshot {
    let mut world = crate::ui::WorldSnapshot::default();
    world.char.name = HERO.into();
    world.char.map = MAP.into();
    world.char.x = start.x as i64;
    world.char.y = start.y as i64;
    world.char.speed = 4;
    world.char.life = [100, 100];
    world.char.mana = [100, 100];
    world.char.sprite = Some(crate::ui::Sprite {
        frames: 10,
        frame_ms: 160,
        actions: vec![
            clip("站立", 10, 160),
            clip("跑步", 10, 90),
            clip("法术", 10, 100),
            clip("攻01", 10, 80),
        ],
        ..Default::default()
    });
    world.skills = vec![xlqy_core::SkillEntry {
        skill_id: "s1".into(),
        name: "火球".into(),
        level: 1,
        ..Default::default()
    }];
    world.quick_skill_ids[0] = "s1".into();
    world.entities = vec![xlqy_core::Entity {
        id: MONSTER.into(),
        name: "野兔".into(),
        kind: "npc".into(),
        x: monster.x as i64,
        y: monster.y as i64,
        hp: 50,
        hp_max: 50,
        ..Default::default()
    }];
    world
}

#[derive(Clone, Debug)]
struct Sample {
    ms: u64,
    action: String,
    frame: usize,
    direction: i64,
    world: Vec2,
    screen: Vec2,
}

/// What the simulated server does with arriving packets.
#[derive(Clone, Debug)]
enum Inbound {
    Cast { aim: Vec2 },
}

#[derive(Clone, Debug)]
enum Outbound {
    MoveAccepted(Vec2),
    Released { cast: u32, direction: u8 },
    Rejected,
    Swing,
    /// `SkillList` with the skill's remaining cooldown (sent on every change).
    Cooldown(i64),
}

struct Server {
    pos: Vec2,
    running: bool,
    magic_until: Duration,
    cooldown_until: Duration,
    swinging: bool,
    next_swing: Duration,
    casts: u32,
    accepted: u32,
    rejected: u32,
}

struct Harness {
    world: World,
    schedule: Schedule,
    clock: PoseClock,
    now: Duration,
    inbound: Vec<(Duration, Inbound)>,
    outbound: Vec<(Duration, Outbound)>,
    server: Server,
    half_rtt: Duration,
    last_sent: Vec2,
    run_active: bool,
    sent_casts: u32,
    _serial: std::sync::MutexGuard<'static, ()>,
}

impl Harness {
    fn new(start: Vec2, monster: Vec2) -> Self {
        let serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
        *crate::FBS_WORLD.lock().unwrap() = Some(world_snapshot(start, monster));
        crate::SKILL_PRESENTATION_INBOX.lock().unwrap().clear();
        *crate::runtime::inbox::CAST_PREDICTION.lock().unwrap() = Default::default();
        *crate::runtime::inbox::LOCAL_SWING.lock().unwrap() = None;
        *crate::PENDING_ANIM.lock().unwrap() = None;
        let mut world = World::new();
        world.insert_resource(RenderTimeline::new(true));
        world.insert_resource(Time::<()>::default());
        world.init_resource::<Actions>();
        world.init_resource::<crate::Skills>();
        world.init_resource::<crate::Vfx>();
        world.init_resource::<CastPreparation>();
        world.init_resource::<crate::game_render::weather::WeatherLayer>();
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
        schedule.add_systems(
            (
                crate::walk_system,
                crate::movement_sync::camera_system,
                crate::game_render::advance_actor_action,
                crate::game_render::vfx::advance_vfx,
            )
                .chain(),
        );
        Self {
            world,
            schedule,
            clock: PoseClock::default(),
            now: Duration::ZERO,
            inbound: Vec::new(),
            outbound: Vec::new(),
            server: Server {
                pos: start,
                running: false,
                magic_until: Duration::ZERO,
                cooldown_until: Duration::ZERO,
                swinging: false,
                next_swing: Duration::ZERO,
                casts: 0,
                accepted: 0,
                rejected: 0,
            },
            half_rtt: HALF_RTT,
            last_sent: start,
            run_active: false,
            sent_casts: 0,
            _serial: serial,
        }
    }

    fn click(&mut self, target: Vec2) {
        let cell = Vec2::new(
            (target.x / 64.0).floor() * 64.0 + 32.0,
            (target.y / 32.0).floor() * 32.0 + 16.0,
        );
        let mut walker = self.world.resource_mut::<Walker>();
        walker.pending = None;
        crate::request_walk_path(&mut walker, cell);
    }

    /// F1 on the monster: the `ws_send` path of a queued quick skill.
    fn press_cast(&mut self) {
        let monster = self.monster();
        let world = crate::FBS_WORLD.lock().unwrap().clone().unwrap();
        let preparation = self.world.resource::<CastPreparation>();
        let casting = preparation.active.is_some() || preparation.actor_animation.is_active();
        let mut walker = self.world.resource_mut::<Walker>();
        let aim = xlqy_core::SkillAim {
            target_id: MONSTER.into(),
            x: monster.x as u16,
            y: monster.y as u16,
        };
        if crate::game_render::local_swing::route_quick_skill(
            &mut walker,
            &world,
            casting,
            "s1",
            &aim,
        ) {
            self.sent_casts += 1;
            self.inbound
                .push((self.now + self.half_rtt, Inbound::Cast { aim: monster }));
        }
    }

    /// The server starts a repeating basic attack on the monster.
    fn start_repeat_attack(&mut self) {
        self.server.swinging = true;
        self.server.next_swing = self.now + HALF_RTT;
    }

    fn monster(&self) -> Vec2 {
        let world = crate::FBS_WORLD.lock().unwrap();
        let entity = &world.as_ref().unwrap().entities[0];
        Vec2::new(entity.x as f32, entity.y as f32)
    }

    fn serve(&mut self) {
        let now = self.now;
        // Packets from the client.
        let due: Vec<_> = self.inbound.iter().filter(|(at, _)| *at <= now).cloned().collect();
        self.inbound.retain(|(at, _)| *at > now);
        for (_, packet) in due {
            match packet {
                Inbound::Cast { aim } => {
                    self.server.casts += 1;
                    if now < self.server.magic_until || now < self.server.cooldown_until {
                        self.server.rejected += 1;
                        self.outbound.push((now + self.half_rtt, Outbound::Rejected));
                        continue;
                    }
                    self.server.accepted += 1;
                    // interrupt_basic_attack_for_skill + movement::stand at
                    // the last accepted checkpoint.
                    self.server.swinging = false;
                    self.server.running = false;
                    self.server.magic_until = now + SERVER_TAIL;
                    self.server.cooldown_until = now + SKILL_COOLDOWN;
                    let delta = aim - self.server.pos;
                    let direction = xlqy_core::source_direction_from_vector(delta.x, delta.y);
                    let cast = self.server.accepted;
                    self.outbound
                        .push((now + HALF_RTT, Outbound::Released { cast, direction }));
                    self.outbound.push((now + HALF_RTT, Outbound::Cooldown(2)));
                    self.outbound
                        .push((now + SKILL_COOLDOWN + HALF_RTT, Outbound::Cooldown(0)));
                }
            }
        }
        if self.server.swinging && now >= self.server.next_swing && now >= self.server.magic_until {
            self.outbound.push((now + HALF_RTT, Outbound::Swing));
            self.server.next_swing = now + Duration::from_millis(SWING_MS + 600);
        }
        // Packets to the client.
        let due: Vec<_> = self.outbound.iter().filter(|(at, _)| *at <= now).cloned().collect();
        self.outbound.retain(|(at, _)| *at > now);
        for (_, packet) in due {
            match packet {
                Outbound::MoveAccepted(point) => {
                    let mut walker = self.world.resource_mut::<Walker>();
                    crate::movement_sync::apply_move_result(
                        &mut walker,
                        (point.x as u16, point.y as u16),
                        true,
                    );
                }
                Outbound::Released { cast, direction } => {
                    let monster = self.monster();
                    crate::SKILL_PRESENTATION_INBOX.lock().unwrap().push(SkillPresentation {
                        kind: SkillPresentationKind::Released,
                        cast_id: format!("cast-{cast}"),
                        geometry_seed: format!("cast-{cast}"),
                        actor_id: format!("entity/player/{HERO}"),
                        target_id: MONSTER.into(),
                        skill_id: "s1".into(),
                        level: 1,
                        actor_x: self.server.pos.x as u16,
                        actor_y: self.server.pos.y as u16,
                        target_x: monster.x as u16,
                        target_y: monster.y as u16,
                        direction,
                        geometry_phase: 0,
                        retire_x: 0,
                        retire_y: 0,
                        explode: false,
                        map_id: MAP.into(),
                        timer_carry: 0,
                        duration_ms: 0,
                    });
                }
                Outbound::Rejected => {
                    crate::runtime::inbox::record_combat_outcome(&xlqy_wire::ActionOutcome {
                        kind: 2,
                        result: 2,
                        actor_id: format!("entity/player/{HERO}"),
                        target_id: MONSTER.into(),
                        ability: "火球".into(),
                        item_name: String::new(),
                        quantity: 0,
                        skill_id: "s1".into(),
                        client_action_id: 0,
                        target_x: 0,
                        target_y: 0,
                        direction: 0,
                        target_life: 0,
                        target_life_max: 0,
                        critical: false,
                        reason: "cooldown".into(),
                    });
                }
                Outbound::Cooldown(ticks) => {
                    let mut world = crate::FBS_WORLD.lock().unwrap();
                    world.as_mut().unwrap().skills[0].cooldown = ticks;
                }
                Outbound::Swing => {
                    let monster = self.monster();
                    let pos = self.world.resource::<Walker>().pos;
                    let delta = monster - pos;
                    *crate::PENDING_ANIM.lock().unwrap() = Some(crate::PendingActorAction {
                        action: "攻01".into(),
                        direction: Some(xlqy_core::source_direction_from_vector(delta.x, delta.y)),
                    });
                }
            }
        }
    }

    fn step(&mut self) -> Sample {
        self.now += FRAME;
        {
            let mut timeline = self.world.resource_mut::<RenderTimeline>();
            timeline.now = self.now;
            timeline.delta = FRAME;
        }
        self.world.resource_mut::<Time>().advance_by(FRAME);
        self.serve();
        self.schedule.run(&mut self.world);
        let now = self.now;
        let walker = self.world.resource::<Walker>();
        // Run / Stand / position packets the walker sent this frame.
        if walker.run_active && !self.run_active {
            self.server.running = true;
        }
        if !walker.run_active && self.run_active {
            self.server.running = false;
            self.server.pos = walker.pos;
        }
        self.run_active = walker.run_active;
        if walker.last_sent != self.last_sent {
            self.last_sent = walker.last_sent;
            // RecvSpcPos ignores positions while standing or casting.
            if self.server.running && now >= self.server.magic_until {
                self.server.pos = walker.last_sent;
                self.outbound
                    .push((now + HALF_RTT, Outbound::MoveAccepted(walker.last_sent)));
            }
        }
        let walker = self.world.resource::<Walker>();
        let ms = (now.as_secs_f64() * 1_000.0).round() as u64;
        let world = crate::FBS_WORLD.lock().unwrap().clone().unwrap();
        let sprite = world.char.sprite.as_ref();
        let mut preparation = self.world.resource::<CastPreparation>().clone();
        let preparation_frame = crate::game_render::preparation_actor_frame(sprite, &mut preparation, ms);
        let (action, source) = pose_clock::local_action(LocalPoseInput {
            dead: false,
            on_sale: false,
            mounted: false,
            moving: walker.moving,
            preparation_action: preparation_frame.as_ref().map(|f| f.action_name.as_str()),
            act: &walker.act,
        });
        let action = action.to_owned();
        let frame = match source {
            PoseSource::Preparation => preparation_frame.map(|f| f.frame).unwrap_or(0),
            PoseSource::Act => {
                crate::game_render::active_actor_action_frame(sprite, walker, now.as_secs_f64()).unwrap_or(0)
            }
            _ => self
                .clock
                .frame("player.local", sprite.unwrap(), &action, ms),
        };
        let sample = Sample {
            ms,
            action,
            frame,
            direction: crate::movement_sync::hero_direction(walker),
            world: walker.pos,
            screen: walker.pos - walker.camera,
        };
        *self.world.resource_mut::<CastPreparation>() = preparation;
        sample
    }

    fn run_for(&mut self, ms: u64, samples: &mut Vec<Sample>) {
        let until = self.now + Duration::from_millis(ms);
        while self.now < until {
            samples.push(self.step());
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        *crate::FBS_WORLD.lock().unwrap() = None;
        crate::SKILL_PRESENTATION_INBOX.lock().unwrap().clear();
        *crate::runtime::inbox::CAST_PREDICTION.lock().unwrap() = Default::default();
        *crate::runtime::inbox::LOCAL_SWING.lock().unwrap() = None;
        *crate::PENDING_ANIM.lock().unwrap() = None;
    }
}

#[derive(Debug, Default)]
struct Stutter {
    /// Separate 法术 runs on screen.
    cast_runs: usize,
    /// 法术 runs that ended before the release tail (a cancelled guess).
    cast_flashes: usize,
    /// 法术 frame index going backwards inside one run.
    cast_frame_regressions: usize,
    /// An attack clip shown again right after a cast (alternation).
    swing_after_cast: usize,
    /// Direction changes while the hero stands.
    standing_direction_changes: usize,
    /// The on-screen hero stepping backwards.
    screen_backsteps: usize,
    worst_screen_backstep: f32,
    /// Longest time the hero stood still with a route still pending (ms).
    longest_stall_ms: u64,
}

fn measure(samples: &[Sample], heading: Option<Vec2>, route_end_ms: u64) -> Stutter {
    let mut stutter = Stutter::default();
    let mut run_start: Option<usize> = None;
    let mut last_cast_end: Option<usize> = None;
    let mut stall_from: Option<u64> = None;
    for (index, sample) in samples.iter().enumerate() {
        let previous = index.checked_sub(1).map(|i| &samples[i]);
        let in_cast = sample.action == "法术";
        match (in_cast, run_start) {
            (true, None) => {
                stutter.cast_runs += 1;
                run_start = Some(index);
            }
            (false, Some(start)) => {
                // A completed cast leaves after the N-1 tail frame (9).
                if samples[index - 1].frame < 9 {
                    stutter.cast_flashes += 1;
                }
                let _ = start;
                run_start = None;
                last_cast_end = Some(index);
            }
            _ => {}
        }
        if let Some(previous) = previous {
            if in_cast && previous.action == "法术" && sample.frame < previous.frame {
                stutter.cast_frame_regressions += 1;
            }
            if sample.action.starts_with('攻')
                && !previous.action.starts_with('攻')
                && last_cast_end.is_some_and(|end| index - end < 30)
            {
                stutter.swing_after_cast += 1;
            }
            let standing = sample.world == previous.world;
            if standing && sample.direction != previous.direction && !in_cast {
                stutter.standing_direction_changes += 1;
            }
            if standing && in_cast && previous.action == "法术" && sample.direction != previous.direction {
                stutter.standing_direction_changes += 1;
            }
            if let Some(heading) = heading {
                let along = |v: Vec2| v.dot(heading.normalize());
                let back = along(previous.screen) - along(sample.screen);
                // A camera settling on a hero that already stopped (source
                // MoveMap) slides the hero back on screen; only a step of
                // the moving hero counts as a twitch.
                if back > 0.01 && !standing {
                    stutter.screen_backsteps += 1;
                    stutter.worst_screen_backstep = stutter.worst_screen_backstep.max(back);
                }
                if sample.ms < route_end_ms {
                    if standing {
                        let from = *stall_from.get_or_insert(previous.ms);
                        stutter.longest_stall_ms = stutter.longest_stall_ms.max(sample.ms - from);
                    } else {
                        stall_from = None;
                    }
                }
            }
        }
    }
    stutter
}

fn trace(samples: &[Sample]) -> String {
    // Run-length encoded pose timeline for failure messages.
    let mut out = Vec::new();
    let mut current: Option<(String, i64, u64)> = None;
    for sample in samples {
        let key = (sample.action.clone(), sample.direction);
        match &current {
            Some((action, direction, _)) if (action, *direction) == (&key.0, key.1) => {}
            _ => {
                if let Some((action, direction, since)) = current.take() {
                    out.push(format!("{since}:{action}/d{direction}"));
                }
                current = Some((key.0, key.1, sample.ms));
            }
        }
    }
    if let Some((action, direction, since)) = current {
        out.push(format!("{since}:{action}/d{direction}"));
    }
    out.join(" ")
}

const START: Vec2 = Vec2::new(64.0 * 20.0 + 32.0, 32.0 * 40.0 + 16.0);
/// West of the hero: casting turns the hero from its idle south facing.
const WEST_MONSTER: Vec2 = Vec2::new(64.0 * 20.0 + 32.0 - 200.0, 32.0 * 40.0 + 16.0);

#[test]
fn repeated_casts_while_standing_never_flash_or_restart_the_cast() {
    // Arrange
    let mut harness = Harness::new(START, WEST_MONSTER);
    let mut samples = Vec::new();
    harness.run_for(500, &mut samples);

    // Act: F1 every 250 ms for 3 s (cooldown 1.5 s, tail 300 ms).
    for _ in 0..12 {
        harness.press_cast();
        harness.run_for(250, &mut samples);
    }
    harness.run_for(1_000, &mut samples);

    // Assert
    let stutter = measure(&samples, None, 0);
    eprintln!(
        "repeated casts: sent {} accepted {} rejected {}: {stutter:?}\n{}",
        harness.sent_casts,
        harness.server.accepted,
        harness.server.rejected,
        trace(&samples)
    );
    assert_eq!(stutter.cast_runs as u32, harness.server.accepted, "one 法术 per accepted cast");
    assert_eq!(stutter.cast_flashes, 0, "cancelled 法术 guesses flashed");
    assert_eq!(stutter.cast_frame_regressions, 0, "the cast clip restarted");
    assert_eq!(stutter.standing_direction_changes, 0, "direction flipped while casting");
}

#[test]
fn cast_while_running_stops_at_the_next_point_without_twitching() {
    // Arrange
    let mut harness = Harness::new(START, WEST_MONSTER);
    let mut samples = Vec::new();
    harness.run_for(300, &mut samples);
    harness.click(START + Vec2::new(64.0 * 12.0, 0.0));
    harness.run_for(600, &mut samples);

    // Act
    harness.press_cast();
    harness.run_for(3_000, &mut samples);

    // Assert
    let stutter = measure(&samples, Some(Vec2::X), 0);
    let walker = harness.world.resource::<Walker>();
    eprintln!(
        "cast while running: sent {} server pos {:?} hero {:?}: {stutter:?}\n{}",
        harness.sent_casts,
        harness.server.pos,
        walker.pos,
        trace(&samples)
    );
    assert_eq!(stutter.screen_backsteps, 0, "on-screen twitch");
    assert!(
        walker.pos.distance(harness.server.pos) < 1.0,
        "client and server disagree: {:?} vs {:?}",
        walker.pos,
        harness.server.pos
    );
    assert_eq!(stutter.cast_flashes, 0, "a cast pose flashed");
}

#[test]
fn cast_right_after_a_click_to_move_keeps_client_and_server_together() {
    // Arrange
    let mut harness = Harness::new(START, WEST_MONSTER);
    let mut samples = Vec::new();
    harness.run_for(300, &mut samples);
    harness.click(START + Vec2::new(64.0 * 12.0, 0.0));
    harness.run_for(50, &mut samples);

    // Act
    harness.press_cast();
    harness.run_for(3_000, &mut samples);

    // Assert
    let stutter = measure(&samples, Some(Vec2::X), 0);
    let walker = harness.world.resource::<Walker>();
    eprintln!(
        "cast after click: sent {} server pos {:?} hero {:?}: {stutter:?}\n{}",
        harness.sent_casts,
        harness.server.pos,
        walker.pos,
        trace(&samples)
    );
    assert_eq!(stutter.screen_backsteps, 0, "on-screen twitch");
    assert!(
        walker.pos.distance(harness.server.pos) < 1.0,
        "client and server disagree: {:?} vs {:?}",
        walker.pos,
        harness.server.pos
    );
}

#[test]
fn cast_during_the_repeating_attack_does_not_return_to_the_swing() {
    // Arrange
    let monster = START + Vec2::new(-48.0, 0.0);
    let mut harness = Harness::new(START, monster);
    let mut samples = Vec::new();
    harness.run_for(200, &mut samples);
    harness.start_repeat_attack();
    harness.run_for(1_400 + 300, &mut samples);

    // Act: F1 in the middle of the second swing.
    harness.press_cast();
    harness.run_for(2_500, &mut samples);

    // Assert
    let stutter = measure(&samples, None, 0);
    eprintln!(
        "cast during attack: sent {} accepted {}: {stutter:?}\n{}",
        harness.sent_casts,
        harness.server.accepted,
        trace(&samples)
    );
    assert_eq!(harness.server.accepted, 1);
    assert_eq!(stutter.cast_runs, 1);
    assert_eq!(stutter.swing_after_cast, 0, "攻01 resumed right after the cast");
    assert_eq!(stutter.cast_flashes, 0);
}

#[test]
fn a_refusal_that_arrives_within_the_same_frame_leaves_no_cast_pose() {
    // Arrange: a server so near that it answers before the next frame, and
    // refuses.
    let mut harness = Harness::new(START, WEST_MONSTER);
    harness.half_rtt = Duration::ZERO;
    harness.server.cooldown_until = Duration::from_secs(60);
    let mut samples = Vec::new();
    harness.run_for(300, &mut samples);

    // Act
    harness.press_cast();
    harness.run_for(500, &mut samples);

    // Assert
    assert_eq!(harness.server.rejected, 1);
    assert_eq!(measure(&samples, None, 0).cast_runs, 0, "{}", trace(&samples));
}
