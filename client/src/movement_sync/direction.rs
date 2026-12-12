//! Source eight-way direction codes as unit vectors.

use bevy::math::Vec2;

pub(crate) use xlqy_movement::source_direction_vector;

/// The eight-way sheet row the actor renderer draws for a facing vector.
pub(crate) fn render_direction(facing: Vec2) -> i64 {
    ((facing.x.atan2(facing.y) * -1.0 / std::f32::consts::FRAC_PI_4).round() as i64).rem_euclid(8)
}

/// The sheet row the local hero is drawn with: the settled direction of a Run
/// (no one-cell staircase flashes on a mount), otherwise its facing.
pub(crate) fn hero_direction(walker: &xlqy_movement::Walker) -> i64 {
    walker
        .shown_run_direction()
        .map_or_else(|| render_direction(walker.facing), i64::from)
}
