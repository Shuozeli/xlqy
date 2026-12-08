"""Local history for the dashboard: events, journal cursors, character snapshot.

The game server's journal rotates and the save database only knows each
character's latest state, so the dashboard keeps its own SQLite file on the
operator's host. Re-reading the same journal lines is harmless: events are
unique per (source, time, kind, character, account, detail).
"""

from __future__ import annotations

import sqlite3
from dataclasses import dataclass
from pathlib import Path

from .activity import Event

_SCHEMA = """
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
"""


@dataclass(frozen=True)
class Character:
    account: str
    name: str
    deleted: bool
    level: int | None
    profession: str
    asc_class: str
    online_secs: int | None
    saved_at_ms: int | None
    map: str


class Store:
    def __init__(self, path: Path | str):
        self.db = sqlite3.connect(str(path))
        self.db.executescript(_SCHEMA)

    def close(self) -> None:
        self.db.close()

    def add_events(self, source: str, events: list[Event]) -> int:
        before = self.db.total_changes
        self.db.executemany(
            "INSERT OR IGNORE INTO events (source, ts_ms, kind, character, account, detail) VALUES (?, ?, ?, ?, ?, ?)",
            [(source, e.ts_ms, e.kind, e.character, e.account, e.detail) for e in events],
        )
        self.db.commit()
        return self.db.total_changes - before

    def events(self) -> list[Event]:
        rows = self.db.execute("SELECT ts_ms, kind, character, account, detail FROM events ORDER BY ts_ms, rowid")
        return [Event(*row) for row in rows]

    def cursor(self, source: str) -> str | None:
        row = self.db.execute("SELECT cursor FROM cursors WHERE source = ?", (source,)).fetchone()
        return row[0] if row else None

    def set_cursor(self, source: str, cursor: str, now_ms: int) -> None:
        self.db.execute(
            "INSERT INTO cursors (source, cursor, updated_ms) VALUES (?, ?, ?) "
            "ON CONFLICT (source) DO UPDATE SET cursor = excluded.cursor, updated_ms = excluded.updated_ms",
            (source, cursor, now_ms),
        )
        self.db.commit()

    def replace_characters(self, characters: list[Character]) -> None:
        with self.db:
            self.db.execute("DELETE FROM characters")
            self.db.executemany(
                "INSERT OR REPLACE INTO characters VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                [(c.account, c.name, int(c.deleted), c.level, c.profession, c.asc_class,
                  c.online_secs, c.saved_at_ms, c.map) for c in characters],
            )

    def characters(self) -> list[Character]:
        rows = self.db.execute(
            "SELECT account, name, deleted, level, profession, asc_class, online_secs, saved_at_ms, map FROM characters"
        )
        return [Character(r[0], r[1], bool(r[2]), r[3], r[4] or "", r[5] or "", r[6], r[7], r[8] or "") for r in rows]

    def meta(self, key: str) -> str | None:
        row = self.db.execute("SELECT value FROM meta WHERE key = ?", (key,)).fetchone()
        return row[0] if row else None

    def set_meta(self, key: str, value: str) -> None:
        self.db.execute(
            "INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            (key, value),
        )
        self.db.commit()
