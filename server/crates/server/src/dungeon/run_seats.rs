//! The payers of open runs who lost the connection, for the next server.
//!
//! Whoever loses the connection keeps the place in the run for
//! [`SEAT_KEPT`]. The character is written when it goes and not again, so
//! that the fee is still theirs stands in rows of its own, and a row goes
//! once its time is up. What is there when the server ends, in whatever way,
//! is what a restart took ([`super::run_fee`]).

use std::time::Duration;

use xlqy3_shared::models::UnfinishedRun;

use super::run_fee::PayerIs;
use crate::world::World;

/// As long as an empty tower stays open. The place in the team stays longer.
pub(crate) const SEAT_KEPT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunSeat {
    pub name: String,
    /// The run of the server that has it.
    pub server: u64,
    pub kind: String,
    pub fee: u64,
}

#[derive(Debug, Default)]
pub struct RunSeats {
    /// Of earlier servers; they wait for their players.
    owed: Vec<RunSeat>,
    /// What the save has.
    saved: Vec<RunSeat>,
}

#[cfg(test)]
impl RunSeats {
    pub(super) fn saved(&self) -> &[RunSeat] {
        &self.saved
    }
}

impl World {
    /// The rows of the save this server starts with.
    pub(crate) fn bring_run_seats_back(&mut self, seats: Vec<RunSeat>) {
        self.dungeons.seats = RunSeats {
            owed: seats.clone(),
            saved: seats,
        };
    }

    /// Once a second: whoever did not come back has left the run.
    pub(super) fn give_up_old_run_seats(&mut self) {
        let now = self.simulation_clock.now();
        let fees = self.dungeons.instances.values_mut();
        for fee in fees.filter_map(|record| record.fee.as_mut()) {
            if let PayerIs::Dropped { since } = fee.payer_is {
                if now.saturating_duration_since(since) >= SEAT_KEPT {
                    fee.payer_is = PayerIs::Gone;
                }
            }
        }
        self.save_run_seats();
    }

    /// Write the seats if they are others than those of the save.
    pub(super) fn save_run_seats(&mut self) {
        // What is open when the server stops stays as it is.
        let Some(server) = self.returns_run_fees.filter(|_| !self.restarting) else {
            return;
        };
        let records = self.dungeons.instances.values();
        let mut seats: Vec<RunSeat> = records
            .filter_map(|record| record.fee.as_ref()?.seat(&record.kind, server))
            .collect();
        seats.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        seats.splice(0..0, self.dungeons.seats.owed.iter().cloned());
        if seats == self.dungeons.seats.saved {
            return;
        }
        self.write_run_seats(seats.clone());
        self.dungeons.seats.saved = seats;
    }

    /// What an earlier server owes `name`, once.
    pub(super) fn claim_run_seat(&mut self, name: &str) -> Option<UnfinishedRun> {
        let owed = &mut self.dungeons.seats.owed;
        let seat = owed.remove(owed.iter().position(|seat| seat.name == name)?);
        self.save_run_seats();
        Some(UnfinishedRun {
            server: seat.server,
            kind: seat.kind,
            fee: seat.fee,
        })
    }
}
