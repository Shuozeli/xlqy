//! Source eight-way direction codes as unit vectors.

use bevy::math::Vec2;

pub(crate) fn source_direction_vector(direction: u8) -> Vec2 {
    match direction % 8 {
        0 => Vec2::new(0.0, 1.0),
        1 => Vec2::new(-1.0, 1.0).normalize(),
        2 => Vec2::new(-1.0, 0.0),
        3 => Vec2::new(-1.0, -1.0).normalize(),
        4 => Vec2::new(0.0, -1.0),
        5 => Vec2::new(1.0, -1.0).normalize(),
        6 => Vec2::new(1.0, 0.0),
        _ => Vec2::new(1.0, 1.0).normalize(),
    }
}

/// The eight-way sheet row the actor renderer draws for a facing vector.
pub(crate) fn render_direction(facing: Vec2) -> i64 {
    ((facing.x.atan2(facing.y) * -1.0 / std::f32::consts::FRAC_PI_4).round() as i64).rem_euclid(8)
}
