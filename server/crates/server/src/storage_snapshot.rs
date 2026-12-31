//! Saving behind the game: it keeps the authoritative state in memory and
//! hands changes to the saver, without ever waiting for storage. When a
//! save fails, the server stops ([`SnapshotSink::failure`]).
//!
//! [`GameSaves`] is the game's side, [`saver::Saver`] the task that writes.

mod batch;
mod rules;
mod saver;

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::{mpsc, oneshot};
use xlqy3_shared::models::PlayerState;
use xlqy3_shared::v3::dungeons_ranking::TowerRankingEntry;

use crate::v3_store::V3PlayerRecord;

pub(crate) use batch::{Renamed, SnapshotBatch};
pub(crate) use rules::SavingRules;

/// Where the game sends what is to be saved.
#[derive(Clone)]
pub(crate) struct SnapshotSink {
    commands: mpsc::UnboundedSender<SnapshotCommand>,
    failure: saver::Failure,
}

/// What is saved of one character.
#[derive(Debug, Clone)]
pub(crate) struct CharacterRows {
    pub account: String,
    pub revision_hint: i64,
    pub player: PlayerState,
    pub v3_record: Option<V3PlayerRecord>,
    /// What it owned after each step since its last save, for the item
    /// ledger.
    pub steps: Vec<xlqy3_shared::item_ledger::Step>,
}

impl CharacterRows {
    /// Steps of an earlier save that this one replaces.
    fn add_steps(&mut self, mut steps: Vec<xlqy3_shared::item_ledger::Step>) {
        steps.append(&mut self.steps);
        steps.sort_by_key(|step| step.number);
        self.steps = steps;
    }

    fn key(&self) -> (String, String) {
        (self.account.clone(), self.player.name.clone())
    }

    /// The newer of two saves of one character. A save without a 3.0 record
    /// does not drop the one that still waits.
    fn newer(self, other: Self) -> Self {
        let (mut newer, older) = if other.revision_hint >= self.revision_hint {
            (other, self)
        } else {
            (self, other)
        };
        newer.v3_record = newer.v3_record.or(older.v3_record);
        newer.add_steps(older.steps);
        newer
    }
}

/// 3.0 changes that belong to no character in the world.
#[derive(Debug, Default)]
pub(crate) struct V3Rows {
    /// Records of characters who left, by account and name.
    pub records: HashMap<(String, String), V3PlayerRecord>,
    pub tower: Vec<(String, TowerRankingEntry)>,
    /// All world bosses, if they are to be saved.
    pub bosses: Option<crate::v3_service::kept_bosses::KeptBosses>,
    /// For the item ledger: the bags in `records`, and why they changed.
    pub bags: Vec<(String, crate::item_ledger::BagStep, crate::item_ledger::Bag)>,
}

impl V3Rows {
    pub(crate) fn is_empty(&self) -> bool {
        self.records.is_empty() && self.tower.is_empty() && self.bosses.is_none()
    }
}

/// The answer to a save someone waits for: it comes when the save is in
/// storage. An error means that it never will be.
pub(crate) type Saved = oneshot::Receiver<()>;

#[derive(Debug)]
enum SnapshotCommand {
    /// All saves of one turn, in order. They enter one batch.
    Turn(Vec<SnapshotCommand>),
    /// Characters that changed together: one transaction, so a trade is
    /// never half saved.
    Characters(Vec<CharacterRows>),
    /// A character got a new name: its rows, and its partner's, are written
    /// and the row under the old name goes, in one transaction.
    Renamed {
        account: String,
        old_name: String,
        rows: Vec<CharacterRows>,
    },
    /// Deleted characters a task script brings back.
    Restores(Vec<String>),
    V3(V3Rows),
    /// Answered once the saves queued before it are written.
    Report(saver::Report),
    /// The server stops: nothing is saved after what is queued by now.
    End,
    GuildRegistry {
        revision_hint: i64,
        registry: crate::guild::GuildRegistry,
    },
    /// Reward ledger rows: appended in order, never coalesced.
    RewardLedger(Vec<crate::rewards::ledger::RewardLedgerEntry>),
    /// A gift code was used.
    GiftCode(crate::gift_codes::Redeemed),
    /// An account got a gift that everybody gets.
    Given(crate::gift_codes::Given),
    /// The admin tool changed a character.
    Admin(Box<crate::db::admin_log::AdminSave>),
    /// All teams; only the last ones count.
    Teams(crate::party::kept::KeptTeams),
    /// All payers of runs who lost the connection; only the last ones count.
    RunSeats(Vec<crate::dungeon::run_seats::RunSeat>),
}

impl SnapshotSink {
    pub(crate) fn start(storage_url: String, rules: &SavingRules) -> Self {
        Self::start_with(Box::new(crate::db::SaveFile::new(storage_url)), rules)
    }

    fn start_with(storage: Box<dyn saver::Storage>, rules: &SavingRules) -> Self {
        let (commands, queue) = mpsc::unbounded_channel();
        let failure = saver::Failure::none_yet();
        let saver = saver::Saver {
            storage,
            rules: rules.clone(),
            failure: failure.clone(),
        };
        tokio::spawn(saver.run(queue));
        Self { commands, failure }
    }

    fn queue(&self, command: SnapshotCommand) {
        if let Some(problem) = command.problem() {
            self.failure.set(&anyhow::anyhow!(problem));
        }
        // After a failure nobody takes it any more, and whoever waits for
        // it learns that by the answer that never comes.
        if self.commands.send(command).is_err() && self.failed().is_none() {
            tracing::error!("a save after the last one is lost");
        }
    }

    /// Learn when everything queued so far is in storage.
    pub(crate) fn saved(&self) -> Saved {
        let (command, saved) = report();
        self.queue(command);
        saved
    }

    /// Why saving has failed, if it has. Then nothing is saved any more.
    pub(crate) fn failed(&self) -> Option<Arc<str>> {
        self.failure.get()
    }

    /// Ends when saving has failed, with the reason.
    pub(crate) async fn failure(&self) -> Arc<str> {
        self.failure.wait().await
    }

    /// Wait until everything queued so far is in storage.
    pub(crate) async fn flush(&self) -> anyhow::Result<()> {
        self.answered(self.saved()).await
    }

    async fn answered(&self, saved: Saved) -> anyhow::Result<()> {
        if saved.await.is_ok() {
            return Ok(());
        }
        let reason = self.failure().await;
        anyhow::bail!("not everything was saved: {reason}")
    }

    /// [`Self::flush`] for a server that stops: the saver closes the save and
    /// ends too.
    pub(crate) async fn finish(&self) -> anyhow::Result<()> {
        self.flush().await?;
        let (closed, ended) = report();
        self.queue(SnapshotCommand::Turn(vec![SnapshotCommand::End, closed]));
        self.answered(ended).await
    }
}

fn report() -> (SnapshotCommand, Saved) {
    let (answer, saved) = oneshot::channel();
    (SnapshotCommand::Report(answer), saved)
}

/// The world's saves. During a turn they are held back and leave together
/// at its end, in one transaction: a character is never saved halfway through
/// what a handler does to it.
pub(crate) struct GameSaves {
    sink: SnapshotSink,
    /// The saves of the turn that is going on.
    turn: RefCell<Option<Vec<SnapshotCommand>>>,
}

impl GameSaves {
    pub(crate) fn new(sink: SnapshotSink) -> Self {
        Self {
            sink,
            turn: RefCell::new(None),
        }
    }

    fn queue(&self, command: SnapshotCommand) {
        match &mut *self.turn.borrow_mut() {
            Some(turn) => turn.push(command),
            None => self.sink.queue(command),
        }
    }

    pub(crate) fn begin_turn(&self) {
        self.turn.borrow_mut().get_or_insert_default();
    }

    pub(crate) fn end_turn(&self) {
        if let Some(turn) = self.turn.take().filter(|turn| !turn.is_empty()) {
            self.sink.queue(SnapshotCommand::Turn(turn));
        }
    }

    /// Whether the turn that is going on has saved anything of `name`.
    pub(crate) fn turn_saves(&self, name: &str) -> bool {
        let turn = self.turn.borrow();
        let mut commands = turn.iter().flatten();
        commands.any(|command| command.touches(name))
    }

    /// The saver itself, for a task outside the game.
    pub(crate) fn sink(&self) -> SnapshotSink {
        self.sink.clone()
    }

    /// [`SnapshotSink::saved`], also for the saves of the turn that is going
    /// on.
    pub(crate) fn saved(&self) -> Saved {
        let (command, saved) = report();
        self.queue(command);
        saved
    }

    pub(crate) fn save_v3(&self, rows: V3Rows) {
        if !rows.is_empty() {
            self.queue(SnapshotCommand::V3(rows));
        }
    }

    /// Save characters that changed together, in one transaction.
    pub(crate) fn save_characters(&self, rows: Vec<CharacterRows>) {
        if !rows.is_empty() {
            self.queue(SnapshotCommand::Characters(rows));
        }
    }

    /// Save a renamed character (the first of `rows`) and its partner.
    pub(crate) fn save_renamed_character(
        &self,
        account: &str,
        old_name: &str,
        rows: Vec<CharacterRows>,
    ) {
        self.queue(SnapshotCommand::Renamed {
            account: account.to_owned(),
            old_name: old_name.to_owned(),
            rows,
        });
    }

    /// Bring back the deleted characters `names`, after the saves queued so
    /// far.
    pub(crate) fn restore_characters(&self, names: Vec<String>) {
        if !names.is_empty() {
            self.queue(SnapshotCommand::Restores(names));
        }
    }

    /// Save that a gift code was used, in one transaction with the character
    /// the same turn gave the gift to.
    pub(crate) fn save_redeemed_code(&self, redeemed: crate::gift_codes::Redeemed) {
        self.queue(SnapshotCommand::GiftCode(redeemed));
    }

    /// Save that an account got a gift, in one transaction with the character
    /// the same turn gave it to.
    pub(crate) fn save_given_gift(&self, given: crate::gift_codes::Given) {
        self.queue(SnapshotCommand::Given(given));
    }

    /// Save what the admin tool did to one character: its log rows, in one
    /// transaction with the character the same turn saved, or an offline
    /// character with them.
    pub(crate) fn save_admin_change(&self, save: crate::db::admin_log::AdminSave) {
        self.queue(SnapshotCommand::Admin(Box::new(save)));
    }

    pub(crate) fn save_teams(&self, teams: crate::party::kept::KeptTeams) {
        self.queue(SnapshotCommand::Teams(teams));
    }

    pub(crate) fn save_run_seats(&self, seats: Vec<crate::dungeon::run_seats::RunSeat>) {
        self.queue(SnapshotCommand::RunSeats(seats));
    }

    pub(crate) fn snapshot_guild_registry(
        &self,
        revision_hint: i64,
        registry: &crate::guild::GuildRegistry,
    ) {
        self.queue(SnapshotCommand::GuildRegistry {
            revision_hint,
            registry: registry.clone(),
        });
    }

    /// Queue reward ledger rows behind the snapshots already pending.
    pub(crate) fn append_reward_ledger(
        &self,
        entries: Vec<crate::rewards::ledger::RewardLedgerEntry>,
    ) {
        if entries.is_empty() {
            return;
        }
        self.queue(SnapshotCommand::RewardLedger(entries));
    }
}

#[cfg(test)]
mod closing_tests;
#[cfg(test)]
mod tests;
