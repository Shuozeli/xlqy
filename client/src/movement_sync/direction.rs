//! Source eight-way direction codes as unit vectors.

use bevy::math::Vec2;

pub(crate) use xlqy_movement::source_direction_vector;

/// The eight-way sheet row the actor renderer draws for a facing vector.
pub(crate) fn render_direction(facing: Vec2) -> i64 {
    ((facing.x.atan2(facing.y) * -1.0 / std::f32::consts::FRAC_PI_4).round() as i64).rem_euclid(8)
}
