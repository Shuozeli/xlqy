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

### 2. Poll the save by revision, over one shared SSH connection

The save's `characters` table has a `revision` column that grows with each
snapshot. Each poll sends the revisions and 日志 sequences already held as a
`VALUES` list, so SQLite on the host parses only the JSON of saves that
changed and returns only new entries.

- **Measured:** a full first read (55 characters, 7,655 entries) took 6.4 s.
  A quick poll takes about 0.6 s with SSH connection sharing
  (`ControlMaster`), against several seconds for a new login through a jump
  host.
- **Rejected:** a full read every 10 s, which would parse about 2 MB of JSON
  on a small game host each time; and a full read every 5 minutes only,
  which is not live.
- **Read as the server's account, not root (2026-12-09).** The first build
  read the save as root. The server opens a SQLite connection per write, so
  the save's `-wal` and `-shm` files come and go; when the root reader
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
- **Never read:** password and token columns of the save.
- **Retention.** Presence is kept 30 days; the 日志, sessions and state
  points for good.

## Costs (measured on the production setup)

- **Dashboard service:** about 14 MB RSS.
- **Live push:** about 59 KB per report, about every 10 s while someone plays,
  plus every 30 s.
- **Game host:** one `sqlite3` read per 10 s, parsing only changed saves, and
  one `journalctl` process.
- **Game server:** a few log lines per active player per minute.

## Open questions and follow-ups

Pending work is tracked in
[`ops/player-dashboard/TASKS.md`](../../ops/player-dashboard/TASKS.md).
