//! What the world saves, and what waits until it is saved.

use xlqy3_shared::item_ledger;
use xlqy3_shared::models::PlayerState;

use super::World;
use crate::storage_snapshot::CharacterRows;

/// A save has failed, and the server is about to stop.
#[derive(Debug)]
pub(crate) struct SavingFailed;

impl SavingFailed {
    /// Why everybody has to leave.
    pub(crate) fn reason() -> &'static str {
        xlqy3_shared::tr!("服务器存盘出错，已停止服务，请稍后再登录")
    }
}

impl std::fmt::Display for SavingFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(Self::reason())
    }
}

impl std::error::Error for SavingFailed {}

/// The latest change of a character's save while it was not in the world.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct OfflineEdit {
    /// What the save has after it.
    pub(crate) revision: i64,
    /// Counts the changes of this character.
    number: u64,
}

impl World {
    /// Save through the sink that `start` makes with this world's rules.
    #[cfg(test)]
    pub(crate) fn save_through(
        &mut self,
        start: impl FnOnce(
            &crate::storage_snapshot::SavingRules,
        ) -> crate::storage_snapshot::SnapshotSink,
    ) {
        let sink = start(&self.saving_rules);
        self.set_snapshot_sink(sink);
    }

    pub(crate) fn snapshot_player_nonblocking(
        &self,
        account: &str,
        revision: &mut i64,
        player: &PlayerState,
    ) {
        let rows = self.rows_to_save(account, revision, player);
        self.save_characters(vec![rows]);
    }

    /// What is saved of `player`, which moves on to its next revision.
    pub(crate) fn rows_to_save(
        &self,
        account: &str,
        revision: &mut i64,
        player: &PlayerState,
    ) -> CharacterRows {
        let revision_hint = (*revision).max(0);
        *revision = revision_hint.saturating_add(1);
        let mut player = self.player_with_assistant_statistics(player);
        let steps = player.take_steps(self.v3.bag_of(&player.name));
        player.unfinished_run = self.unfinished_run(&player);
        let v3_record = self.v3.record_to_save(&player.name).cloned();
        CharacterRows {
            account: account.to_owned(),
            revision_hint,
            player,
            v3_record,
            steps,
        }
    }

    /// [`Self::rows_to_save`] of an online character that another party
    /// changed: its copy and its revision move together.
    pub(crate) fn changed_rows(&mut self, name: &str) -> Option<CharacterRows> {
        let account = self.process_player_account(name)?.to_owned();
        let mut revision = *self.storage_revisions.get(name)?;
        let rows = self.rows_to_save(&account, &mut revision, self.online.get(name)?);
        self.storage_revisions.insert(name.to_owned(), revision);
        Some(rows)
    }

    /// A session's turn starts: until it ends, saves are held back.
    pub(crate) fn begin_turn(&mut self) {
        self.in_turn = true;
        if let Some(saves) = &self.snapshot_sink {
            saves.begin_turn();
        }
    }

    /// The turn is over: everything it saved leaves together. Also called
    /// once a frame, for a turn that broke off.
    pub(crate) fn end_turn(&mut self) {
        if !std::mem::take(&mut self.in_turn) {
            return;
        }
        self.save_v3_changes();
        if let Some(name) = self.answer_once_saved.take() {
            let saves = self.snapshot_sink.as_ref();
            if saves.is_some_and(|saves| saves.turn_saves(&name)) {
                self.answer_after_saves(&[name]);
            }
        }
        if let Some(saves) = &self.snapshot_sink {
            saves.end_turn();
        }
    }

    /// Save what changed in 3.0 records since the last call, each with its
    /// character. Runs after every piece of work, or once after a turn.
    pub(crate) fn save_v3_changes(&mut self) {
        if self.in_turn {
            return;
        }
        self.end_steps();
        if self.v3.unsaved.is_empty() {
            item_ledger::work_is_done();
            return;
        }
        let unsaved = std::mem::take(&mut self.v3.unsaved);
        let mut characters = Vec::new();
        // In the transaction of the turn, with what was won from a boss.
        let now_ms = self.simulation_clock.unix_time_ms();
        let bosses = unsaved.bosses.then(|| self.v3.kept_bosses(now_ms));
        let mut rows = crate::storage_snapshot::V3Rows {
            tower: unsaved.tower,
            bosses,
            ..Default::default()
        };
        for name in unsaved.players {
            if let Some(changed) = self.changed_rows(&name) {
                characters.push(changed);
            } else if let Some((account, record)) = self.v3.offline_record_to_save(&name) {
                let step = crate::item_ledger::BagStep::now(item_ledger::cause());
                rows.bags.push((name.clone(), step, record.bag.clone()));
                let key = (account.to_owned(), name);
                rows.records.insert(key, record.clone());
            }
        }
        item_ledger::work_is_done();
        if let Some(saves) = &self.snapshot_sink {
            saves.save_v3(rows);
        }
        self.save_characters(characters);
    }

    /// Save characters that changed together in one transaction, without
    /// waiting for it.
    pub(crate) fn save_characters(&self, rows: Vec<CharacterRows>) {
        if let Some(sink) = &self.snapshot_sink {
            sink.save_characters(rows);
        }
    }

    /// [`Self::save_characters`] for a change that several characters share,
    /// such as a trade: none of them hears of it before it is in storage
    /// ([`Self::answer_after_saves`]).
    pub(crate) fn save_together(&mut self, rows: Vec<CharacterRows>) {
        let names = rows
            .iter()
            .map(|rows| rows.player.name.clone())
            .collect::<Vec<_>>();
        self.save_characters(rows);
        self.answer_after_saves(&names);
    }

    /// The clients of `names` get what their next turns answer only once
    /// their saves queued so far are in storage, so a crash cannot undo what
    /// they were told. The game goes on meanwhile; only those answers wait
    /// ([`SharedWorld::answer_may_go`]).
    pub(crate) fn answer_after_saves(&mut self, names: &[String]) {
        let Some(sink) = &self.snapshot_sink else {
            return;
        };
        for name in names {
            // The saves are written in order: the later one covers an
            // earlier one that still waits.
            let saved = sink.saved();
            self.answers_after_saves.insert(name.clone(), saved);
        }
    }

    /// `name`'s client hears of this turn only once what it saves of the
    /// character is in storage. A turn that saves nothing answers at once.
    pub(crate) fn answer_once_saved(&mut self, name: &str) {
        self.answer_once_saved = Some(name.to_owned());
    }

    /// Whether a save has failed. The server is about to stop; nothing that
    /// anybody still does is saved.
    pub(crate) fn saving_has_failed(&self) -> bool {
        let saves = self.snapshot_sink.as_ref();
        saves.is_some_and(|saves| saves.sink().failed().is_some())
    }

    /// A save has failed: let nobody in any more and disconnect everybody.
    pub(crate) fn hang_up_without_saves(&mut self) {
        self.restarting = true;
        let names = self.owners.linked.keys().cloned().collect::<Vec<_>>();
        tracing::error!(players = names.len(), "disconnecting everybody");
        for name in names {
            self.mailboxes.close_link_lanes(&name);
        }
    }

    /// `name` left the game: nobody waits for its answers.
    pub(crate) fn forget_answer(&mut self, name: &str) {
        self.answers_after_saves.remove(name);
    }

    /// Save a renamed character, and its partner, together.
    pub(crate) fn save_renamed_character(
        &mut self,
        account: &str,
        old_name: &str,
        rows: Vec<CharacterRows>,
    ) {
        if let Some(renamed) = rows.first() {
            self.character_names.rename(old_name, &renamed.player.name);
        }
        let names = rows
            .iter()
            .map(|rows| rows.player.name.clone())
            .collect::<Vec<_>>();
        if let Some(sink) = &self.snapshot_sink {
            sink.save_renamed_character(account, old_name, rows);
        }
        self.answer_after_saves(&names);
    }

    /// A gift code was used in this turn.
    pub(crate) fn save_redeemed_code(&self, redeemed: crate::gift_codes::Redeemed) {
        if let Some(sink) = &self.snapshot_sink {
            sink.save_redeemed_code(redeemed);
        }
    }

    /// An account got a gift in this turn.
    pub(crate) fn save_given_gift(&self, given: crate::gift_codes::Given) {
        if let Some(sink) = &self.snapshot_sink {
            sink.save_given_gift(given);
        }
    }

    /// All payers of dungeon runs who lost the connection.
    pub(crate) fn write_run_seats(&self, seats: Vec<crate::dungeon::run_seats::RunSeat>) {
        if let Some(sink) = &self.snapshot_sink {
            sink.save_run_seats(seats);
        }
    }

    /// The admin tool changed a character ([`crate::admin`]).
    pub(crate) fn save_admin_change(&self, save: crate::db::admin_log::AdminSave) {
        if let Some(sink) = &self.snapshot_sink {
            sink.save_admin_change(save);
        }
    }

    /// The admin tool is about to save the character `name`, who is not in
    /// the world, from its stored `revision`. A login that has read the save
    /// before that reads it again ([`crate::session::admit_character_session`]).
    pub(crate) fn note_offline_edit(&mut self, name: &str, revision: i64) {
        let edit = self.offline_edits.entry(name.to_owned()).or_default();
        *edit = OfflineEdit {
            revision: revision.saturating_add(1),
            number: edit.number + 1,
        };
    }

    /// Bring back deleted characters (a task script's command).
    pub(crate) fn restore_characters(&mut self, names: Vec<String>) {
        for name in &names {
            self.character_names.restore(name);
        }
        if let Some(sink) = &self.snapshot_sink {
            sink.restore_characters(names);
        }
    }
}
