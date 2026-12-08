# Player activity dashboard

An operator page showing who plays and for how long. It is read-only: it
never writes to the game host and never reads password columns.

The page shows:

- who is online now;
- active accounts today and over 7 days, and new characters;
- daily active accounts and daily play hours, with the peak number of
  players at once each day;
- players at once over the last 48 hours;
- an account table and a session table;
- refused logins.

## Data

- **Server log.** The game server's journal lines at info level (enter,
  saved, left, taken over, resumed, refused, server start and stop) are
  fetched over SSH. Each fetch resumes from the last journald cursor.
- **Save snapshot.** One `sqlite3 -readonly` query reads each character's
  account, level, profession, rebirth tier, total online time and last save,
  plus the account count.
- **Local history.** Everything is kept in a SQLite file on the operator's
  host, so history outlives log rotation and a move to another server.

How sessions are counted:

- **Start and end.** A session runs from the character entering the world
  to the line that ends its connection: saved, left, taken over, saving for
  a restart, or offline trust expired.
- **Server restart.** A restart ends open sessions at the last line the old
  process wrote.
- **Character switch.** When an account enters with another character, the
  previous character's session ends.
- **Account links.** Characters are linked to accounts from the save
  snapshot, or from a resume line just before the character enters.

Days are counted in UTC+8 (`--tz-hours`).

## Use

Run from `tools/`, with Python 3.11 or later and no extra packages.
`--ssh` is the SSH command prefix for the game host. Give journal times in
UTC, with the `UTC` suffix, because `journalctl` otherwise reads them in the
host's time zone.

```sh
# first run, or a bounded backfill from a previous host (keeps the cursor)
python3 -m player_dashboard ingest --db history.sqlite3 --source live \
  --ssh "ssh game-host" --since "2026-01-01 00:00:00 UTC"
python3 -m player_dashboard ingest --db history.sqlite3 --source old-host \
  --ssh "ssh old-host" --since "2025-12-01 00:00:00 UTC" --until "2026-01-01 00:00:00 UTC"

# every few minutes: new lines, the save snapshot, then the page
python3 -m player_dashboard update --db history.sqlite3 --source live \
  --ssh "ssh game-host" --out site/
```

- **Failed fetch.** `update` still renders the page, with the error and the
  time of the last good fetch.
- **Output.** The page is one self-contained `site/index.html` that
  refreshes itself every five minutes.

**Serve the page on a private network only.** It contains account and
character names.

## Tests

```sh
uv run --with pytest python -m pytest -q --import-mode=importlib tools/tests/test_player_dashboard.py
```
