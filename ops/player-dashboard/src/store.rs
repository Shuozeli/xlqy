//! Local history: events, journal cursors, characters, 日志 entries, status.
//!
//! The game server's journal rotates, and the game keeps only each
//! character's latest state and its newest 1,000 日志 entries, so the
//! dashboard keeps its own SQLite file on the operator's host and never
//! forgets.
//!
//! * `events`: session lines of the journal, unique per (source, time, kind,
//!   character, account, detail), so re-reading lines is harmless.
//! * `character_state`: each character's latest save, with its revision.
//! * `log_entries`: every 日志 entry ever seen, unique per (account,
//!   character, seq, at_ms): a log that begins again restarts its sequence
//!   but not its clock.
//! * `log_positions`: the last 日志 entry copied under each character name.
//! * `state_points`: the saves where level, experience, gold or position
//!   changed, for the per-player charts.
//! * `presence`: the server's operator lines of where online characters are
//!   and which commands they send (pruned after `PRESENCE_DAYS`).
//! * `feedback_triage`: what the operator decided about each 问题反馈. The
//!   reports themselves stay on the game host and are never stored here.
//!
//! Chat is never stored here: it lives only in memory (`act::ChatBuffer`).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::act::Presence;
use crate::activity::{Event, Kind};
use crate::feedback::{State, Triage};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS events (
  source TEXT NOT NULL,
  ts_ms INTEGER NOT NULL,
  kind TEXT NOT NULL,
  character TEXT NOT NULL DEFAULT '',
  account TEXT NOT NULL DEFAULT '',
  detail TEXT NOT NULL DEFAULT '',
  UNIQUE (source, ts_ms, kind, character, account, detail)
);
CREATE INDEX IF NOT EXISTS events_ts ON events (ts_ms);
CREATE TABLE IF NOT EXISTS cursors (
  source TEXT PRIMARY KEY,
  cursor TEXT NOT NULL,
  updated_ms INTEGER NOT NULL
);
DROP TABLE IF EXISTS characters;
CREATE TABLE IF NOT EXISTS character_state (
  account TEXT NOT NULL,
  name TEXT NOT NULL,
  deleted INTEGER NOT NULL,
  revision INTEGER NOT NULL,
  level INTEGER,
  profession TEXT NOT NULL DEFAULT '',
  asc_class TEXT NOT NULL DEFAULT '',
  online_secs INTEGER,
  saved_at_ms INTEGER,
  map TEXT NOT NULL DEFAULT '',
  x INTEGER,
  y INTEGER,
  gold INTEGER,
  exp INTEGER,
  vending INTEGER NOT NULL DEFAULT 0,
  guild TEXT NOT NULL DEFAULT '',
  log_version INTEGER,
  log_seq INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (account, name)
);
CREATE TABLE IF NOT EXISTS log_entries (
  account TEXT NOT NULL,
  character TEXT NOT NULL,
  seq INTEGER NOT NULL,
  at_ms INTEGER NOT NULL,
  category TEXT NOT NULL,
  kind TEXT NOT NULL,
  subject TEXT NOT NULL DEFAULT '',
  subject_id TEXT NOT NULL DEFAULT '',
  counterpart TEXT NOT NULL DEFAULT '',
  place TEXT NOT NULL DEFAULT '',
  quantity INTEGER NOT NULL DEFAULT 0,
  amount INTEGER NOT NULL DEFAULT 0,
  gold_delta INTEGER NOT NULL DEFAULT 0,
  before_value INTEGER NOT NULL DEFAULT 0,
  after_value INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (account, character, seq, at_ms)
);
CREATE INDEX IF NOT EXISTS log_entries_at ON log_entries (at_ms);
CREATE INDEX IF NOT EXISTS log_entries_character ON log_entries (character, at_ms);
CREATE TABLE IF NOT EXISTS log_positions (
  character TEXT PRIMARY KEY,
  seq INTEGER NOT NULL,
  at_ms INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS state_points (
  account TEXT NOT NULL,
  character TEXT NOT NULL,
  at_ms INTEGER NOT NULL,
  level INTEGER,
  exp INTEGER,
  gold INTEGER,
  map TEXT NOT NULL DEFAULT '',
  x INTEGER,
  y INTEGER,
  PRIMARY KEY (account, character, at_ms)
);
CREATE TABLE IF NOT EXISTS presence (
  character TEXT NOT NULL,
  ts_ms INTEGER NOT NULL,
  map TEXT NOT NULL DEFAULT '',
  x INTEGER,
  y INTEGER,
  level INTEGER,
  life INTEGER,
  life_max INTEGER,
  mana INTEGER,
  mana_max INTEGER,
  dead INTEGER NOT NULL DEFAULT 0,
  commands TEXT NOT NULL DEFAULT '',
  ended INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (character, ts_ms)
);
CREATE INDEX IF NOT EXISTS presence_ts ON presence (ts_ms);
DROP TABLE IF EXISTS chat;
CREATE TABLE IF NOT EXISTS feedback_triage (
  source TEXT NOT NULL,
  id INTEGER NOT NULL,
  report_ms INTEGER NOT NULL,
  state TEXT NOT NULL,
  note TEXT NOT NULL DEFAULT '',
  changed_ms INTEGER NOT NULL,
  PRIMARY KEY (source, id)
);
CREATE TABLE IF NOT EXISTS meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
";

/// A character as of its latest save.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Character {
    pub account: String,
    pub name: String,
    pub deleted: bool,
    pub revision: i64,
    pub level: Option<i64>,
    pub profession: String,
    pub asc_class: String,
    pub online_secs: Option<i64>,
    pub saved_at_ms: Option<i64>,
    pub map: String,
    pub x: Option<i64>,
    pub y: Option<i64>,
    pub gold: Option<i64>,
    pub exp: Option<i64>,
    pub vending: bool,
    pub guild: String,
}

type Point<'a> = (Option<i64>, Option<i64>, Option<i64>, &'a str, Option<i64>, Option<i64>);

impl Character {
    fn point(&self) -> Point<'_> {
        (self.level, self.exp, self.gold, &self.map, self.x, self.y)
    }
}

/// One 日志 entry (`PlayerLogEntry` of the game's shared crate).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogEntry {
    pub account: String,
    pub character: String,
    pub seq: i64,
    pub at_ms: i64,
    pub category: String,
    pub kind: String,
    pub subject: String,
    pub subject_id: String,
    pub counterpart: String,
    pub place: String,
    pub quantity: i64,
    pub amount: i64,
    pub gold_delta: i64,
    pub before: i64,
    pub after: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatePoint {
    pub at_ms: i64,
    pub level: Option<i64>,
    pub exp: Option<i64>,
    pub gold: Option<i64>,
    pub map: String,
    pub x: Option<i64>,
    pub y: Option<i64>,
}

/// What the dashboard already holds of one character, for the save poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub account: String,
    pub name: String,
    pub revision: i64,
}

/// The last 日志 entry copied of a character (0 and 0: none yet). The game's
/// log knows only names; `account` is whose the name is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogPosition {
    pub account: String,
    pub character: String,
    pub seq: i64,
    pub at_ms: i64,
}

/// One read of the save: the characters that changed since the known
/// revisions, and the account count.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Poll {
    /// Every character of the save is listed, not only changed ones, so the
    /// ones missing from it are gone.
    pub full: bool,
    pub characters: Vec<Character>,
    pub accounts_total: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Applied {
    pub characters: usize,
    pub removed: usize,
}

impl Applied {
    pub fn changed(&self) -> bool {
        self.characters + self.removed > 0
    }
}

pub struct Store {
    db: Connection,
}

const CHARACTER_COLUMNS: &str = "account, name, deleted, revision, level, profession, asc_class, online_secs, \
saved_at_ms, map, x, y, gold, exp, vending, guild";
const ENTRY_COLUMNS: &str = "account, character, seq, at_ms, category, kind, subject, subject_id, counterpart, \
place, quantity, amount, gold_delta, before_value, after_value";

fn character_row(r: &Row) -> rusqlite::Result<Character> {
    Ok(Character {
        account: r.get(0)?,
        name: r.get(1)?,
        deleted: r.get(2)?,
        revision: r.get(3)?,
        level: r.get(4)?,
        profession: r.get(5)?,
        asc_class: r.get(6)?,
        online_secs: r.get(7)?,
        saved_at_ms: r.get(8)?,
        map: r.get(9)?,
        x: r.get(10)?,
        y: r.get(11)?,
        gold: r.get(12)?,
        exp: r.get(13)?,
        vending: r.get(14)?,
        guild: r.get(15)?,
    })
}

fn entry_row(r: &Row) -> rusqlite::Result<LogEntry> {
    Ok(LogEntry {
        account: r.get(0)?,
        character: r.get(1)?,
        seq: r.get(2)?,
        at_ms: r.get(3)?,
        category: r.get(4)?,
        kind: r.get(5)?,
        subject: r.get(6)?,
        subject_id: r.get(7)?,
        counterpart: r.get(8)?,
        place: r.get(9)?,
        quantity: r.get(10)?,
        amount: r.get(11)?,
        gold_delta: r.get(12)?,
        before: r.get(13)?,
        after: r.get(14)?,
    })
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        let db = Connection::open(path).with_context(|| format!("open {}", path.display()))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        Store::init(db)
    }

    pub fn in_memory() -> Result<Store> {
        Store::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> Result<Store> {
        db.execute_batch(SCHEMA)?;
        Ok(Store { db })
    }

    /// Stores new events; returns how many were not already there.
    pub fn add_events(&mut self, source: &str, events: &[Event]) -> Result<usize> {
        let tx = self.db.transaction()?;
        let mut added = 0;
        {
            let mut insert = tx.prepare(
                "INSERT OR IGNORE INTO events (source, ts_ms, kind, character, account, detail) VALUES (?, ?, ?, ?, ?, ?)",
            )?;
            for e in events {
                added += insert.execute(params![source, e.ts_ms, e.kind.as_str(), e.character, e.account, e.detail])?;
            }
        }
        tx.commit()?;
        Ok(added)
    }

    /// Every event in time order (ties keep the order they were stored in).
    pub fn events(&self) -> Result<Vec<Event>> {
        let mut query =
            self.db.prepare("SELECT ts_ms, kind, character, account, detail FROM events ORDER BY ts_ms, rowid")?;
        let rows = query.query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?;
        let mut events = Vec::new();
        for row in rows {
            let (ts_ms, kind, character, account, detail) = row?;
            // An unknown kind was written by a newer version: skip it.
            if let Some(kind) = Kind::parse(&kind) {
                events.push(Event { ts_ms, kind, character, account, detail });
            }
        }
        Ok(events)
    }

    pub fn cursor(&self, source: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT cursor FROM cursors WHERE source = ?", [source], |r| r.get(0)).optional()?)
    }

    pub fn set_cursor(&self, source: &str, cursor: &str, now_ms: i64) -> Result<()> {
        self.db.execute(
            "INSERT INTO cursors (source, cursor, updated_ms) VALUES (?, ?, ?) \
             ON CONFLICT (source) DO UPDATE SET cursor = excluded.cursor, updated_ms = excluded.updated_ms",
            params![source, cursor, now_ms],
        )?;
        Ok(())
    }

    /// Stores one save poll: changed characters and a state point wherever
    /// level, experience, gold or position changed. A full poll also forgets
    /// characters the save no longer has.
    pub fn apply_poll(&mut self, poll: &Poll) -> Result<Applied> {
        let tx = self.db.transaction()?;
        let mut applied = Applied::default();
        {
            let mut previous =
                tx.prepare(&format!("SELECT {CHARACTER_COLUMNS} FROM character_state WHERE account = ? AND name = ?"))?;
            let mut upsert = tx.prepare(&format!(
                "INSERT OR REPLACE INTO character_state ({CHARACTER_COLUMNS}) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
            ))?;
            let mut point = tx.prepare(
                "INSERT OR IGNORE INTO state_points (account, character, at_ms, level, exp, gold, map, x, y) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )?;
            for c in &poll.characters {
                let old = previous.query_row(params![c.account, c.name], character_row).optional()?;
                if old.as_ref() == Some(c) {
                    continue;
                }
                let moved = old.as_ref().is_none_or(|o| o.point() != c.point());
                if let (true, Some(at)) = (moved, c.saved_at_ms) {
                    point.execute(params![c.account, c.name, at, c.level, c.exp, c.gold, c.map, c.x, c.y])?;
                }
                upsert.execute(params![
                    c.account,
                    c.name,
                    c.deleted,
                    c.revision,
                    c.level,
                    c.profession,
                    c.asc_class,
                    c.online_secs,
                    c.saved_at_ms,
                    c.map,
                    c.x,
                    c.y,
                    c.gold,
                    c.exp,
                    c.vending,
                    c.guild
                ])?;
                applied.characters += 1;
            }
        }
        if poll.full {
            let present: HashSet<(&str, &str)> =
                poll.characters.iter().map(|c| (c.account.as_str(), c.name.as_str())).collect();
            let mut gone = Vec::new();
            {
                let mut all = tx.prepare("SELECT account, name FROM character_state")?;
                let rows = all.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
                for row in rows {
                    let (account, name) = row?;
                    if !present.contains(&(account.as_str(), name.as_str())) {
                        gone.push((account, name));
                    }
                }
            }
            for (account, name) in &gone {
                tx.execute("DELETE FROM character_state WHERE account = ? AND name = ?", params![account, name])?;
            }
            applied.removed = gone.len();
        }
        if let Some(total) = poll.accounts_total {
            tx.execute(
                "INSERT INTO meta (key, value) VALUES ('accounts_total', ?) \
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                [total.to_string()],
            )?;
        }
        tx.commit()?;
        Ok(applied)
    }

    /// What the save poll needs to ask only for what changed.
    pub fn known(&self) -> Result<Vec<Known>> {
        let mut query =
            self.db.prepare("SELECT account, name, revision FROM character_state ORDER BY account, name")?;
        let rows = query.query_map([], |r| {
            Ok(Known { account: r.get(0)?, name: r.get(1)?, revision: r.get(2)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Where the 日志 of each character seen at or after `since_ms` was left:
    /// saved, or in a line of the server's journal. A name belongs to its
    /// living character, or to the one saved last.
    pub fn log_positions(&self, since_ms: i64) -> Result<Vec<LogPosition>> {
        let mut query = self.db.prepare(
            "WITH seen(name) AS (SELECT name FROM character_state WHERE ?1 = ?2 OR saved_at_ms >= ?1 \
             UNION SELECT character FROM events WHERE ts_ms >= ?1 \
             UNION SELECT character FROM presence WHERE ts_ms >= ?1) \
             SELECT c.account, c.name, ifnull(p.seq, 0), ifnull(p.at_ms, 0) FROM character_state c \
             LEFT JOIN log_positions p ON p.character = c.name WHERE c.name IN (SELECT name FROM seen) \
             ORDER BY c.name, c.deleted, c.saved_at_ms DESC, c.account",
        )?;
        let rows = query.query_map([since_ms, i64::MIN], |r| {
            Ok(LogPosition { account: r.get(0)?, character: r.get(1)?, seq: r.get(2)?, at_ms: r.get(3)? })
        })?;
        let mut positions = rows.collect::<Result<Vec<_>, _>>()?;
        positions.dedup_by(|later, first| later.character == first.character);
        Ok(positions)
    }

    /// Stores 日志 entries, each character's oldest first, and where each
    /// character's log was left; returns how many were new.
    pub fn add_log(&mut self, entries: &[LogEntry]) -> Result<usize> {
        let tx = self.db.transaction()?;
        let mut added = 0;
        {
            let mut insert = tx.prepare(&format!(
                "INSERT OR IGNORE INTO log_entries ({ENTRY_COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
            ))?;
            for e in entries {
                added += insert.execute(params![
                    e.account,
                    e.character,
                    e.seq,
                    e.at_ms,
                    e.category,
                    e.kind,
                    e.subject,
                    e.subject_id,
                    e.counterpart,
                    e.place,
                    e.quantity,
                    e.amount,
                    e.gold_delta,
                    e.before,
                    e.after
                ])?;
            }
            let mut position = tx.prepare(
                "INSERT INTO log_positions (character, seq, at_ms) VALUES (?, ?, ?) \
                 ON CONFLICT (character) DO UPDATE SET seq = excluded.seq, at_ms = excluded.at_ms",
            )?;
            let last: HashMap<&str, &LogEntry> = entries.iter().map(|e| (e.character.as_str(), e)).collect();
            for (character, e) in last {
                position.execute(params![character, e.seq, e.at_ms])?;
            }
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn characters(&self) -> Result<Vec<Character>> {
        let mut query =
            self.db.prepare(&format!("SELECT {CHARACTER_COLUMNS} FROM character_state ORDER BY account, name"))?;
        let rows = query.query_map([], character_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn character(&self, account: &str, name: &str) -> Result<Option<Character>> {
        Ok(self
            .db
            .query_row(
                &format!("SELECT {CHARACTER_COLUMNS} FROM character_state WHERE account = ? AND name = ?"),
                params![account, name],
                character_row,
            )
            .optional()?)
    }

    /// Entries at or after `since_ms`, oldest first.
    pub fn entries_since(&self, since_ms: i64) -> Result<Vec<LogEntry>> {
        let mut query = self.db.prepare(&format!(
            "SELECT {ENTRY_COLUMNS} FROM log_entries WHERE at_ms >= ? ORDER BY at_ms, account, character, seq"
        ))?;
        let rows = query.query_map([since_ms], entry_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The newest `limit` entries of every character, newest first.
    pub fn latest_entries(&self, limit: usize) -> Result<Vec<LogEntry>> {
        let mut query = self
            .db
            .prepare(&format!("SELECT {ENTRY_COLUMNS} FROM log_entries ORDER BY at_ms DESC, seq DESC LIMIT ?"))?;
        let rows = query.query_map([limit as i64], entry_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// One character's entries, newest first: older than `before_ms` (0 =
    /// from the newest), of `category` when given.
    pub fn character_entries(
        &self,
        account: &str,
        name: &str,
        before_ms: i64,
        category: Option<&str>,
        limit: usize,
    ) -> Result<Vec<LogEntry>> {
        let mut query = self.db.prepare(&format!(
            "SELECT {ENTRY_COLUMNS} FROM log_entries WHERE account = ?1 AND character = ?2 \
             AND (?3 = 0 OR at_ms < ?3) AND (?4 IS NULL OR category = ?4) ORDER BY at_ms DESC, seq DESC LIMIT ?5"
        ))?;
        let rows = query.query_map(params![account, name, before_ms, category, limit as i64], entry_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// One character's entries at or after `since_ms`, oldest first.
    pub fn character_entries_since(&self, account: &str, name: &str, since_ms: i64) -> Result<Vec<LogEntry>> {
        let mut query = self.db.prepare(&format!(
            "SELECT {ENTRY_COLUMNS} FROM log_entries WHERE account = ? AND character = ? AND at_ms >= ? \
             ORDER BY at_ms, seq"
        ))?;
        let rows = query.query_map(params![account, name, since_ms], entry_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Stores one presence line; returns whether it was new.
    pub fn add_presence(&mut self, p: &Presence) -> Result<bool> {
        let added = self.db.execute(
            "INSERT OR IGNORE INTO presence (character, ts_ms, map, x, y, level, life, life_max, mana, mana_max, \
             dead, commands, ended) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                p.character,
                p.ts_ms,
                p.map,
                p.x,
                p.y,
                p.level,
                p.life,
                p.life_max,
                p.mana,
                p.mana_max,
                p.dead,
                p.commands,
                p.end
            ],
        )?;
        Ok(added > 0)
    }

    /// Presence lines at or after `since_ms`, oldest first.
    pub fn presence_since(&self, since_ms: i64) -> Result<Vec<Presence>> {
        let mut query = self.db.prepare(
            "SELECT character, ts_ms, map, x, y, level, life, life_max, mana, mana_max, dead, commands, ended \
             FROM presence WHERE ts_ms >= ? ORDER BY ts_ms",
        )?;
        let rows = query.query_map([since_ms], |r| {
            Ok(Presence {
                character: r.get(0)?,
                ts_ms: r.get(1)?,
                map: r.get(2)?,
                x: r.get(3)?,
                y: r.get(4)?,
                level: r.get(5)?,
                life: r.get(6)?,
                life_max: r.get(7)?,
                mana: r.get(8)?,
                mana_max: r.get(9)?,
                dead: r.get(10)?,
                commands: r.get(11)?,
                end: r.get(12)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Forgets presence lines older than `before_ms`; returns how many.
    pub fn prune_presence(&self, before_ms: i64) -> Result<usize> {
        Ok(self.db.execute("DELETE FROM presence WHERE ts_ms < ?", [before_ms])?)
    }

    /// Every character's state points at or after `since_ms`, oldest first.
    pub fn points_since(&self, since_ms: i64) -> Result<Vec<(String, String, StatePoint)>> {
        let mut query = self.db.prepare(
            "SELECT account, character, at_ms, level, exp, gold, map, x, y FROM state_points \
             WHERE at_ms >= ? ORDER BY at_ms",
        )?;
        let rows = query.query_map([since_ms], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                StatePoint {
                    at_ms: r.get(2)?,
                    level: r.get(3)?,
                    exp: r.get(4)?,
                    gold: r.get(5)?,
                    map: r.get(6)?,
                    x: r.get(7)?,
                    y: r.get(8)?,
                },
            ))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn state_points(&self, account: &str, name: &str, since_ms: i64) -> Result<Vec<StatePoint>> {
        let mut query = self.db.prepare(
            "SELECT at_ms, level, exp, gold, map, x, y FROM state_points \
             WHERE account = ? AND character = ? AND at_ms >= ? ORDER BY at_ms",
        )?;
        let rows = query.query_map(params![account, name, since_ms], |r| {
            Ok(StatePoint {
                at_ms: r.get(0)?,
                level: r.get(1)?,
                exp: r.get(2)?,
                gold: r.get(3)?,
                map: r.get(4)?,
                x: r.get(5)?,
                y: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The operator's decisions about the feedback of `source`, by its id.
    pub fn triage(&self, source: &str) -> Result<HashMap<i64, Triage>> {
        let mut query =
            self.db.prepare("SELECT id, report_ms, state, note, changed_ms FROM feedback_triage WHERE source = ?")?;
        let rows = query.query_map([source], |r| {
            // An unknown state was written by a newer version: it shows as new.
            let state = State::parse(&r.get::<_, String>(2)?).unwrap_or_default();
            Ok((r.get(0)?, Triage { report_ms: r.get(1)?, state, note: r.get(3)?, changed_ms: r.get(4)? }))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn set_triage(&self, source: &str, id: i64, t: &Triage) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO feedback_triage (source, id, report_ms, state, note, changed_ms) \
             VALUES (?, ?, ?, ?, ?, ?)",
            params![source, id, t.report_ms, t.state.as_str(), t.note, t.changed_ms],
        )?;
        Ok(())
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT value FROM meta WHERE key = ?", [key], |r| r.get(0)).optional()?)
    }

    pub fn meta_ms(&self, key: &str) -> Result<Option<i64>> {
        Ok(self.meta(key)?.and_then(|v| v.parse().ok()))
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
