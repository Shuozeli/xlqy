use super::geometry::source_direction_vector;
use super::*;

/// Selected client `KmObj::GetDistance`: vertical map units count twice.
pub(crate) fn source_target_distance(dx: u16, dy: u16) -> u32 {
    let dx = u64::from(dx);
    let dy = u64::from(dy);
    ((dx * dx + 4 * dy * dy) as f64).sqrt() as u32
}

pub(crate) fn source_lock_region_in_range(
    actor_x: u16,
    actor_y: u16,
    target_x: u16,
    target_y: u16,
) -> bool {
    source_target_distance(actor_x.abs_diff(target_x), actor_y.abs_diff(target_y))
        <= SOURCE_LOCK_REGION_DISTANCE
}

pub(crate) fn source_magic_target_in_range(
    actor_x: u16,
    actor_y: u16,
    target_x: u16,
    target_y: u16,
) -> bool {
    actor_x.abs_diff(target_x) <= SOURCE_MAGIC_TARGET_X
        && actor_y.abs_diff(target_y) <= SOURCE_MAGIC_TARGET_Y
}

pub(crate) fn source_magic_destination_contains(
    dest_x: u16,
    dest_y: u16,
    target_x: u16,
    target_y: u16,
) -> bool {
    dest_x.abs_diff(target_x) <= SOURCE_MAGIC_DEST_X
        && dest_y.abs_diff(target_y) <= SOURCE_MAGIC_DEST_Y
}

pub(crate) fn source_teleport_in_range(
    actor_x: u16,
    actor_y: u16,
    target_x: u16,
    target_y: u16,
) -> bool {
    actor_x.abs_diff(target_x) <= SOURCE_TELEPORT_X
        && actor_y.abs_diff(target_y) <= SOURCE_TELEPORT_Y
}

pub(crate) fn source_is_projectile(move_code: i32) -> bool {
    matches!(move_code, 1..=5 | 8 | 10 | 11)
}

/// Convert selected-client projectile units/frame to a server deadline.
///
/// `KmMagic::OnMove` advances once per 40 ms frame and deletes at
/// `距离/速度`, or after 75 frames when no distance is configured.
pub(crate) fn source_projectile_delay(
    level: &SkillLevel,
    actor_x: u16,
    actor_y: u16,
    target_x: u16,
    target_y: u16,
) -> Duration {
    let speed = level.timing.projectile_speed.max(1) as u64;
    let configured_frames = if level.timing.max_distance > 0 {
        u64::try_from(level.timing.max_distance)
            .unwrap_or(u64::MAX)
            .div_ceil(speed)
    } else {
        SOURCE_DEFAULT_PROJECTILE_FRAMES
    };
    let dx = u64::from(actor_x.abs_diff(target_x));
    let dy = u64::from(actor_y.abs_diff(target_y));
    let target_distance = ((dx * dx + dy * dy) as f64).sqrt().ceil() as u64;
    let target_frames = target_distance.div_ceil(speed).max(1);
    let frames = target_frames.min(configured_frames).max(1);
    Duration::from_millis(frames.saturating_mul(1_000) / SOURCE_MAGIC_FRAMES_PER_SECOND)
}

pub(super) fn source_magic_frame_delay(frames: u64) -> Duration {
    Duration::from_millis(frames.saturating_mul(1_000) / SOURCE_MAGIC_FRAMES_PER_SECOND)
}

pub(super) fn source_projectile_max_frames(level: &SkillLevel) -> u64 {
    let speed = u64::try_from(level.timing.projectile_speed.max(1)).unwrap_or(1);
    if level.timing.max_distance > 0 {
        u64::try_from(level.timing.max_distance).unwrap_or(u64::MAX) / speed
    } else {
        SOURCE_DEFAULT_PROJECTILE_FRAMES
    }
    .max(1)
}

pub(super) fn source_fall_frames(level: &SkillLevel) -> u64 {
    350u64.div_ceil(u64::try_from(level.timing.projectile_speed.max(1)).unwrap_or(1))
}

/// One client-visible source magic object created when a cast is released.
///
/// The selected client represents falling objects with a 350 px screen-space
/// height. Random region falls create six objects, staggered by five 25 Hz
/// frames, and each object shares its phase with the authoritative impact
/// schedule used for damage and retirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SourceVisualReleaseObject {
    pub geometry_phase: u16,
    pub origin_x: u16,
    pub origin_y: u16,
    pub destination_x: u16,
    pub destination_y: u16,
    pub launch_delay: Duration,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn source_visual_release_objects(
    move_code: i32,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    direction: u8,
    geometry_seed: u64,
) -> Vec<SourceVisualReleaseObject> {
    // KmMagicList::OnFlyParallelLine (7), OnFlySector (8), OnFlyCircle (32)
    // and OnFlyDelayLine (3) build one flying object per ray; each needs its
    // own release so the client draws every ray, not only phase 0.
    let object_count = match move_code {
        2 => 7,
        3 => 8,
        4 => 32,
        5 | 11 => 3,
        20 | 21 => 6,
        _ => 1,
    };
    // OnFlyParallelLine offsets each origin sideways from the cast ray.
    let parallel_offset = |geometry_phase: u16| {
        let (ray_x, ray_y) =
            source_direction_vector(actor_x, actor_y, destination_x, destination_y);
        let offset = i32::from(geometry_phase.min(6)) - 3;
        (offset * 32 * ray_y / 1024, -offset * 16 * ray_x / 1024)
    };
    let shifted = |x: u16, y: u16, (dx, dy): (i32, i32)| {
        let clamp = |value: i32| value.clamp(0, i32::from(u16::MAX)) as u16;
        (clamp(i32::from(x) + dx), clamp(i32::from(y) + dy))
    };
    (0..object_count)
        .map(|geometry_phase| {
            if move_code == 2 {
                let offset = parallel_offset(geometry_phase);
                let (origin_x, origin_y) = shifted(actor_x, actor_y, offset);
                let (destination_x, destination_y) = shifted(destination_x, destination_y, offset);
                return SourceVisualReleaseObject {
                    geometry_phase,
                    origin_x,
                    origin_y,
                    destination_x,
                    destination_y,
                    launch_delay: Duration::ZERO,
                };
            }
            let (landing_x, landing_y) = source_movement_phase_center(
                move_code,
                geometry_phase,
                actor_x,
                actor_y,
                destination_x,
                destination_y,
                direction,
                geometry_seed,
            );
            let (origin_x, origin_y) = match move_code {
                14 | 20 => (landing_x, landing_y.saturating_sub(350)),
                15 | 21 => (landing_x.saturating_add(350), landing_y.saturating_sub(350)),
                _ => (actor_x, actor_y),
            };
            SourceVisualReleaseObject {
                geometry_phase,
                origin_x,
                origin_y,
                destination_x: landing_x,
                destination_y: landing_y,
                launch_delay: match move_code {
                    11 | 20 | 21 => source_magic_frame_delay(u64::from(geometry_phase) * 5),
                    // OnFlyDelayLine: `m_Delay = i * 10`.
                    5 => source_magic_frame_delay(u64::from(geometry_phase) * 10),
                    _ => Duration::ZERO,
                },
            }
        })
        .collect()
}

/// Expand one released selected-client movement pattern into server-owned
/// magic-object deadlines.
///
/// The phase values preserve `KmMagicList` construction order. Delays are
/// expressed in its 25 Hz activation frames: multi-trace/random uses five
/// frames, delayed lines/sectors use one, and firewalls pulse every thirteen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SourceImpactScheduleEntry {
    pub geometry_phase: u16,
    /// One-based activation number after this object's construction delay.
    pub geometry_step: u16,
    /// Inclusive/exclusive `CheckObst` distance multipliers. Both are zero for
    /// non-projectile one-shot geometry.
    pub projectile_begin: u16,
    pub projectile_end: u16,
    /// `KmObj::m_Timer` retained when this activation enters MAGIC_BLOW.
    pub timer_carry: u8,
    pub completes_object: bool,
    pub delay: Duration,
}

fn source_one_shot_impact(geometry_phase: u16, delay: Duration) -> SourceImpactScheduleEntry {
    SourceImpactScheduleEntry {
        geometry_phase,
        geometry_step: 0,
        projectile_begin: 0,
        projectile_end: 0,
        timer_carry: 0,
        completes_object: true,
        delay,
    }
}

fn source_animation_frame_ticks(value: &str) -> u64 {
    let interval = value.trim().parse::<i64>().unwrap_or(1);
    u64::try_from((interval + 2).max(1)).unwrap_or(1)
}

/// `KmMagic::OnMove` tests `CheckObst(2, 4)` while an object is sent off.
pub(super) const FIRST_FLIGHT_SAMPLE: u16 = 2;

fn source_flight_impacts(
    object_count: u16,
    launch_stagger_frames: u64,
    maximum_action: u64,
    send_frame_ticks: u64,
    fly_frame_ticks: u64,
) -> Vec<SourceImpactScheduleEntry> {
    let last_action = maximum_action.max(4);
    let move_frames = last_action.saturating_sub(3);
    let object_frames = send_frame_ticks.saturating_add(move_frames);
    let mut schedule = Vec::with_capacity(
        usize::from(object_count)
            .saturating_mul(usize::try_from(object_frames).unwrap_or(usize::MAX)),
    );
    for geometry_phase in 0..object_count {
        let launch = u64::from(geometry_phase).saturating_mul(launch_stagger_frames);
        for send_step in 1..=send_frame_ticks {
            schedule.push(SourceImpactScheduleEntry {
                geometry_phase,
                geometry_step: u16::try_from(send_step).unwrap_or(u16::MAX),
                projectile_begin: FIRST_FLIGHT_SAMPLE,
                projectile_end: 4,
                timer_carry: u8::try_from(send_step.saturating_sub(1) % send_frame_ticks.max(1))
                    .unwrap_or(u8::MAX),
                completes_object: false,
                delay: source_magic_frame_delay(launch.saturating_add(send_step)),
            });
        }
        for action in 4..=last_action {
            let activation = send_frame_ticks.saturating_add(action.saturating_sub(3));
            schedule.push(SourceImpactScheduleEntry {
                geometry_phase,
                geometry_step: u16::try_from(activation).unwrap_or(u16::MAX),
                projectile_begin: u16::try_from(action).unwrap_or(u16::MAX),
                projectile_end: u16::try_from(action.saturating_add(1)).unwrap_or(u16::MAX),
                timer_carry: u8::try_from(action.saturating_sub(4) % fly_frame_ticks.max(1))
                    .unwrap_or(u8::MAX),
                completes_object: action == last_action,
                delay: source_magic_frame_delay(launch.saturating_add(activation)),
            });
        }
    }
    schedule
}

pub(crate) fn source_impact_schedule(
    move_code: i32,
    learned_level: u8,
    level: &SkillLevel,
    animation: &SkillAnimationTiming,
    actor_x: u16,
    actor_y: u16,
    target_x: u16,
    target_y: u16,
) -> Vec<SourceImpactScheduleEntry> {
    let target_flight = source_projectile_delay(level, actor_x, actor_y, target_x, target_y);
    let flight_frames = source_projectile_max_frames(level);
    let send_frame_ticks = source_animation_frame_ticks(&animation.cast_time);
    let fly_frame_ticks = source_animation_frame_ticks(&animation.fly_time);
    let fall = source_magic_frame_delay(source_fall_frames(level));
    match move_code {
        // The selected client collision-checks every flying object on every
        // 40 ms `KmMagic::OnMove` activation, so each ray hits (and blows)
        // exactly when it reaches its target. Waiting until full flight
        // lets a near target move away and makes a wall behind that target
        // incorrectly win, so retain each object/frame explicitly.
        2 => source_flight_impacts(7, 0, flight_frames, send_frame_ticks, fly_frame_ticks),
        3 => source_flight_impacts(8, 0, flight_frames, send_frame_ticks, fly_frame_ticks),
        4 => source_flight_impacts(32, 0, flight_frames, send_frame_ticks, fly_frame_ticks),
        // OnFlySingleLine (KmMagicList.cpp:208-229): one MAGIC_FLY object
        // aimed by InitMoveKind, stepped by the same OnMove/CheckObst frames,
        // which leave out the first `2 * 速度` px (but see `first_hit_sample`).
        1 => source_flight_impacts(1, 0, flight_frames, send_frame_ticks, fly_frame_ticks),
        // OnFlyDelayLine: three objects launched `m_Delay = i * 10` apart.
        5 => source_flight_impacts(3, 10, flight_frames, send_frame_ticks, fly_frame_ticks),
        // Tracking direction is recomputed from the fixed cast origin to the
        // target's current position at every flight step.
        10 => source_flight_impacts(1, 0, flight_frames, send_frame_ticks, fly_frame_ticks),
        11 => source_flight_impacts(3, 5, flight_frames, send_frame_ticks, fly_frame_ticks),
        13 => {
            let count = u64::from((learned_level / 2 + 2).min(6));
            (0..count)
                .map(|phase| {
                    source_one_shot_impact(phase as u16, source_magic_frame_delay(phase * 5))
                })
                .collect()
        }
        14 | 15 => vec![source_one_shot_impact(0, fall)],
        18 => (0..6)
            .map(|phase| source_one_shot_impact(phase, Duration::ZERO))
            .collect(),
        19 => (0..6)
            .map(|phase| {
                source_one_shot_impact(phase, source_magic_frame_delay(u64::from(phase) * 5))
            })
            .collect(),
        20 | 21 => (0..6)
            .map(|phase| {
                source_one_shot_impact(phase, fall + source_magic_frame_delay(u64::from(phase) * 5))
            })
            .collect(),
        22 => (0..10)
            .map(|phase| source_one_shot_impact(phase, Duration::ZERO))
            .collect(),
        23 => (0..80)
            .map(|phase| source_one_shot_impact(phase, Duration::ZERO))
            .collect(),
        24 => (0..10)
            .map(|phase| source_one_shot_impact(phase, source_magic_frame_delay(u64::from(phase))))
            .collect(),
        25 => (0..80)
            .map(|phase| {
                source_one_shot_impact(phase, source_magic_frame_delay(u64::from(phase % 10)))
            })
            .collect(),
        26 | 27 => {
            let lifetime_frames = if level.timing.duration > 0 {
                u64::from(level.timing.duration) * SOURCE_MAGIC_FRAMES_PER_SECOND
            } else {
                SOURCE_DEFAULT_PROJECTILE_FRAMES
            };
            let pulse_count = lifetime_frames.div_ceil(13).max(1);
            let mut phases = Vec::with_capacity((pulse_count * 9) as usize);
            for pulse in 0..pulse_count {
                for piece in 0..9u64 {
                    let initial = if move_code == 27 {
                        piece.abs_diff(4)
                    } else {
                        0
                    };
                    phases.push(source_one_shot_impact(
                        u16::try_from(pulse * 9 + piece).unwrap_or(u16::MAX - 1),
                        source_magic_frame_delay(initial + pulse * 13),
                    ));
                }
            }
            phases
        }
        8 => vec![source_one_shot_impact(0, target_flight)],
        _ => vec![source_one_shot_impact(
            SOURCE_ALL_GEOMETRY_PHASES,
            Duration::ZERO,
        )],
    }
}

