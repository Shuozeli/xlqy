//! The ledger's file, and how a save becomes entries in it.
//!
//! The book knows what every character had at the last step it heard of. A
//! step says what the character has now; the difference is what is written.
//! So the entries of a character always add up to what the save has.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use xlqy3_shared::item_ledger::{Cause, Holdings, Kind, Step};

use super::diff::{self, Delta, Difference, Piece, What};
use super::{labels, LedgerRules, Note, SavedSteps};

const VERSION: i64 = 1;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

const TABLES: &str = "
CREATE TABLE IF NOT EXISTS who (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    used_day INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS who_name ON who (name);
-- money: which money, or -1 for an item.
CREATE TABLE IF NOT EXISTS what (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    money INTEGER NOT NULL,
    name TEXT NOT NULL,
    used_day INTEGER NOT NULL,
    UNIQUE (money, name)
);
CREATE TABLE IF NOT EXISTS why (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind INTEGER NOT NULL,
    assistant INTEGER NOT NULL,
    detail TEXT NOT NULL,
    used_day INTEGER NOT NULL,
    UNIQUE (kind, assistant, detail)
);
-- at: seconds since 1970. times: how many equal entries became this one.
-- moved: how many went into the warehouse (or came out, below 0).
CREATE TABLE IF NOT EXISTS entry (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    who INTEGER NOT NULL,
    what INTEGER NOT NULL,
    piece INTEGER,
    bound INTEGER NOT NULL,
    amount INTEGER NOT NULL,
    times INTEGER NOT NULL,
    moved INTEGER,
    balance INTEGER NOT NULL,
    why INTEGER NOT NULL,
    other INTEGER,
    look TEXT
);
CREATE INDEX IF NOT EXISTS entry_who ON entry (who, what, at);
CREATE INDEX IF NOT EXISTS entry_what ON entry (what, at);
CREATE INDEX IF NOT EXISTS entry_piece ON entry (piece) WHERE piece IS NOT NULL;
-- What everybody has, as far as the book knows. Pieces are in their own table.
CREATE TABLE IF NOT EXISTS held (
    who INTEGER NOT NULL,
    what INTEGER NOT NULL,
    bound INTEGER NOT NULL,
    amount INTEGER NOT NULL,
    stored INTEGER NOT NULL,
    PRIMARY KEY (who, what, bound)
) WITHOUT ROWID;
-- who: NULL while nobody has it; gone_by: the kind of cause it went by.
CREATE TABLE IF NOT EXISTS piece (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    what INTEGER NOT NULL,
    who INTEGER,
    bound INTEGER NOT NULL,
    stored INTEGER NOT NULL,
    uid INTEGER NOT NULL,
    instance INTEGER NOT NULL,
    look TEXT NOT NULL,
    seen_at INTEGER NOT NULL,
    gone_by INTEGER
);
CREATE INDEX IF NOT EXISTS piece_who ON piece (who) WHERE who IS NOT NULL;
CREATE INDEX IF NOT EXISTS piece_gone ON piece (what, look, seen_at) WHERE who IS NULL;
CREATE INDEX IF NOT EXISTS piece_old ON piece (seen_at) WHERE who IS NULL;
";

/// How a piece may go to somebody else. Whatever goes by another cause is
/// used up, and an equal one that comes later is another one.
const PASSES_ON: [Kind; 9] = [
    Kind::Trade,
    Kind::Stall,
    Kind::Death,
    Kind::Robbed,
    Kind::Fight,
    Kind::Admin,
    Kind::Guild,
    Kind::Gap,
    Kind::Arrange,
];

/// A character nobody has saved for this long is forgotten here; the file
/// knows it.
const FORGET_AFTER: Duration = Duration::from_secs(600);
/// Texts of causes that are remembered with their numbers.
const MOST_NAMES: usize = 20_000;

/// What the book knows of a character.
struct Known {
    id: i64,
    /// The last step it is from.
    step: u64,
    /// The parts it had then; `None` when only the file knows.
    holdings: Option<Holdings>,
    counts: BTreeMap<(What, bool), Delta>,
    pieces: BTreeMap<i64, Piece>,
    /// Never seen before, or just created: how its first entries are called.
    first: Option<Kind>,
    /// A save got lost on the way here.
    missed: bool,
    used: Instant,
}

impl Known {
    fn balance(&self, what: &What, bound: bool) -> i64 {
        let counted = self.counts.get(&(what.clone(), bound));
        let pieces = match what {
            What::Item(name) => {
                let same = |piece: &&Piece| piece.bound == bound && piece.name == *name;
                self.pieces.values().filter(same).count()
            }
            What::Money(_) => 0,
        };
        counted.map_or(0, |held| held.amount) + i64::try_from(pieces).unwrap_or(i64::MAX)
    }

    fn piece(&self, wanted: &Piece) -> Option<i64> {
        let numbered = |piece: &Piece| {
            (wanted.uid != 0 && wanted.uid == piece.uid)
                || (wanted.instance != 0 && wanted.instance == piece.instance)
        };
        let mut same = self
            .pieces
            .iter()
            .filter(|(_, piece)| piece.name == wanted.name);
        let mut equal = None;
        for (id, piece) in &mut same {
            if numbered(piece) {
                return Some(*id);
            }
            if piece.look == wanted.look || equal.is_none() {
                equal = Some(*id);
            }
        }
        equal
    }
}

/// Entries that still grow: equal ones of the same minute.
#[derive(PartialEq, Eq, Hash)]
struct Same {
    who: i64,
    what: i64,
    bound: bool,
    gain: bool,
    why: i64,
    other: Option<i64>,
}

struct Growing {
    row: i64,
    minute: u64,
    amount: i64,
    times: i64,
}

/// Numbers of names, with the day on which the file last heard of them.
type Numbers<K> = HashMap<K, (i64, i64)>;

pub(super) struct Book {
    conn: Connection,
    rules: LedgerRules,
    state: State,
}

#[derive(Default)]
struct State {
    known: HashMap<String, Known>,
    growing: HashMap<Same, Growing>,
    whats: Numbers<What>,
    whys: Numbers<(u8, bool, String)>,
    /// Characters whose last save could not be written here.
    missed: HashSet<String>,
    /// Entries written, and entries that were merged into one of them.
    written: u64,
    merged: u64,
}

/// One entry before it has numbers.
struct Entry<'a> {
    at_ms: u64,
    who: i64,
    what: &'a What,
    bound: bool,
    piece: Option<(i64, &'a str)>,
    amount: i64,
    moved: i64,
    balance: i64,
    cause: &'a Cause,
}

/// What one step of one character changed.
struct Change {
    name: String,
    at_ms: u64,
    cause: Cause,
    found: Difference,
}

impl Book {
    pub(super) fn open(path: &Path, rules: LedgerRules) -> Result<Self> {
        crate::feedback::store::only_for_the_server(path)?;
        let conn = Connection::open(path)
            .with_context(|| format!("open the item ledger {}", path.display()))?;
        // Must come before the first table.
        conn.pragma_update(None, "auto_vacuum", "INCREMENTAL")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "busy_timeout", 5_000_i64)?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        anyhow::ensure!(
            version <= VERSION,
            "the item ledger is from a newer server (format {version})"
        );
        conn.execute_batch(TABLES).context("make the item ledger")?;
        conn.pragma_update(None, "user_version", VERSION)?;
        Ok(Self {
            conn,
            rules,
            state: State::default(),
        })
    }

    /// Write `notes`, all or nothing. After an error the book starts from its
    /// file again, so the next step of everybody shows what is missing.
    pub(super) fn write(&mut self, notes: Vec<Note>) -> Result<()> {
        let names: Vec<String> = notes.iter().flat_map(Note::names).collect();
        let written = self.try_write(notes);
        if written.is_err() {
            self.state = State {
                missed: self.state.missed.drain().chain(names).collect(),
                written: self.state.written,
                merged: self.state.merged,
                ..State::default()
            };
        }
        written
    }

    fn try_write(&mut self, notes: Vec<Note>) -> Result<()> {
        let tx = self.conn.transaction()?;
        let mut page = Page {
            tx: &tx,
            state: &mut self.state,
            merge_ms: u64::from(self.rules.merge_seconds) * 1000,
        };
        for note in notes {
            match note {
                Note::Saved(saves) => page.saved(saves)?,
                Note::Renamed { old, new } => page.renamed(&old, &new)?,
                Note::Created(name) => page.created(&name)?,
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Entries written so far, and how many were merged into them.
    pub(super) fn totals(&self) -> (u64, u64) {
        (self.state.written, self.state.merged)
    }

    /// Forget who has not been saved for a while. The file knows them.
    pub(super) fn forget_idle(&mut self) {
        let state = &mut self.state;
        state
            .known
            .retain(|_, known| known.used.elapsed() < FORGET_AFTER);
        if state.whys.len() > MOST_NAMES {
            state.whys.clear();
        }
        if state.whats.len() > MOST_NAMES {
            state.whats.clear();
        }
    }

    /// Delete some of what is too old. Whether there may be more.
    pub(super) fn delete_old(&mut self, now_ms: u64) -> Result<bool> {
        let oldest = now_ms.saturating_sub(self.rules.keep_ms());
        let (oldest_s, oldest_day) = (sql(oldest / 1000), sql(oldest / DAY_MS));
        let most = i64::from(self.rules.delete_at_once);
        let tx = self.conn.transaction()?;
        let mut more = false;
        // Entries are in the order of time, but for a second or so.
        let entries = tx.execute(
            "DELETE FROM entry WHERE id IN (SELECT id FROM entry ORDER BY id LIMIT ?2)
             AND at < ?1",
            params![oldest_s, most],
        )?;
        more |= sql(entries) == most;
        let pieces = tx.execute(
            "DELETE FROM piece WHERE id IN (SELECT id FROM piece
                 WHERE who IS NULL AND seen_at < ?1 LIMIT ?2)",
            params![oldest_s, most],
        )?;
        more |= sql(pieces) == most;
        // A character that was deleted, or left for good: its last entry is
        // older than its last day, so nothing speaks of it any more.
        let people: Vec<i64> = tx
            .prepare_cached("SELECT id FROM who WHERE used_day < ?1 LIMIT 10")?
            .query_map([oldest_day], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in &people {
            tx.execute("DELETE FROM held WHERE who = ?1", [id])?;
            tx.execute("DELETE FROM piece WHERE who = ?1", [id])?;
            tx.execute("DELETE FROM who WHERE id = ?1", [id])?;
        }
        more |= !people.is_empty();
        if !more {
            tx.execute(
                "DELETE FROM why WHERE id IN
                     (SELECT id FROM why WHERE used_day < ?1 LIMIT ?2)",
                params![oldest_day, most],
            )?;
            tx.execute(
                "DELETE FROM what WHERE id IN (SELECT id FROM what
                     WHERE used_day < ?1
                         AND NOT EXISTS (SELECT 1 FROM held WHERE held.what = what.id)
                         AND NOT EXISTS (SELECT 1 FROM piece WHERE piece.what = what.id)
                     LIMIT ?2)",
                params![oldest_day, most],
            )?;
        }
        tx.commit()?;
        if !people.is_empty() {
            self.state.known.clear();
        }
        if entries + pieces > 0 {
            self.conn
                .execute_batch("PRAGMA incremental_vacuum(200)")
                .context("give back space")?;
        }
        Ok(more)
    }
}

fn sql<T>(number: T) -> i64
where
    i64: TryFrom<T>,
{
    i64::try_from(number).unwrap_or(i64::MAX)
}

/// The book, open for one transaction.
struct Page<'a> {
    tx: &'a Transaction<'a>,
    state: &'a mut State,
    merge_ms: u64,
}

impl Page<'_> {
    /// What characters had after their steps. A trade is one save with two
    /// characters, and one piece of work in both.
    fn saved(&mut self, saves: Vec<SavedSteps>) -> Result<()> {
        let mut steps: Vec<(String, Step)> = Vec::new();
        for save in saves {
            let known = self.known(&save.name)?;
            known.missed |= save.missed;
            for step in save.steps {
                steps.push((save.name.clone(), step));
            }
            if let Some((step, bag)) = save.bag {
                self.bag_alone(&save.name, &step, &bag)?;
            }
        }
        steps.sort_by_key(|(_, step)| step.number);
        for work in steps.chunk_by(|(_, a), (_, b)| a.work == b.work) {
            let mut changes = Vec::new();
            for (name, step) in work {
                changes.extend(self.compare(name, step)?);
            }
            // First everything that went: what came may be the same piece.
            for change in &mut changes {
                self.write_gone(change)?;
            }
            for change in changes {
                self.write_come(change)?;
            }
        }
        Ok(())
    }

    /// What `step` changed, if anything.
    fn compare(&mut self, name: &str, step: &Step) -> Result<Option<Change>> {
        let known = self.known(name)?;
        if step.number <= known.step {
            return Ok(None);
        }
        let now = &step.holdings;
        let found = match &known.holdings {
            Some(before) => diff::difference(before, now),
            // Nobody had the 3.0 bag at hand: another step will.
            None if now.v3.is_none() => return Ok(None),
            None => {
                let counts = known.counts.iter();
                diff::difference_from_book(
                    counts.map(|((what, bound), held)| (what.clone(), *bound, *held)),
                    known.pieces.values().cloned(),
                    now,
                )
            }
        };
        known.step = step.number;
        let mut now = now.clone();
        if now.v3.is_none() {
            now.v3 = known.holdings.take().and_then(|before| before.v3);
        }
        known.holdings = Some(now);
        let mut cause = step.cause.clone();
        let missed = std::mem::take(&mut known.missed);
        let first = known.first.take();
        if let Some(first) = first {
            cause = first.into();
        } else if missed {
            cause = Cause::of(Kind::Gap, labels::GAP_QUEUE);
        } else if cause.kind == Kind::Opening {
            cause = Cause::of(Kind::Gap, labels::GAP_OPENING);
        }
        Ok(Some(Change {
            name: name.to_owned(),
            at_ms: step.at_ms,
            cause,
            found,
        }))
    }

    /// The 3.0 bag of a character that is not in the world changed.
    fn bag_alone(&mut self, name: &str, step: &super::BagStep, bag: &super::Bag) -> Result<()> {
        let known = self.known(name)?;
        let Some(before) = known.holdings.as_mut().and_then(|held| held.v3.as_mut()) else {
            // Its next login shows it.
            return Ok(());
        };
        let found = diff::bag_difference(before, bag);
        before.clone_from(bag);
        let mut change = Change {
            name: name.to_owned(),
            at_ms: step.at_ms,
            cause: step.cause.clone(),
            found,
        };
        self.write_gone(&mut change)?;
        self.write_come(change)
    }

    fn write_gone(&mut self, change: &mut Change) -> Result<()> {
        let (at, by) = (sql(change.at_ms / 1000), change.cause.kind as u8);
        for piece in std::mem::take(&mut change.found.became_count) {
            let known = self.known(&change.name)?;
            let id = known.piece(&piece);
            let what = What::Item(piece.name.clone());
            let more = Delta {
                amount: 1,
                stored: piece.stored.into(),
            };
            if let Some(id) = id {
                known.pieces.remove(&id);
                self.tx
                    .prepare_cached("DELETE FROM piece WHERE id = ?1")?
                    .execute([id])?;
            }
            self.hold(&change.name, &what, piece.bound, more, change.at_ms)?;
        }
        for piece in std::mem::take(&mut change.found.gone) {
            let known = self.known(&change.name)?;
            let id = known.piece(&piece);
            let id = match id {
                Some(id) => {
                    known.pieces.remove(&id);
                    id
                }
                None => self.new_piece(&change.name, &piece, change.at_ms, None)?,
            };
            self.tx
                .prepare_cached(
                    "UPDATE piece SET who = NULL, look = ?2, seen_at = ?3, gone_by = ?4
                     WHERE id = ?1",
                )?
                .execute(params![id, piece.look, at, by])?;
            self.piece_entry(change, id, &piece, -1)?;
        }
        for (before, after) in std::mem::take(&mut change.found.changed) {
            self.write_changed(change, &before, after)?;
        }
        Ok(())
    }

    /// The same piece, enhanced, bound, moved or only put elsewhere.
    fn write_changed(&mut self, change: &Change, before: &Piece, after: Piece) -> Result<()> {
        let known = self.known(&change.name)?;
        let Some(id) = known.piece(before) else {
            let id = self.new_piece(&change.name, &after, change.at_ms, None)?;
            let known = self.known(&change.name)?;
            known.pieces.insert(id, after);
            return Ok(());
        };
        let who = known.id;
        if known.pieces.get(&id) == Some(&after) {
            return Ok(());
        }
        known.pieces.insert(id, after.clone());
        self.tx
            .prepare_cached(
                "UPDATE piece SET who = ?2, bound = ?3, stored = ?4, uid = ?5, instance = ?6,
                     look = ?7, seen_at = ?8, gone_by = NULL WHERE id = ?1",
            )?
            .execute(params![
                id,
                who,
                after.bound,
                after.stored,
                // Only compared: the sign does not matter.
                after.uid as i64,
                after.instance as i64,
                after.look,
                sql(change.at_ms / 1000)
            ])?;
        if before.bound != after.bound {
            self.piece_entry(change, id, before, -1)?;
            self.piece_entry(change, id, &after, 1)?;
        } else if before.look != after.look || before.stored != after.stored {
            let moved = i64::from(after.stored) - i64::from(before.stored);
            let what = What::Item(after.name.clone());
            let balance = self.known(&change.name)?.balance(&what, after.bound);
            self.entry(&Entry {
                at_ms: change.at_ms,
                who,
                what: &what,
                bound: after.bound,
                piece: Some((id, &after.look)),
                amount: 0,
                moved,
                balance,
                cause: &change.cause,
            })?;
        }
        Ok(())
    }

    fn write_come(&mut self, mut change: Change) -> Result<()> {
        for piece in std::mem::take(&mut change.found.became_piece) {
            let what = What::Item(piece.name.clone());
            let less = Delta {
                amount: -1,
                stored: -i64::from(piece.stored),
            };
            self.hold(&change.name, &what, piece.bound, less, change.at_ms)?;
            let id = self.new_piece(&change.name, &piece, change.at_ms, None)?;
            self.known(&change.name)?.pieces.insert(id, piece);
        }
        for piece in std::mem::take(&mut change.found.come) {
            let from = self.passed_on(&piece)?;
            let id = self.new_piece(&change.name, &piece, change.at_ms, from)?;
            let known = self.known(&change.name)?;
            known.pieces.insert(id, piece.clone());
            self.piece_entry(&change, id, &piece, 1)?;
        }
        for ((what, bound), delta) in std::mem::take(&mut change.found.counted) {
            self.hold(&change.name, &what, bound, delta, change.at_ms)?;
            let known = self.known(&change.name)?;
            let balance = known.balance(&what, bound);
            let who = known.id;
            // What came into the warehouse is no move of its own.
            let moved = if delta.amount == 0 { delta.stored } else { 0 };
            self.entry(&Entry {
                at_ms: change.at_ms,
                who,
                what: &what,
                bound,
                piece: None,
                amount: delta.amount,
                moved,
                balance,
                cause: &change.cause,
            })?;
        }
        Ok(())
    }

    fn piece_entry(&mut self, change: &Change, id: i64, piece: &Piece, amount: i64) -> Result<()> {
        let what = What::Item(piece.name.clone());
        let known = self.known(&change.name)?;
        let balance = known.balance(&what, piece.bound);
        let who = known.id;
        self.entry(&Entry {
            at_ms: change.at_ms,
            who,
            what: &what,
            bound: piece.bound,
            piece: Some((id, &piece.look)),
            amount,
            moved: 0,
            balance,
            cause: &change.cause,
        })
    }

    /// The piece that somebody lost and that looks exactly like this one.
    fn passed_on(&self, piece: &Piece) -> Result<Option<i64>> {
        let kinds: Vec<String> = PASSES_ON
            .iter()
            .map(|kind| (*kind as u8).to_string())
            .collect();
        Ok(self
            .tx
            .prepare_cached(&format!(
                "SELECT piece.id FROM piece JOIN what ON what.id = piece.what
                 WHERE piece.who IS NULL AND what.money = -1 AND what.name = ?1
                     AND piece.look = ?2 AND piece.gone_by IN ({})
                 ORDER BY piece.seen_at DESC, piece.id DESC LIMIT 1",
                kinds.join(",")
            ))?
            .query_row(params![piece.name, piece.look], |row| row.get(0))
            .optional()?)
    }

    /// `name` has `piece` now: the one with the number `from`, or a new one.
    fn new_piece(
        &mut self,
        name: &str,
        piece: &Piece,
        at_ms: u64,
        from: Option<i64>,
    ) -> Result<i64> {
        let who = self.known(name)?.id;
        let what = self.what(&What::Item(piece.name.clone()), at_ms)?;
        self.tx
            .prepare_cached(
                "INSERT INTO piece (id, what, who, bound, stored, uid, instance, look, seen_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT (id) DO UPDATE SET who = excluded.who, bound = excluded.bound,
                     stored = excluded.stored, uid = excluded.uid, instance = excluded.instance,
                     look = excluded.look, seen_at = excluded.seen_at, gone_by = NULL",
            )?
            .execute(params![
                from,
                what,
                who,
                piece.bound,
                piece.stored,
                piece.uid as i64,
                piece.instance as i64,
                piece.look,
                sql(at_ms / 1000)
            ])?;
        Ok(from.unwrap_or_else(|| self.tx.last_insert_rowid()))
    }

    /// `name` has so much more of something that is counted.
    fn hold(
        &mut self,
        name: &str,
        what: &What,
        bound: bool,
        more: Delta,
        at_ms: u64,
    ) -> Result<()> {
        let known = self.known(name)?;
        let who = known.id;
        let key = (what.clone(), bound);
        let held = known.counts.entry(key.clone()).or_default();
        held.amount += more.amount;
        held.stored += more.stored;
        let held = *held;
        if held.is_none() {
            known.counts.remove(&key);
        }
        let what = self.what(what, at_ms)?;
        if held.is_none() {
            self.tx
                .prepare_cached("DELETE FROM held WHERE who = ?1 AND what = ?2 AND bound = ?3")?
                .execute(params![who, what, bound])?;
        } else {
            self.tx
                .prepare_cached(
                    "INSERT INTO held (who, what, bound, amount, stored)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT (who, what, bound)
                     DO UPDATE SET amount = excluded.amount, stored = excluded.stored",
                )?
                .execute(params![who, what, bound, held.amount, held.stored])?;
        }
        Ok(())
    }

    fn entry(&mut self, entry: &Entry<'_>) -> Result<()> {
        let day = sql(entry.at_ms / DAY_MS);
        let what = self.what(entry.what, entry.at_ms)?;
        let why = self.why(entry.cause, day)?;
        let other = match &entry.cause.other {
            Some(name) => Some(self.known(name)?.id),
            None => None,
        };
        let who = entry.who;
        for person in std::iter::once(who).chain(other) {
            self.tx
                .prepare_cached("UPDATE who SET used_day = ?2 WHERE id = ?1 AND used_day < ?2")?
                .execute(params![person, day])?;
        }
        let (look, piece) = match entry.piece {
            Some((id, look)) => ((!look.is_empty()).then_some(look), Some(id)),
            None => (None, None),
        };
        let minute = entry.at_ms / self.merge_ms;
        let mergeable = piece.is_none() && entry.moved == 0;
        let same = Same {
            who,
            what,
            bound: entry.bound,
            gain: entry.amount > 0,
            why,
            other,
        };
        if mergeable {
            if let Some(row) = self.state.growing.get_mut(&same) {
                if row.minute == minute {
                    row.amount += entry.amount;
                    row.times += 1;
                    self.state.merged += 1;
                    self.tx
                        .prepare_cached(
                            "UPDATE entry SET amount = ?2, times = ?3, balance = ?4
                             WHERE id = ?1",
                        )?
                        .execute(params![row.row, row.amount, row.times, entry.balance])?;
                    return Ok(());
                }
            }
        }
        self.tx
            .prepare_cached(
                "INSERT INTO entry
                     (at, who, what, piece, bound, amount, times, moved, balance, why, other, look)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8, ?9, ?10, ?11)",
            )?
            .execute(params![
                sql(entry.at_ms / 1000),
                who,
                what,
                piece,
                entry.bound,
                entry.amount,
                (entry.moved != 0).then_some(entry.moved),
                entry.balance,
                why,
                other,
                look
            ])?;
        self.state.written += 1;
        if mergeable {
            let row = Growing {
                row: self.tx.last_insert_rowid(),
                minute,
                amount: entry.amount,
                times: 1,
            };
            if self.state.growing.len() > MOST_NAMES {
                self.state.growing.retain(|_, row| row.minute >= minute);
            }
            self.state.growing.insert(same, row);
        }
        Ok(())
    }

    /// The number of a money or an item.
    fn what(&mut self, what: &What, at_ms: u64) -> Result<i64> {
        let day = sql(at_ms / DAY_MS);
        if let Some((id, used)) = self.state.whats.get(what) {
            if *used >= day {
                return Ok(*id);
            }
        }
        let (money, name) = match what {
            What::Money(index) => (i64::from(*index), diff::MONEY[usize::from(*index)]),
            What::Item(name) => (-1, name.as_str()),
        };
        let (id, used) = self
            .tx
            .prepare_cached(
                "INSERT INTO what (money, name, used_day) VALUES (?1, ?2, ?3)
                 ON CONFLICT (money, name) DO UPDATE SET used_day = MAX(used_day, excluded.used_day)
                 RETURNING id, used_day",
            )?
            .query_row(params![money, name, day], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?;
        self.state.whats.insert(what.clone(), (id, used));
        Ok(id)
    }

    fn why(&mut self, cause: &Cause, day: i64) -> Result<i64> {
        let detail = cause.detail.as_deref().unwrap_or("");
        let key = (cause.kind as u8, cause.assistant, detail.to_owned());
        if let Some((id, used)) = self.state.whys.get(&key) {
            if *used >= day {
                return Ok(*id);
            }
        }
        if cause.kind == Kind::Unknown {
            // `causes.rs` or a refinement should know it.
            tracing::warn!(last = detail, "something changed for no known reason");
        }
        let assistant = cause.assistant;
        tracing::debug!(kind = ?cause.kind, detail, assistant, "a source");
        let (id, used) = self
            .tx
            .prepare_cached(
                "INSERT INTO why (kind, assistant, detail, used_day) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (kind, assistant, detail)
                 DO UPDATE SET used_day = MAX(used_day, excluded.used_day)
                 RETURNING id, used_day",
            )?
            .query_row(params![key.0, key.1, detail, day], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?;
        self.state.whys.insert(key, (id, used));
        Ok(id)
    }

    /// What the book knows of `name`, read from the file when needed.
    fn known(&mut self, name: &str) -> Result<&mut Known> {
        if !self.state.known.contains_key(name) {
            let known = self.read(name)?;
            self.state.missed.remove(name);
            self.state.known.insert(name.to_owned(), known);
        }
        let known = self.state.known.get_mut(name).expect("just put there");
        known.used = Instant::now();
        Ok(known)
    }

    fn read(&self, name: &str) -> Result<Known> {
        let found: Option<i64> = self
            .tx
            .prepare_cached("SELECT id FROM who WHERE name = ?1 ORDER BY id DESC LIMIT 1")?
            .query_row([name], |row| row.get(0))
            .optional()?;
        let id = match found {
            Some(id) => id,
            None => self.new_person(name)?,
        };
        let mut known = Known {
            id,
            step: 0,
            holdings: None,
            counts: BTreeMap::new(),
            pieces: BTreeMap::new(),
            first: None,
            missed: self.state.missed.contains(name),
            used: Instant::now(),
        };
        let mut held = self.tx.prepare_cached(
            "SELECT what.money, what.name, held.bound, held.amount, held.stored
             FROM held JOIN what ON what.id = held.what WHERE held.who = ?1",
        )?;
        let mut rows = held.query([id])?;
        while let Some(row) = rows.next()? {
            let what = match row.get::<_, i64>(0)? {
                -1 => What::Item(row.get(1)?),
                money => What::Money(u8::try_from(money)?),
            };
            let held = Delta {
                amount: row.get(3)?,
                stored: row.get(4)?,
            };
            known.counts.insert((what, row.get(2)?), held);
        }
        let mut pieces = self.tx.prepare_cached(
            "SELECT piece.id, what.name, piece.bound, piece.stored, piece.uid, piece.instance,
                 piece.look
             FROM piece JOIN what ON what.id = piece.what WHERE piece.who = ?1",
        )?;
        let mut rows = pieces.query([id])?;
        while let Some(row) = rows.next()? {
            let piece = Piece {
                name: row.get(1)?,
                bound: row.get(2)?,
                stored: row.get(3)?,
                uid: row.get::<_, i64>(4)? as u64,
                instance: row.get::<_, i64>(5)? as u64,
                look: row.get(6)?,
            };
            known.pieces.insert(row.get(0)?, piece);
        }
        // Somebody who was only named by others has nothing yet either.
        if known.counts.is_empty() && known.pieces.is_empty() {
            let entries: bool = self
                .tx
                .prepare_cached("SELECT EXISTS (SELECT 1 FROM entry WHERE who = ?1)")?
                .query_row([id], |row| row.get(0))?;
            known.first = (!entries).then_some(Kind::FirstSeen);
        }
        Ok(known)
    }

    fn new_person(&self, name: &str) -> Result<i64> {
        let day = sql(super::now_ms() / DAY_MS);
        self.tx
            .prepare_cached("INSERT INTO who (name, used_day) VALUES (?1, ?2)")?
            .execute(params![name, day])?;
        Ok(self.tx.last_insert_rowid())
    }

    /// A new character. Whoever had the name before is somebody else.
    fn created(&mut self, name: &str) -> Result<()> {
        self.new_person(name)?;
        self.state.known.remove(name);
        self.known(name)?.first = Some(Kind::NewCharacter);
        Ok(())
    }

    fn renamed(&mut self, old: &str, new: &str) -> Result<()> {
        let id = self.known(old)?.id;
        self.tx
            .prepare_cached("UPDATE who SET name = ?2 WHERE id = ?1")?
            .execute(params![id, new])?;
        // Somebody who had the name earlier would be found first.
        self.tx.execute(
            "UPDATE who SET name = name || ' #' || id WHERE name = ?1 AND id > ?2",
            params![new, id],
        )?;
        if let Some(known) = self.state.known.remove(old) {
            self.state.known.insert(new.to_owned(), known);
        }
        Ok(())
    }
}
