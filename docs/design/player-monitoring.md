# Player Monitoring Design

**Status:** implemented. The dashboard was built in PRs #117 and #118; the
server operator log in #119. The server part is live after its first
production deploy.

The owner asked for a dashboard of who plays, then for "a live dashboard with
histories: monitor the user and what they are doing", and then for live
position. Chat was considered and dropped (see Privacy). This document
records how that was designed and why.
The architecture is in
[architecture/operations.md](../architecture/operations.md).

## Goals

1. **Live:** see within seconds who is online, where they are and what they
   are doing.
2. **History:** every character's past activity, kept longer than the game
   keeps it.
3. **Safe for production:** read-only toward the game host. No new network
   surface on the game server. A dashboard failure never touches play.
4. **The repository's rules:** no JSON on any serving boundary, Rust plus
   React/Vite/Mantine (no Python), no private data in the public tree.

Added on 2026-12-26: read and sort the bug reports players send (decision 8).

Out of scope: acting on players (kick, mute, ban), anything players can see,
and alerting.

## Decisions

### 1. Read what the game already records before adding anything

The save already held a durable, typed, per-character event log (the 日志 of
`server/crates/shared/src/player_log/`). It covers kills, pickups, items,
shop, trades, 强化, quests, level-ups, deaths, gold and 挂机. The live save
held 7,655 entries going back about three weeks. The server snapshots a
character after most actions, so polling the save gives a near-live activity
feed with **no server change and no production restart**. The first two
releases of the dashboard used only this and the session lines.

Since 3.0 the 日志 is not in the save but in a file of its own beside it;
decision 9 says how that one is read.

### 2. Poll the save by revision, over one shared SSH connection

The save's `characters` table has a `revision` column that grows with each
snapshot. Each poll sends the revisions already held as a `VALUES` list, so
SQLite on the host parses only the JSON of saves that changed.

- **Measured (2.0, with the 日志 in the save):** a full first read (55 characters, 7,655 entries) took 6.4 s.
  A quick poll takes about 0.6 s with SSH connection sharing
  (`ControlMaster`), against several seconds for a new login through a jump
  host.
- **Rejected:** a full read every 10 s, which would parse about 2 MB of JSON
  on a small game host each time; and a full read every 5 minutes only,
  which is not live.
- **Read as the server's account, not root (2026-12-09).** The first build
  read the save as root. The server then opened a SQLite connection per write
  (now it closes the save after 10 s without one), so the save's `-wal` and `-shm` files come and go; when the root reader
  recreated them, a server write could hit the moment before SQLite handed
  them to `xlqy`. In production two save batches failed that way with
  "unable to open database file", and the next restart exited with that
  error. Both characters were saved again within minutes, so no progress
  was lost. The read now runs through `setpriv --reuid xlqy` and waits up to 5 s
  for a lock.

### 3. Follow the journal instead of re-reading it

`journalctl -f -o export --grep` streams only the lines the dashboard
parses. Export format carries a cursor with every entry, so a reconnect
resumes exactly, and binary fields (messages with colour codes) are handled.
Filtering on the host keeps the stream small.

### 4. Live position: log lines, not an admin API

Position between saves is not in the save, so the server had to say it. The
options were:

| Option | Against |
| --- | --- |
| An admin HTTP/WebSocket endpoint on the game server | A new network surface on production, a new protocol to version, and a second consumer of game state inside the server |
| Writing to a new table in the save | More write load on the save, which is the game's critical store, and a schema to migrate |
| **Lines in the server's own log (chosen)** | Text format: kept small, quoted, and tested on both sides. The lines also stay in the host's persistent journal, which is why chat is not one of them (see Privacy) |

The log already reaches the dashboard through the follow, so the server
change is one module that only watches. It changes no gameplay path, and
`RUST_LOG=info` already lets it through.

### 5. Presence on the heartbeat, with change-based pacing

The session loop already wakes every second for its transport heartbeat.
Presence rides that beat:

- one line every 5 s while anything changed;
- one every 60 s when idle;
- one final `end=1` line.

That is at most 720 lines an hour for an active player. Commands are counted
by kind (`C2sMsg::name`), not logged one by one, so a player who clicks to
walk does not flood the log.

### 6. "What a player is doing" from facts, in a fixed order

A label is only useful if it is predictable. The rules (dead, vending, 挂机,
last-minute commands, last-3-minute 日志, last-2-minute movement, idle) are
one pure function with tests. The detail shown is factual: the monsters
killed in the last 10 minutes, a quest name, a map.

### 7. Binary all the way to the page

The page gets FlatBuffers both on the WebSocket (`Report`, `XPDR`) and over
HTTP (`PlayerDetail`, `XPDP`). Both sides check the identifiers. The
TypeScript bindings come from the same flatc-rs revision as the Rust side,
and the Rust tests encode the fixtures the page's tests decode. The flatc-rs
TypeScript reader follows one offset too many for `[string]` elements; the
bindings test patches that line and fails once flatc-rs is fixed.

### 8. Player feedback: read it live, store only the decisions (2026-12-26)

Players send bug reports from inside the game ([feedback.md](../feedback.md)),
and the server keeps them in `feedback.sqlite3` beside the save. The dashboard
is where the operator already looks, so it shows them in a 反馈 tab with a
state and a note for each.

- **The reports stay on the game host.** They hold account names and whatever
  a player typed. The dashboard's file would be a second copy with its own
  life: a report deleted on the host would live on there. So the dashboard
  holds the newest 500 in memory and reads them again at start. Its file gets
  only the triage: source, id, the report's time, state, note, time changed.
- **The report's time is part of the triage** because a feedback file made
  anew counts from 1 again. Without it, an old 已修 would hide another
  player's new report.
- **Text travels as hex.** `sqlite3 -ascii` separates fields with control
  characters, and a player can type any character.
- **The list is not in the pushed `Report`.** Five hundred long reports are
  over a megabyte, and a report is pushed about every 10 s. The `Report`
  carries a version and the count of 新; the open tab fetches the list when
  the version changes.
- **A source name in the schema and the key** (`game`) leaves room for another
  place reports may come from. Nothing else is prepared for it.
- **The one thing the page can change** is this triage. The POST is
  FlatBuffers, needs the page's own `Origin`, and writes only the dashboard's
  file.

### 9. The 3.0 日志: a seek per character, and no file made (2026-12-26)

The 3.0 server writes the 日志 to `<save name>.event_log.sqlite3`, keyed by
(character name, sequence). There is no index over time and no account.

- **A seek per character.** "Everything since the last read" would be a scan of
  the whole table every 10 seconds. Instead the read sends the last entry held
  of each character and SQLite seeks each one by the primary key. On a file
  with 500 characters and 550,000 entries that takes about 10 ms. Only the
  characters seen lately are asked for, and every 5 minutes all of them.
- **The place in the log is a sequence and a time, kept per name.** A sequence
  alone cannot tell a log that began again from one that went on. The name is
  the log's own key: when it passes to another account, the new owner's
  entries begin after the last one read, not at the old owner's first.
- **No file is made on the host.** The server closes this file when the last
  player leaves, and SQLite then removes `-wal` and `-shm`. A `-readonly`
  reader that comes next makes an empty `-wal`. So the read tells SQLite to
  leave the `-shm` alone while there is a `-wal`, and that the file does not
  change when there is none.
- **Names on this side, checked against the server.** The log holds numbers. The
  dashboard's own table of names is compared with the server's enums by a
  test; a number unknown at run time is shown as unknown and stops nothing.
- **Other columns stop the read,** with an error on the page: guessing at a
  table that changed would fill the history with wrong entries for good.
- **2.0 saves:** the 日志 in the JSON is no longer read. Entries copied before
  stay in the history.

## Privacy

- **Where it runs.** The dashboard holds account names, character names and
  positions, so it runs only on a private network. The WebSocket refuses
  other origins.
- **No chat** (owner, 2026-12-09).
  - The server logs no chat, not even a count of chat commands, and the
    dashboard stores and shows none.
  - How it got there: a first version logged admitted chat lines, and the
    dashboard stored them for good, which nobody had asked for. The owner
    said chat must not be preserved. Every chat line would also have stayed
    in the game host's persistent journal, so the owner chose to stop
    logging chat.
  - None of this reached production, so no chat was ever recorded.
- **Feedback:** held in memory, never in the dashboard's file (decision 8).
  How long the reports are kept is decided on the game host.
- **Never read:** password and token columns of the save.
- **Retention.** Presence is kept 30 days; the 日志, sessions and state
  points for good.

## Costs (measured on the production setup)

- **Dashboard service:** about 14 MB RSS.
- **Live push:** about 59 KB per report, about every 10 s while someone plays,
  plus every 30 s.
- **Game host:** three short `sqlite3` reads per 10 s (save, 日志, feedback) and
  one `journalctl` process.
- **Game server:** a few log lines per active player per minute.

## Open questions and follow-ups

Pending work is tracked in
[`ops/player-dashboard/TASKS.md`](../../ops/player-dashboard/TASKS.md).
