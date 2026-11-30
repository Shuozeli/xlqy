//! Source-compatible player movement math.
//!
//! The original client advances twice as fast on the X axis as on Y and emits
//! one position checkpoint every `1280 / speed` milliseconds.  Keeping these
//! rules in the platform-agnostic core prevents the render frame rate from
//! changing the wire protocol's movement budget.

pub const SOURCE_BASE_SPEED: u8 = 4;
pub const SOURCE_MIN_SPEED: u8 = 1;
pub const SOURCE_MAX_SPEED: u8 = 10;
pub const SOURCE_TICK_MS: f32 = 40.0;
pub const SOURCE_CHECKPOINT_SPAN_MS: f32 = 1_280.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovementStep {
    pub x: f32,
    pub y: f32,
    pub reached: bool,
}

/// Result of advancing whole source ticks toward one path point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceTickStep {
    pub step: MovementStep,
    /// Ticks spent; less than requested only when the point was reached.
    pub ticks_used: u32,
}

/// Advance up to `ticks` whole 40 ms source ticks toward `waypoint`, like
/// `KmNpc::OnRun`: each tick moves `speed * 2` pixels on X and `speed` on Y,
/// each axis clamped at the point. Ticks left after reaching the point are
/// not spent, so the caller can carry them into the next path segment.
pub fn advance_source_ticks(
    position: (f32, f32),
    waypoint: (f32, f32),
    speed: u8,
    ticks: u32,
) -> SourceTickStep {
    let speed = f32::from(clamp_source_speed(i64::from(speed)));
    let (step_x, step_y) = (speed * 2.0, speed);
    let ticks_to_x = ((position.0 - waypoint.0).abs() / step_x).ceil();
    let ticks_to_y = ((position.1 - waypoint.1).abs() / step_y).ceil();
    let needed = ticks_to_x.max(ticks_to_y) as u32;
    let ticks_used = needed.min(ticks);
    let amount = ticks_used as f32;
    let x = approach(position.0, waypoint.0, step_x * amount);
    let y = approach(position.1, waypoint.1, step_y * amount);
    SourceTickStep {
        step: MovementStep {
            x,
            y,
            reached: x == waypoint.0 && y == waypoint.1,
        },
        ticks_used,
    }
}

pub fn clamp_source_speed(speed: i64) -> u8 {
    speed.clamp(i64::from(SOURCE_MIN_SPEED), i64::from(SOURCE_MAX_SPEED)) as u8
}

pub fn source_axis_pixels_per_second(speed: u8) -> (f32, f32) {
    let speed = clamp_source_speed(i64::from(speed)) as f32;
    let ticks_per_second = 1_000.0 / SOURCE_TICK_MS;
    (speed * 2.0 * ticks_per_second, speed * ticks_per_second)
}

pub fn source_checkpoint_interval_seconds(speed: u8) -> f32 {
    SOURCE_CHECKPOINT_SPAN_MS / f32::from(clamp_source_speed(i64::from(speed))) / 1_000.0
}

fn approach(value: f32, target: f32, amount: f32) -> f32 {
    if value < target {
        (value + amount).min(target)
    } else if value > target {
        (value - amount).max(target)
    } else {
        value
    }
}

/// Advance toward one source waypoint for `seconds` of render time.
pub fn advance_source_waypoint(
    position: (f32, f32),
    waypoint: (f32, f32),
    speed: u8,
    seconds: f32,
) -> MovementStep {
    let seconds = seconds.max(0.0);
    let (x_per_second, y_per_second) = source_axis_pixels_per_second(speed);
    let x = approach(position.0, waypoint.0, x_per_second * seconds);
    let y = approach(position.1, waypoint.1, y_per_second * seconds);
    MovementStep {
        x,
        y,
        reached: x == waypoint.0 && y == waypoint.1,
    }
}

/// Original eight-way direction thresholds (`0=south`, then clockwise).
pub fn source_direction_from_vector(dx: f32, dy: f32) -> u8 {
    if dx.abs() <= f32::EPSILON {
        return if dy >= 0.0 { 0 } else { 4 };
    }
    if dy.abs() <= f32::EPSILON {
        return if dx >= 0.0 { 6 } else { 2 };
    }
    let tangent = ((dy * 1_000.0) / dx).abs();
    if tangent >= 1_207.0 {
        return if dy > 0.0 { 0 } else { 4 };
    }
    if tangent >= 207.0 {
        return if dx > 0.0 {
            if dy > 0.0 {
                7
            } else {
                5
            }
        } else if dy > 0.0 {
            1
        } else {
            3
        };
    }
    if dx > 0.0 {
        6
    } else {
        2
    }
}

/// Clamp a visual coordinate into the Windows protocol's unsigned 16-bit field.
pub fn source_coordinate(value: f32) -> u16 {
    value.round().clamp(0.0, f32::from(u16::MAX)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_cell_at_speed_six_takes_six_whole_ticks_like_on_run() {
        // Arrange: 64 px on X at 12 px per tick needs ceil(64 / 12) = 6 ticks.
        let (from, to) = ((0.0, 0.0), (64.0, 0.0));

        // Act
        let result = advance_source_ticks(from, to, 6, 10);

        // Assert
        assert!(result.step.reached);
        assert_eq!(result.ticks_used, 6);
    }

    #[test]
    fn partial_ticks_move_whole_source_steps_on_both_axes() {
        // Arrange
        let (from, to) = ((0.0, 0.0), (64.0, 32.0));

        // Act
        let result = advance_source_ticks(from, to, 4, 2);

        // Assert
        assert_eq!((result.step.x, result.step.y), (16.0, 8.0));
        assert!(!result.step.reached);
        assert_eq!(result.ticks_used, 2);
    }

    #[test]
    fn zero_ticks_do_not_move() {
        // Arrange
        let (from, to) = ((10.0, 10.0), (74.0, 42.0));

        // Act
        let result = advance_source_ticks(from, to, 4, 0);

        // Assert
        assert_eq!((result.step.x, result.step.y), from);
        assert_eq!(result.ticks_used, 0);
    }

    #[test]
    fn base_speed_matches_source_axes_and_checkpoint_cadence() {
        assert_eq!(source_axis_pixels_per_second(4), (200.0, 100.0));
        assert_eq!(source_checkpoint_interval_seconds(4), 0.32);
    }

    #[test]
    fn waypoint_advance_uses_two_to_one_source_axes() {
        let step = advance_source_waypoint((100.0, 100.0), (300.0, 300.0), 4, 0.32);
        assert_eq!(
            step,
            MovementStep {
                x: 164.0,
                y: 132.0,
                reached: false
            }
        );
        let arrived = advance_source_waypoint((290.0, 290.0), (300.0, 300.0), 4, 0.32);
        assert_eq!(
            arrived,
            MovementStep {
                x: 300.0,
                y: 300.0,
                reached: true
            }
        );
    }

    #[test]
    fn direction_thresholds_match_server_and_canvas() {
        assert_eq!(source_direction_from_vector(0.0, 32.0), 0);
        assert_eq!(source_direction_from_vector(-64.0, 32.0), 1);
        assert_eq!(source_direction_from_vector(-64.0, 0.0), 2);
        assert_eq!(source_direction_from_vector(-64.0, -32.0), 3);
        assert_eq!(source_direction_from_vector(0.0, -32.0), 4);
        assert_eq!(source_direction_from_vector(64.0, -32.0), 5);
        assert_eq!(source_direction_from_vector(64.0, 0.0), 6);
        assert_eq!(source_direction_from_vector(64.0, 32.0), 7);
    }

    #[test]
    fn wire_coordinates_are_rounded_and_clamped() {
        assert_eq!(source_coordinate(-1.0), 0);
        assert_eq!(source_coordinate(12.6), 13);
        assert_eq!(source_coordinate(70_000.0), u16::MAX);
    }
}
