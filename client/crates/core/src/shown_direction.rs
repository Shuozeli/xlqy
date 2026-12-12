//! Which way a running actor is drawn on a staircase route.
//!
//! `KmMapPath::FindPath` walks cell centres, so a run between two of the eight
//! directions alternates one-cell legs (right, down-right, right, ...).
//! `KmNpc::OnRun` turns the sprite at every path point. On foot a cell lasts
//! 320 ms and that reads as a turn; a mount crosses it in 140 ms or less, and
//! the sprite flashes between two directions. A one-step change that the route
//! takes back at once is therefore not drawn.

use crate::{source_axis_pixels_per_second, source_direction_from_vector};

/// A leg at least this long is drawn as a turn (a foot cell lasts 320 ms).
const TURN_SECONDS: f32 = 0.3;
/// How far ahead the route is compared.
const LOOKAHEAD_SECONDS: f32 = 1.0;
/// The new direction must lead by this factor to replace the shown one, so an
/// evenly mixed route keeps one direction.
const TURN_SHARE: f32 = 2.0;

/// The direction to draw at `position` with `route` still ahead, given the
/// `shown` one. `None` when no route point lies ahead.
pub fn shown_run_direction(
    shown: Option<u8>,
    position: (f32, f32),
    route: impl IntoIterator<Item = (f32, f32)>,
    speed: u8,
) -> Option<u8> {
    let (x_per_second, y_per_second) = source_axis_pixels_per_second(speed);
    let mut from = position;
    let mut legs = route.into_iter().filter_map(|to| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        from = to;
        let seconds = (dx.abs() / x_per_second).max(dy.abs() / y_per_second);
        (seconds > 0.0).then(|| (source_direction_from_vector(dx, dy), seconds))
    });
    let (next, mut straight) = legs.next()?;
    let Some(shown) = shown.filter(|shown| {
        // Equal or sharper than one step: draw it.
        matches!((next + 8 - shown) % 8, 1 | 7)
    }) else {
        return Some(next);
    };
    let (mut ahead, mut kept, mut turned) = (straight, 0.0, straight);
    let mut turns_again = false;
    for (direction, seconds) in legs {
        if ahead >= LOOKAHEAD_SECONDS {
            break;
        }
        if direction == next {
            turned += seconds;
            if kept == 0.0 {
                straight += seconds;
            }
        } else if direction == shown {
            kept += seconds;
        } else {
            turns_again = true;
            break;
        }
        ahead += seconds;
    }
    // A short last leg alone says nothing: a held pointer usually extends the
    // route before it ends, and a hero that does stop there then faces it.
    let last_leg = kept == 0.0 && !turns_again;
    let turns = straight >= TURN_SECONDS || (!last_leg && turned > kept * TURN_SHARE);
    Some(if turns { next } else { shown })
}

#[cfg(test)]
#[path = "shown_direction_tests.rs"]
mod tests;
