//! The fee of a run that a restart breaks off is given back.
//!
//! As long as a run is open, whoever paid for it has [`UnfinishedRun`] in
//! the save, always written together with the money ([`World::unfinished_run`]
//! at every save). It names the running server, so only the next one, which
//! has none of the runs, gives the fee back, at the character's next login.
//! Won, lost or left: nothing comes back, also not after leaving the game.
//!
//! Whoever loses the connection can come back to the run for a while. A
//! restart in that time breaks the run off for them too: until then the save
//! has a row for them of its own ([`super::run_seats`]), because their
//! character is written only once, when it goes.
//!
//! Only a dedicated server does this; whoever plays offline can end the
//! server at will.

use std::time::Instant;

use xlqy3_shared::item_ledger::{Cause, Kind};
use xlqy3_shared::models::{PlayerState, UnfinishedRun};
use xlqy3_shared::v3::currency::{credit_money, format_money_zh};

use super::run_seats::RunSeat;
use super::{kind_label, InstanceRecord, TowerPhase};
use crate::pet_mount::trials::TrialPhase;
use crate::world::World;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFee {
    payer: String,
    amount: u64,
    pub(super) payer_is: PayerIs,
}

/// Where the payer of an open run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PayerIs {
    Here,
    /// The connection is lost; the place in the run is kept.
    Dropped {
        since: Instant,
    },
    Gone,
}

impl RunFee {
    /// The place of a payer who lost the connection, until `now` is too late.
    pub(super) fn seat(&self, kind: &str, server: u64) -> Option<RunSeat> {
        matches!(self.payer_is, PayerIs::Dropped { .. }).then(|| RunSeat {
            name: self.payer.clone(),
            server,
            kind: kind.to_owned(),
            fee: self.amount,
        })
    }
}

impl World {
    /// `payer` has just paid `amount` for its new run `key`.
    pub(crate) fn run_paid(&mut self, key: &str, payer: &str, amount: u64) {
        if let Some(record) = self.dungeons.instances.get_mut(key) {
            record.fee = Some(RunFee {
                payer: payer.to_owned(),
                amount,
                payer_is: PayerIs::Here,
            });
            self.v3.unsaved.players.insert(payer.to_owned());
        }
    }

    /// Once a second, after the runs moved on: a finished one gives nothing
    /// back any more, and the payer's save has to know.
    pub(crate) fn settle_run_fees(&mut self) {
        let top = self.dungeons.tower.as_ref().map(|tower| tower.top_floor());
        for record in self.dungeons.instances.values_mut() {
            if !is_open(record, top.unwrap_or(0)) {
                if let Some(fee) = record.fee.take() {
                    self.v3.unsaved.players.insert(fee.payer);
                }
            }
        }
        self.give_up_old_run_seats();
    }

    pub(super) fn run_removed(&mut self, record: InstanceRecord) {
        if let Some(fee) = record.fee {
            self.v3.unsaved.players.insert(fee.payer);
        }
    }

    /// The payer came into the game, or its character leaves it.
    pub(crate) fn run_payer_is(&mut self, payer: &str, now_is: PayerIs) {
        let fees = self.dungeons.instances.values_mut();
        for fee in fees.filter_map(|record| record.fee.as_mut()) {
            if fee.payer == payer {
                fee.payer_is = now_is;
            }
        }
        self.save_run_seats();
    }

    /// The character `payer` leaves the world; its last save comes next.
    pub(crate) fn run_payer_leaves(&mut self, payer: &str) {
        let quits = self.quitting.remove(payer);
        let now_is = if self.restarting {
            // The server breaks the run off, not the player.
            PayerIs::Here
        } else if quits {
            PayerIs::Gone
        } else {
            PayerIs::Dropped {
                since: self.simulation_clock.now(),
            }
        };
        self.run_payer_is(payer, now_is);
    }

    /// The same after the time that a character without a connection waits
    /// for its player: nobody came.
    pub(crate) fn managed_run_payer_leaves(&mut self, payer: &str) {
        self.quitting.remove(payer);
        let now_is = match self.restarting {
            true => PayerIs::Here,
            false => PayerIs::Gone,
        };
        self.run_payer_is(payer, now_is);
    }

    /// What the save of `player` says about its open runs.
    pub(crate) fn unfinished_run(&self, player: &PlayerState) -> Option<UnfinishedRun> {
        let server = self.returns_run_fees?;
        // Of an earlier server, and not given back yet.
        if let Some(run) = player
            .unfinished_run
            .as_ref()
            .filter(|run| run.server != server)
        {
            return Some(run.clone());
        }
        let records = self.dungeons.instances.values();
        let mine = records.filter_map(|record| {
            let fee = record.fee.as_ref()?;
            (fee.payer == player.name && fee.payer_is == PayerIs::Here)
                .then_some((&record.kind, fee.amount))
        });
        mine.fold(None, |sum: Option<UnfinishedRun>, (kind, fee)| {
            Some(UnfinishedRun {
                server,
                kind: kind.clone(),
                fee: fee + sum.map_or(0, |sum| sum.fee),
            })
        })
    }

    /// At a login: the fee of a run that the last server took with it.
    /// Returns what the player reads.
    pub(crate) fn return_run_fee(&mut self, player: &mut PlayerState) -> Option<String> {
        // A quit that another login overtook counts no more.
        self.quitting.remove(&player.name);
        self.run_payer_is(&player.name, PayerIs::Here);
        let server = self.returns_run_fees?;
        let noted = player.unfinished_run.take();
        if self.unfinished_run(player).is_some() {
            // Back in time: the own save has it again, not a row of the seats.
            self.v3.unsaved.players.insert(player.name.clone());
        }
        let seat = self.claim_run_seat(&player.name);
        // The same run in both is one fee.
        let run = noted.filter(|run| run.server != server).or(seat)?;
        if run.fee == 0 {
            return None;
        }
        let cap = crate::v3_config::current().economy.currency.max_balance;
        credit_money(&mut player.gold, run.fee, cap);
        self.that_was(
            player,
            Cause::of(Kind::Dungeon, xlqy3_shared::tr!("退回门票")),
        );
        self.v3.unsaved.players.insert(player.name.clone());
        tracing::info!(fee = run.fee, kind = %run.kind, "gave back the fee of a broken-off run");
        Some(xlqy3_shared::tr!(
            "服务器更新打断了你的{}，门票{}钱已经退回",
            kind_label(&run.kind),
            format_money_zh(run.fee)
        ))
    }
}

fn is_open(record: &InstanceRecord, top_floor: u8) -> bool {
    let tower = record.tower.as_ref().is_some_and(|run| match run.phase {
        TowerPhase::Fighting => true,
        TowerPhase::Cleared => run.floor < top_floor,
        TowerPhase::Failed => false,
    });
    let trial = record.trial.as_ref();
    tower || trial.is_some_and(|run| run.phase == TrialPhase::Fighting)
}

#[cfg(test)]
#[path = "run_fee_tests.rs"]
mod tests;
