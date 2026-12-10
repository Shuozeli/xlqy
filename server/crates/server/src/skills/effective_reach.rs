//! How far from its caster an attack skill aimed at a target still covers it.
//!
//! The server accepts any aim inside the 400x300 magic rectangle
//! (`source_magic_target_in_range`), and most attack skills land where they
//! are aimed (tracking, locking and destination regions) or fly far enough
//! (700-800 px rays). The others are drawn from the caster
//! (`source_movement_contains`): an owner region (moves 0 and 17, e.g.
//! 须弥显圣刃, 燎原十方) covers only `aoe x aoe/2` around the caster, the
//! line and sector-line walks (22-25) end ten 32 px steps out, and the
//! eight-direction sector (29) ends at its `距离`. Cast from 400 px those
//! hit nothing: the companion fought on while the Assistant stood and kept
//! casting (player bug #12).

use super::{SkillLevel, SkillTemplate, SOURCE_MAGIC_TARGET_X, SOURCE_MAGIC_TARGET_Y};

/// Ten 32 px steps of the line and sector-line walks (moves 22-25).
const WALK_REACH: i32 = 10 * 32;
/// `source_sector_only_contains` default without a configured distance.
const SECTOR_DEFAULT_DISTANCE: i32 = 256;
/// The sector is a 45° wedge closed by a straight chord: its nearest far
/// edge is `distance x cos 22.5°` out (92.4%).
const SECTOR_CHORD_PERCENT: i32 = 92;
/// Never ask the Assistant to stand closer than one source cell.
const MIN_REACH: (u16, u16) = (32, 16);

/// An axis-aligned box inside an isometric `radius` (`dx² + 4dy² <= r²`),
/// the only shape the Assistant's range checks and route arrivals use.
fn inscribed(radius: i32) -> (i32, i32) {
    let half = (f64::from(radius.max(0)) / std::f64::consts::SQRT_2).floor() as i32;
    (half, half / 2)
}

/// The `(dx, dy)` box around the caster in which a cast aimed at the
/// target still covers it, never larger than the magic rectangle.
pub(crate) fn source_skill_effective_reach(
    template: &SkillTemplate,
    level: &SkillLevel,
) -> (u16, u16) {
    let aoe = level.timing.aoe_range.max(0);
    let (x, y) = match template.move_code {
        // MOVE_LOCK_REGION: the 128x64 lock box.
        30 => (128, 64),
        0 | 17 => (aoe, aoe / 2),
        22..=25 => inscribed(WALK_REACH),
        29 => inscribed(
            if level.timing.max_distance > 0 {
                level.timing.max_distance
            } else {
                SECTOR_DEFAULT_DISTANCE
            } * SECTOR_CHORD_PERCENT
                / 100,
        ),
        _ => (
            i32::from(SOURCE_MAGIC_TARGET_X),
            i32::from(SOURCE_MAGIC_TARGET_Y),
        ),
    };
    let clamp = |value: i32, max: u16, min: u16| {
        u16::try_from(value.clamp(0, i32::from(max)))
            .unwrap_or(max)
            .max(min)
    };
    (
        clamp(x, SOURCE_MAGIC_TARGET_X, MIN_REACH.0),
        clamp(y, SOURCE_MAGIC_TARGET_Y, MIN_REACH.1),
    )
}

#[cfg(test)]
#[path = "effective_reach_tests.rs"]
mod tests;
