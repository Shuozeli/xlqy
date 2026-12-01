//! The local hero's Run on the shared 40 ms source tick clock
//! (`xlqy_movement::advance_clock` / `run_ticks`).

use super::transport::{send, StoreWorld};
use super::{MapGrid, Walker};
use crate::Actions;

/// Count the source ticks this display frame covers.
pub(crate) fn advance_clock(walker: &mut Walker, frame_seconds: f32) {
    xlqy_movement::advance_clock(walker, frame_seconds);
}

/// Spend `ticks` source ticks on the current route.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn run(
    walker: &mut Walker,
    actions: &mut Actions,
    grid: &MapGrid,
    speed: u8,
    ticks: u32,
) {
    let mut out = Vec::new();
    xlqy_movement::run_ticks(walker, grid, &StoreWorld, speed, ticks, &mut out);
    send(out, |action, argument, index| actions.push(action, argument, index));
}
