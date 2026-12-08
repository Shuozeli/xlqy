//! Local history: events, journal cursors, the character snapshot, status.
//!
//! The game server's journal rotates and the save only knows each character's
//! latest state, so the dashboard keeps its own SQLite file on the operator's
//! host. Re-reading journal lines is harmless: events are unique per
//! (source, time, kind, character, account, detail).

use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};

use crate::activity::{Event, Kind};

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
CREATE TABLE IF NOT EXISTS characters (
  account TEXT NOT NULL,
  name TEXT NOT NULL,
  deleted INTEGER NOT NULL,
  level INTEGER,
  profession TEXT,
  asc_class TEXT,
  online_secs INTEGER,
  saved_at_ms INTEGER,
  map TEXT,
  PRIMARY KEY (account, name)
);
CREATE TABLE IF NOT EXISTS meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    pub account: String,
    pub name: String,
    pub deleted: bool,
    pub level: Option<i64>,
    pub profession: String,
    pub asc_class: String,
    pub online_secs: Option<i64>,
    pub saved_at_ms: Option<i64>,
    pub map: String,
}

pub struct Store {
    db: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        let db = Connection::open(path).with_context(|| format!("open {}", path.display()))?;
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

    pub fn replace_characters(&mut self, characters: &[Character]) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM characters", [])?;
        {
            let mut insert = tx.prepare("INSERT OR REPLACE INTO characters VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")?;
            for c in characters {
                insert.execute(params![
                    c.account, c.name, c.deleted, c.level, c.profession, c.asc_class, c.online_secs, c.saved_at_ms, c.map
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn characters(&self) -> Result<Vec<Character>> {
        let mut query = self.db.prepare(
            "SELECT account, name, deleted, level, profession, asc_class, online_secs, saved_at_ms, map FROM characters",
        )?;
        let rows = query.query_map([], |r| {
            Ok(Character {
                account: r.get(0)?,
                name: r.get(1)?,
                deleted: r.get(2)?,
                level: r.get(3)?,
                profession: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                asc_class: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                online_secs: r.get(6)?,
                saved_at_ms: r.get(7)?,
                map: r.get::<_, Option<String>>(8)?.unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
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
