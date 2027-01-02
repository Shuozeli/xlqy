use super::release_schedule::FIRST_FLIGHT_SAMPLE;
use super::*;

const SOURCE_MAGIC_SIN: [i32; 32] = [
    -1024, -1004, -946, -851, -724, -569, -392, -200, 0, 200, 392, 569, 724, 851, 946, 1004, 1024,
    1004, 946, 851, 724, 569, 392, 200, 0, -200, -392, -569, -724, -851, -946, -1004,
];
const SOURCE_MAGIC_COS: [i32; 32] = [
    0, -200, -392, -569, -724, -851, -946, -1004, -1024, -1004, -946, -851, -724, -569, -392, -200,
    0, 200, 392, 569, 724, 851, 946, 1004, 1024, 1004, 946, 851, 724, 569, 392, 200,
];

pub(super) fn source_area_rect_contains(
    center_x: i32,
    center_y: i32,
    target_x: u16,
    target_y: u16,
    range: i32,
) -> bool {
    let range = range.max(0);
    (center_x - i32::from(target_x)).abs() <= range
        && (center_y - i32::from(target_y)).abs() <= range / 2
}

pub(super) fn source_direction_vector(
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
) -> (i32, i32) {
    let dx = i32::from(destination_x) - i32::from(actor_x);
    let dy = i32::from(destination_y) - i32::from(actor_y);
    let squared = i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy);
    if squared <= 0 {
        return (0, 1024);
    }
    let distance = (squared as f64).sqrt() as i32;
    (dx * 1024 / distance, dy * 1024 / distance)
}

fn source_seed_next(seed: &mut u64) -> u32 {
    // The selected binary's global RNG is not portable. A cast-owned seed
    // preserves its observable rule (six independently scattered objects)
    // without trusting the browser or changing the pattern between release
    // and impact.
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 32) as u32
}

pub(super) fn source_random_region_centers(
    destination_x: u16,
    destination_y: u16,
    geometry_seed: u64,
) -> Vec<(i32, i32)> {
    let mut seed = geometry_seed;
    (0..6)
        .map(|_| {
            let mut random_x = (source_seed_next(&mut seed) % 4) as i32;
            let mut random_y = (source_seed_next(&mut seed) % 4) as i32;
            if source_seed_next(&mut seed) % 101 > 50 {
                random_x = -random_x;
            }
            if source_seed_next(&mut seed) % 101 > 50 {
                random_y = -random_y;
            }
            (
                i32::from(destination_x) + random_x * 32 + random_y * 32,
                i32::from(destination_y) + random_x * 16 - random_y * 16,
            )
        })
        .collect()
}

fn source_point_in_polygon(point: (i32, i32), vertices: &[(i32, i32)]) -> bool {
    let mut inside = false;
    let mut previous = vertices.len() - 1;
    for current in 0..vertices.len() {
        let (x1, y1) = vertices[current];
        let (x2, y2) = vertices[previous];
        if (y1 > point.1) != (y2 > point.1) {
            let crossing_x =
                i64::from(x2 - x1) * i64::from(point.1 - y1) / i64::from(y2 - y1) + i64::from(x1);
            if i64::from(point.0) < crossing_x {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

fn source_sector_only_contains(
    actor_x: u16,
    actor_y: u16,
    direction: u8,
    distance: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    const FLY_DIRECTION: [usize; 9] = [18, 14, 10, 6, 2, 30, 26, 22, 18];
    let direction = usize::from(direction.min(7));
    let distance = if distance > 0 { distance } else { 256 };
    let first = FLY_DIRECTION[direction + 1];
    let second = FLY_DIRECTION[direction];
    let vertices = [
        (
            i32::from(actor_x) + 16 * SOURCE_MAGIC_COS[first] / 1024,
            i32::from(actor_y) + 8 * SOURCE_MAGIC_SIN[first] / 1024,
        ),
        (
            i32::from(actor_x) + 16 * SOURCE_MAGIC_COS[second] / 1024,
            i32::from(actor_y) + 8 * SOURCE_MAGIC_SIN[second] / 1024,
        ),
        (
            i32::from(actor_x) + distance * SOURCE_MAGIC_COS[first] / 1024,
            i32::from(actor_y) + distance / 2 * SOURCE_MAGIC_SIN[first] / 1024,
        ),
        (
            i32::from(actor_x) + distance * SOURCE_MAGIC_COS[second] / 1024,
            i32::from(actor_y) + distance / 2 * SOURCE_MAGIC_SIN[second] / 1024,
        ),
    ];
    source_point_in_polygon((i32::from(target_x), i32::from(target_y)), &vertices)
}

fn source_ray_contains(
    origin_x: i32,
    origin_y: i32,
    ray_x: i32,
    ray_y: i32,
    isometric_half_y: bool,
    distance: i32,
    range: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    let point_x = i64::from(i32::from(target_x) - origin_x);
    let point_y =
        i64::from((i32::from(target_y) - origin_y) * if isometric_half_y { 2 } else { 1 });
    let distance = i64::from(if distance > 0 { distance } else { 600 });
    let range_squared = i64::from(range.max(0)).pow(2);
    let ray_x = i64::from(ray_x);
    let ray_y = i64::from(ray_y);
    let projection = point_x * ray_x + point_y * ray_y;
    if projection < 0 || projection > distance * 1024 {
        return false;
    }
    let cross = point_x * ray_y - point_y * ray_x;
    cross * cross <= range_squared * 1024 * 1024
}

fn source_circle_fly_ray_contains(
    actor_x: u16,
    actor_y: u16,
    ray_index: usize,
    distance: i32,
    range: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    source_ray_contains(
        i32::from(actor_x),
        i32::from(actor_y),
        SOURCE_MAGIC_COS[ray_index % 32],
        SOURCE_MAGIC_SIN[ray_index % 32],
        true,
        distance,
        range,
        target_x,
        target_y,
    )
}

fn source_circle_fly_contains(
    actor_x: u16,
    actor_y: u16,
    distance: i32,
    range: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    (0..32).any(|index| {
        source_circle_fly_ray_contains(actor_x, actor_y, index, distance, range, target_x, target_y)
    })
}

/// One source flying object: the origin `m_OrgX, m_OrgY`, the ray cosines
/// and `m_Circle` (halved Y step) of `geometry_phase` (KmMagicList.cpp
/// OnFlyParallelLine, OnFlySector, OnFlyCircle, OnFlyDelayLine, OnFlySingle/
/// MultiTrace). Every object moves `速度` per 40 ms along its own ray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SourceFlightRay {
    origin_x: u16,
    origin_y: u16,
    ray_x: i32,
    ray_y: i32,
    half_y: bool,
}

pub(super) fn source_projectile_step_vector(
    move_code: i32,
    geometry_phase: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
) -> Option<SourceFlightRay> {
    let toward = || source_direction_vector(actor_x, actor_y, destination_x, destination_y);
    let from_actor = |(ray_x, ray_y): (i32, i32), half_y| SourceFlightRay {
        origin_x: actor_x,
        origin_y: actor_y,
        ray_x,
        ray_y,
        half_y,
    };
    match move_code {
        2 => {
            let (ray_x, ray_y) = toward();
            let offset = i32::from(geometry_phase.min(6)) - 3;
            let clamp = |value: i32| value.clamp(0, i32::from(u16::MAX)) as u16;
            Some(SourceFlightRay {
                origin_x: clamp(i32::from(actor_x) + offset * 32 * ray_y / 1024),
                origin_y: clamp(i32::from(actor_y) - offset * 16 * ray_x / 1024),
                ray_x,
                ray_y,
                half_y: false,
            })
        }
        3 => {
            // The owner faces its destination (`KmNpc::DoMagic` GetDir).
            let direction = crate::movement::source_direction_from_vector(
                i32::from(destination_x) - i32::from(actor_x),
                i32::from(destination_y) - i32::from(actor_y),
            );
            let start = (i32::from(direction.min(7)) * 4 - 12).rem_euclid(32);
            let ray_index = (start + i32::from(geometry_phase.min(7))).rem_euclid(32) as usize;
            Some(from_actor(
                (SOURCE_MAGIC_SIN[ray_index], SOURCE_MAGIC_COS[ray_index]),
                true,
            ))
        }
        4 => {
            let ray_index = usize::from(geometry_phase.min(31));
            Some(from_actor(
                (SOURCE_MAGIC_COS[ray_index], SOURCE_MAGIC_SIN[ray_index]),
                true,
            ))
        }
        1 | 5 | 10 | 11 => Some(from_actor(toward(), false)),
        _ => None,
    }
}

pub(super) fn source_projectile_position(ray: SourceFlightRay, distance: i32) -> (i32, i32) {
    (
        i32::from(ray.origin_x) + distance * ray.ray_x / 1024,
        i32::from(ray.origin_y)
            + if ray.half_y {
                distance / 2 * ray.ray_y / 1024
            } else {
                distance * ray.ray_y / 1024
            },
    )
}

pub(super) fn source_projectile_world_point(ray: SourceFlightRay, distance: i32) -> (u16, u16) {
    let (x, y) = source_projectile_position(ray, distance);
    (
        u16::try_from(x.clamp(0, i32::from(u16::MAX))).expect("clamped projectile x"),
        u16::try_from(y.clamp(0, i32::from(u16::MAX))).expect("clamped projectile y"),
    )
}

#[cfg(test)]
/// Return the first point collision-checked by one 25 Hz projectile step.
///
/// `KmMagic::CheckObst(begin, end)` starts at `begin * speed`; it does not
/// recheck the segment between the caster and that point on every activation.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_projectile_step_startpoint(
    move_code: i32,
    geometry_phase: u16,
    projectile_begin: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    speed: i32,
) -> Option<(u16, u16)> {
    let ray = source_projectile_step_vector(
        move_code,
        geometry_phase,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
    )?;
    let distance = i32::from(projectile_begin).saturating_mul(speed.max(1));
    Some(source_projectile_world_point(ray, distance))
}

/// Return the last point collision-checked by one 25 Hz projectile step.
///
/// This is used to stop a server-owned object at a wall even when no entity
/// occupies that frame's collision rectangles.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_projectile_step_endpoint(
    move_code: i32,
    geometry_phase: u16,
    projectile_end: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    speed: i32,
) -> Option<(u16, u16)> {
    if projectile_end == 0 {
        return None;
    }
    let ray = source_projectile_step_vector(
        move_code,
        geometry_phase,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
    )?;
    let speed = speed.max(1);
    let distance = i32::from(projectile_end)
        .saturating_mul(speed)
        .saturating_sub(1)
        .max(0);
    Some(source_projectile_world_point(ray, distance))
}

/// Where the hit test of a step begins.
///
/// The original never tests the first `2 * speed` px of a flight. Its monsters
/// held their cell, so nobody stood that close. Nobody holds a cell in 3.0: a
/// hero can stand on the monster, and every shot flew past it. So an object
/// aimed at one target (move 1, 5, 10 and 11) is tested from the caster on. A
/// fan or a circle keeps the gap; all its objects would hit at once.
pub(crate) fn first_hit_sample(move_code: i32, projectile_begin: u16) -> u16 {
    if projectile_begin == FIRST_FLIGHT_SAMPLE && matches!(move_code, 1 | 5 | 10 | 11) {
        0
    } else {
        projectile_begin
    }
}

/// Return the first exact source sample whose collision rectangle contains
/// the target during one projectile activation.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_projectile_step_hit_point(
    move_code: i32,
    geometry_phase: u16,
    projectile_begin: u16,
    projectile_end: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    speed: i32,
    range: i32,
    target_x: u16,
    target_y: u16,
) -> Option<(u16, u16)> {
    if projectile_end <= projectile_begin {
        return None;
    }
    let ray = source_projectile_step_vector(
        move_code,
        geometry_phase,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
    )?;
    let speed = speed.max(1);
    let begin = i32::from(projectile_begin).saturating_mul(speed);
    let end = i32::from(projectile_end).saturating_mul(speed);
    // The step is a straight line, so a target clear of the box around it is
    // clear of every unit of it. That is nearly everyone on a map.
    let (first_x, first_y) = source_projectile_position(ray, begin);
    let (last_x, last_y) = source_projectile_position(ray, end - 1);
    let clear = |target: u16, first: i32, last: i32, range: i32| {
        let target = i32::from(target);
        target < first.min(last) - range || target > first.max(last) + range
    };
    let reach = range.max(0);
    if clear(target_x, first_x, last_x, reach) || clear(target_y, first_y, last_y, reach / 2) {
        return None;
    }
    (begin..end).find_map(|distance| {
        let (x, y) = source_projectile_position(ray, distance);
        source_area_rect_contains(x, y, target_x, target_y, range)
            .then(|| source_projectile_world_point(ray, distance))
    })
}

/// Return the first exact source sample accepted by a caller-owned collision
/// predicate during one projectile activation.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_projectile_step_first_point_where(
    move_code: i32,
    geometry_phase: u16,
    projectile_begin: u16,
    projectile_end: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    speed: i32,
    mut predicate: impl FnMut(u16, u16) -> bool,
) -> Option<(u16, u16)> {
    if projectile_end <= projectile_begin {
        return None;
    }
    let ray = source_projectile_step_vector(
        move_code,
        geometry_phase,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
    )?;
    let speed = speed.max(1);
    let begin = i32::from(projectile_begin).saturating_mul(speed);
    let end = i32::from(projectile_end).saturating_mul(speed);
    (begin..end).find_map(|distance| {
        let point = source_projectile_world_point(ray, distance);
        predicate(point.0, point.1).then_some(point)
    })
}

#[cfg(test)]
/// Test the exact collision rectangles traversed during one source 40 ms
/// projectile activation. Tracking destinations are supplied from the
/// authoritative entity's current coordinates by the caller.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_projectile_step_contains(
    move_code: i32,
    geometry_phase: u16,
    projectile_begin: u16,
    projectile_end: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    speed: i32,
    range: i32,
    max_distance: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    if projectile_begin == 0 && projectile_end == 0 {
        return source_movement_phase_contains(
            move_code,
            geometry_phase,
            actor_x,
            actor_y,
            destination_x,
            destination_y,
            0,
            0,
            range,
            max_distance,
            target_x,
            target_y,
        );
    }
    source_projectile_step_hit_point(
        move_code,
        geometry_phase,
        projectile_begin,
        projectile_end,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
        speed,
        range,
        target_x,
        target_y,
    )
    .is_some()
}

/// Test an authoritative NPC against the raw selected-client movement shape.
///
/// This is deliberately separate from the selected server's broad
/// caster/destination anti-cheat rectangles; both gates must pass.
pub(crate) fn source_movement_contains(
    move_code: i32,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    direction: u8,
    geometry_seed: u64,
    range: i32,
    distance: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    match move_code {
        1 | 5 | 8 => source_movement_phase_contains(
            move_code,
            0,
            actor_x,
            actor_y,
            destination_x,
            destination_y,
            direction,
            geometry_seed,
            range,
            distance,
            target_x,
            target_y,
        ),
        2 => (0..7).any(|phase| {
            source_movement_phase_contains(
                move_code,
                phase,
                actor_x,
                actor_y,
                destination_x,
                destination_y,
                direction,
                geometry_seed,
                range,
                distance,
                target_x,
                target_y,
            )
        }),
        3 => (0..8).any(|phase| {
            source_movement_phase_contains(
                move_code,
                phase,
                actor_x,
                actor_y,
                destination_x,
                destination_y,
                direction,
                geometry_seed,
                range,
                distance,
                target_x,
                target_y,
            )
        }),
        0 | 17 => source_area_rect_contains(
            i32::from(actor_x),
            i32::from(actor_y),
            target_x,
            target_y,
            range,
        ),
        4 => source_circle_fly_contains(actor_x, actor_y, distance, range, target_x, target_y),
        16 | 28 => source_area_rect_contains(
            i32::from(destination_x),
            i32::from(destination_y),
            target_x,
            target_y,
            range,
        ),
        18..=21 => source_random_region_centers(destination_x, destination_y, geometry_seed)
            .into_iter()
            .any(|(x, y)| source_area_rect_contains(x, y, target_x, target_y, range)),
        22 | 24 => {
            let (cos_x, cos_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            (1..=10).any(|step| {
                source_area_rect_contains(
                    i32::from(actor_x) + step * 32 * cos_x / 1024,
                    i32::from(actor_y) + step * 32 * cos_y / 1024,
                    target_x,
                    target_y,
                    range,
                )
            })
        }
        23 | 25 => {
            let mut fly_direction = (i32::from(direction.min(7)) * 4 - 12).rem_euclid(32) as usize;
            (0..8).any(|_| {
                let current = fly_direction;
                fly_direction = (fly_direction + 1) % 32;
                (1..=10).any(|step| {
                    source_area_rect_contains(
                        i32::from(actor_x) + step * 32 * SOURCE_MAGIC_SIN[current] / 1024,
                        i32::from(actor_y) + step * 16 * SOURCE_MAGIC_COS[current] / 1024,
                        target_x,
                        target_y,
                        range,
                    )
                })
            })
        }
        26 | 27 => (-4..=4).any(|offset| {
            let (x, y) = match direction.min(7) {
                0 | 4 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y),
                ),
                1 | 5 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) + offset * 16,
                ),
                2 | 6 => (
                    i32::from(destination_x),
                    i32::from(destination_y) + offset * 16,
                ),
                _ => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) - offset * 16,
                ),
            };
            source_area_rect_contains(x, y, target_x, target_y, range)
        }),
        29 => {
            source_sector_only_contains(actor_x, actor_y, direction, distance, target_x, target_y)
        }
        // Locked and tracking objects are narrowed to the selected target by
        // the caller. Unknown movement values fail closed.
        10..=15 | 30 => true,
        _ => false,
    }
}

/// Test one concrete `KmMagicList` object rather than the union of its
/// movement pattern. `SOURCE_ALL_GEOMETRY_PHASES` retains the single-object
/// and compatibility path.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_movement_phase_contains(
    move_code: i32,
    geometry_phase: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    direction: u8,
    geometry_seed: u64,
    range: i32,
    distance: i32,
    target_x: u16,
    target_y: u16,
) -> bool {
    if geometry_phase == SOURCE_ALL_GEOMETRY_PHASES {
        return source_movement_contains(
            move_code,
            actor_x,
            actor_y,
            destination_x,
            destination_y,
            direction,
            geometry_seed,
            range,
            distance,
            target_x,
            target_y,
        );
    }
    match move_code {
        1 | 5 | 8 => {
            let (ray_x, ray_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            source_ray_contains(
                i32::from(actor_x),
                i32::from(actor_y),
                ray_x,
                ray_y,
                false,
                distance,
                range,
                target_x,
                target_y,
            )
        }
        2 => {
            let (ray_x, ray_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            let offset = i32::from(geometry_phase.min(6)) - 3;
            source_ray_contains(
                i32::from(actor_x) + offset * 32 * ray_y / 1024,
                i32::from(actor_y) - offset * 16 * ray_x / 1024,
                ray_x,
                ray_y,
                false,
                distance,
                range,
                target_x,
                target_y,
            )
        }
        3 => {
            let start = (i32::from(direction.min(7)) * 4 - 12).rem_euclid(32);
            let ray_index = (start + i32::from(geometry_phase.min(7))).rem_euclid(32) as usize;
            source_ray_contains(
                i32::from(actor_x),
                i32::from(actor_y),
                SOURCE_MAGIC_SIN[ray_index],
                SOURCE_MAGIC_COS[ray_index],
                true,
                distance,
                range,
                target_x,
                target_y,
            )
        }
        4 => source_circle_fly_ray_contains(
            actor_x,
            actor_y,
            usize::from(geometry_phase.min(31)),
            distance,
            range,
            target_x,
            target_y,
        ),
        18..=21 => source_random_region_centers(destination_x, destination_y, geometry_seed)
            .get(usize::from(geometry_phase.min(5)))
            .is_some_and(|&(x, y)| source_area_rect_contains(x, y, target_x, target_y, range)),
        22 | 24 => {
            let (cos_x, cos_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            let step = i32::from(geometry_phase.min(9)) + 1;
            source_area_rect_contains(
                i32::from(actor_x) + step * 32 * cos_x / 1024,
                i32::from(actor_y) + step * 32 * cos_y / 1024,
                target_x,
                target_y,
                range,
            )
        }
        23 | 25 => {
            let phase = geometry_phase.min(79);
            let ray = i32::from(phase / 10);
            let step = i32::from(phase % 10) + 1;
            let start = (i32::from(direction.min(7)) * 4 - 12).rem_euclid(32);
            let ray_index = (start + ray).rem_euclid(32) as usize;
            source_area_rect_contains(
                i32::from(actor_x) + step * 32 * SOURCE_MAGIC_SIN[ray_index] / 1024,
                i32::from(actor_y) + step * 16 * SOURCE_MAGIC_COS[ray_index] / 1024,
                target_x,
                target_y,
                range,
            )
        }
        26 | 27 => {
            let offset = i32::from(geometry_phase % 9) - 4;
            let (x, y) = match direction.min(7) {
                0 | 4 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y),
                ),
                1 | 5 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) + offset * 16,
                ),
                2 | 6 => (
                    i32::from(destination_x),
                    i32::from(destination_y) + offset * 16,
                ),
                _ => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) - offset * 16,
                ),
            };
            source_area_rect_contains(x, y, target_x, target_y, range)
        }
        _ => source_movement_contains(
            move_code,
            actor_x,
            actor_y,
            destination_x,
            destination_y,
            direction,
            geometry_seed,
            range,
            distance,
            target_x,
            target_y,
        ),
    }
}

/// Return the selected-client visual anchor for one completed geometry
/// object. Damage containment and presentation must use the same phase math;
/// otherwise non-projectile area skills finish server-side without ever
/// telling the client where to play their declared explosion.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_movement_phase_center(
    move_code: i32,
    geometry_phase: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    direction: u8,
    geometry_seed: u64,
) -> (u16, u16) {
    let clamp = |value: i32| value.clamp(0, i32::from(u16::MAX)) as u16;
    match move_code {
        17 | 29 => (actor_x, actor_y),
        18..=21 => source_random_region_centers(destination_x, destination_y, geometry_seed)
            .get(usize::from(geometry_phase.min(5)))
            .map(|&(x, y)| (clamp(x), clamp(y)))
            .unwrap_or((destination_x, destination_y)),
        22 | 24 => {
            let (cos_x, cos_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            let step = i32::from(geometry_phase.min(9)) + 1;
            (
                clamp(i32::from(actor_x) + step * 32 * cos_x / 1024),
                clamp(i32::from(actor_y) + step * 32 * cos_y / 1024),
            )
        }
        23 | 25 => {
            let phase = geometry_phase.min(79);
            let ray = i32::from(phase / 10);
            let step = i32::from(phase % 10) + 1;
            let start = (i32::from(direction.min(7)) * 4 - 12).rem_euclid(32);
            let ray_index = (start + ray).rem_euclid(32) as usize;
            (
                clamp(i32::from(actor_x) + step * 32 * SOURCE_MAGIC_SIN[ray_index] / 1024),
                clamp(i32::from(actor_y) + step * 16 * SOURCE_MAGIC_COS[ray_index] / 1024),
            )
        }
        26 | 27 => {
            let offset = i32::from(geometry_phase % 9) - 4;
            let (x, y) = match direction.min(7) {
                0 | 4 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y),
                ),
                1 | 5 => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) + offset * 16,
                ),
                2 | 6 => (
                    i32::from(destination_x),
                    i32::from(destination_y) + offset * 16,
                ),
                _ => (
                    i32::from(destination_x) + offset * 32,
                    i32::from(destination_y) - offset * 16,
                ),
            };
            (clamp(x), clamp(y))
        }
        _ => (destination_x, destination_y),
    }
}

/// Source `m_X, m_Y` when a completed magic object enters MAGIC_BLOW.
///
/// Extends [`source_movement_phase_center`] with `m_Pos = 位置 * 16`, which
/// `KmMagic` adds to Y for OWNER, LOCK (with a victim), fall, wall and
/// SECTOR objects but never for MAGIC_FIXED or flying objects
/// (KmMagic.cpp:167-199, 252, 382-410, 440, 479). Eight-direction OWNER and
/// SECTOR objects blow at fixed offsets from the caster (KmMagic.cpp:231-232,
/// 274-275), and sloped falls stop `350 - n * 速度` short of the landing X.
/// `victim` is the selected OWNER/LOCK `m_Victim` position.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_blow_point(
    move_code: i32,
    source_directions: i32,
    position: i32,
    speed: i32,
    geometry_phase: u16,
    actor_x: u16,
    actor_y: u16,
    destination_x: u16,
    destination_y: u16,
    direction: u8,
    geometry_seed: u64,
    victim: Option<(u16, u16)>,
) -> (u16, u16) {
    let clamp = |value: i32| value.clamp(0, i32::from(u16::MAX)) as u16;
    let offset =
        |(x, y): (u16, u16), dx: i32, dy: i32| (clamp(i32::from(x) + dx), clamp(i32::from(y) + dy));
    let ground = position.saturating_mul(16);
    let actor = (actor_x, actor_y);
    let center = source_movement_phase_center(
        move_code,
        geometry_phase,
        actor_x,
        actor_y,
        destination_x,
        destination_y,
        direction,
        geometry_seed,
    );
    match move_code {
        0 | 17 if source_directions == 8 => {
            const FLY_DIR: [usize; 8] = [16, 12, 8, 4, 0, 28, 24, 20];
            let ray = FLY_DIR[usize::from(direction.min(7))];
            offset(
                actor,
                10 * SOURCE_MAGIC_COS[ray] / 1024,
                16 * SOURCE_MAGIC_SIN[ray] / 1024,
            )
        }
        0 => offset(victim.unwrap_or(actor), 0, ground),
        17 => offset(actor, 0, ground),
        29 if source_directions == 8 => {
            let (cos_x, cos_y) =
                source_direction_vector(actor_x, actor_y, destination_x, destination_y);
            offset(actor, 32 * cos_x / 1024, 16 * cos_y / 1024)
        }
        29 => offset(actor, 0, ground),
        12 | 13 | 30 => match victim {
            Some(victim) => offset(victim, 0, ground),
            None => center,
        },
        14 | 20 | 26..=28 => offset(center, 0, ground),
        15 | 21 => {
            let speed = speed.max(1);
            let height = 350 - (349 / speed + 1) * speed;
            offset(center, height, ground)
        }
        _ => center,
    }
}

// ── Skill catalogue ─────────────────────────────────────────────────────────

