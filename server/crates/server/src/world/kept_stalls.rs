//! A stall that was open when the server stopped opens again.
//!
//! The save written at the stop says so, and whoever is back within
//! [`TIME_TO_COME_BACK_MS`] has the stall as it was: the goods,
//! prices and text are part of the character anyway. It counts for the first
//! login only. Leaving the game closes a stall as ever.

use xlqy3_shared::models::PlayerState;

use super::World;
use crate::vending::{self, StartProximity};

/// Long enough to update the client first.
const TIME_TO_COME_BACK_MS: u64 = 3 * 60 * 1_000;
/// A server that was down for longer opens no stalls again.
const LONGEST_STOP_MS: u64 = 5 * 60 * 1_000;

impl World {
    /// When the stall of `player`, who leaves now, was still open because the
    /// server stops.
    pub(crate) fn stall_open_at_the_stop(&self, player: &PlayerState) -> Option<u64> {
        let open = self.restarting && player.on_sale;
        open.then(|| self.simulation_clock.unix_time_ms())
    }

    /// At a login: whether the stall stands again.
    pub(crate) fn open_stall_again(&mut self, player: &mut PlayerState) -> bool {
        let (Some(open_at), Some(started)) = (player.stall_open_at_ms.take(), self.started_at_ms)
        else {
            return false;
        };
        let now = self.simulation_clock.unix_time_ms();
        let in_time = now.saturating_sub(started) <= TIME_TO_COME_BACK_MS;
        if !in_time || started.abs_diff(open_at) > LONGEST_STOP_MS {
            return false;
        }
        // It stood here before, so nobody asks for the distance to others.
        crate::trading::refusal(self, player, None).is_none()
            && vending::start(
                player,
                StartProximity::default(),
                crate::inventory::source_local_day(),
            )
            .is_ok()
    }
}

#[cfg(test)]
#[path = "kept_stalls_tests.rs"]
mod tests;
