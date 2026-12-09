# Operations: Player Monitoring (`ops/player-dashboard/`, server `activity_log.rs`)

An operator watches, live, who plays, where each character is, what it is
doing and what it says, and keeps the history of every character. Three
pieces do this:

- **the game server's operator log**: `[act]` lines that the server writes to
  its own log;
- **the dashboard service**: a Rust (axum) process on a private operator host.
  It reads the game host over SSH, read-only, and keeps its own SQLite
  history;
- **the dashboard page**: React + Vite + Mantine, fed by binary FlatBuffers
  over a WebSocket.

Design decisions and their reasons are in
[design/player-monitoring.md](../design/player-monitoring.md). Usage is in
[`ops/player-dashboard/README.md`](../../ops/player-dashboard/README.md), and a
hands-on walk-through is in
[`ops/player-dashboard/CODELAB.md`](../../ops/player-dashboard/CODELAB.md).

## Data flow

```mermaid
flowchart LR
    subgraph GameHost["Game host (production)"]
        Server["Game server<br/>(server/crates/server)"]
        Journal["journald<br/>session lines + [act] lines"]
        Save["save.sqlite3<br/>characters (revision, JSON save with 日志)"]
        Server -->|"tracing, info"| Journal
        Server -->|"write-behind snapshots"| Save
    end

    subgraph OpsHost["Private operator host"]
        Service["xlqy-player-dashboard<br/>(collect, store, report, web)"]
        History["history.sqlite3<br/>events, character_state, log_entries,<br/>state_points, presence<br/>(chat: memory only)"]
        Service --> History
    end

    Page["Dashboard page<br/>(React + Mantine)"]

    Journal -->|"ssh: journalctl -f -o export --grep<br/>(live, cursor-resumed)"| Service
    Save -->|"ssh: sqlite3 -readonly -ascii<br/>(every 10 s, changed saves only)"| Service
    Service -->|"WebSocket /api/live<br/>binary FlatBuffers Report"| Page
    Page -->|"GET /api/player/&lt;account&gt;/&lt;name&gt;<br/>FlatBuffers PlayerDetail"| Service
```

## Sources

| Source | What it gives | How it is read | Latency |
| --- | --- | --- | --- |
| Session lines of the server log (`ws.rs`, `ws/session_handler.rs`, `session.rs`) | Enter, saved, left, taken over, restart save, offline trust expired, resumed, refused, server start and stop | `journalctl -f -o export --grep=…`, resumed from the journald cursor | About a second |
| `[act] presence` lines (`activity_log.rs`) | Map, position, level, life, mana, dead, the client commands since the last line | The same follow | 5 s while active, 60 s idle |
| `[act] chat` lines (`activity_log.rs`) | Every chat line the server admitted: channel, recipient, text, muted | The same follow | About a second |
| The save (`characters` table) | Level, profession, rebirth tier, map, position, gold, experience, vending, guild, and the character's 日志 | `sqlite3 -readonly -ascii` with the held revisions and 日志 sequences | `--poll-secs`, default 10 s |

The 日志 is the game's own per-character event log
(`server/crates/shared/src/player_log/`, schema version 1). It holds kills,
pickups, items gained and lost, shop buys and sells, trades, 强化, quests,
level-ups, deaths, gold changes and 挂机 start and stop. The save keeps the
newest 1,000 entries per character. The server snapshots a character after
most actions, so the save is close to live.

## The operator log contract

`server/crates/server/src/activity_log.rs` writes these lines at `info`. They
only watch: nothing in the game reads or changes because of them.

```text
[act] "<character>" presence map="<map>" x=<n> y=<n> level=<n> life=<n>/<max> mana=<n>/<max> dead=0|1 cmds="<Name>:<n>,…" [end=1]
[act] "<character>" chat channel=<0..5> to="<recipient>" muted=0|1 text="<text>"
```

- **Quoting.** Names and free text are Rust-quoted (`{:?}`): quotes,
  backslashes and control characters are escaped, and CJK stays as is.
  `ops/player-dashboard/src/act.rs` reads them back.
- **When presence is written.** The session's existing 1 s heartbeat checks
  whether a line is due:
  - every 5 s (`PRESENCE_EVERY`) while the character moved, its vitals
    changed, or it sent commands;
  - every 60 s (`PRESENCE_IDLE_EVERY`) otherwise;
  - once more with `end=1` when the session's loop returns, however it ended.
- **`cmds`.** It counts the client commands (`C2sMsg::name`) that reached the
  game's command handler since the previous line. Ping, resource, locale,
  log-page and login frames are not counted.
- **Chat.** The line is written once the server admits a message, before
  delivery. `muted=1` marks a sender under the chat ban (`FORBID_CHAT`), whose
  line nobody receives.
- **Channels** are those of `Channel` in `schema/protocol/common.fbs`:
  0 world, 1 map, 2 near, 3 team, 4 guild, 5 private.
- **Never logged:** slash commands, because some carry passwords; passwords
  and tokens of any kind; and characters in offline trust (托管), which run
  outside a session.

## Dashboard service (`ops/player-dashboard/src/`)

| Module | Role |
| --- | --- |
| `collect.rs` | **Follow:** a long-running SSH `journalctl -f` in export format, parsed record by record (text and binary fields). The cursor is saved after each record, and the follow reconnects after 5 s growing to 120 s. **Poll:** one `sqlite3 -readonly` query per `--poll-secs`. It sends a `VALUES` list of the held (account, name, revision, 日志 sequence), so the host parses only changed saves and returns only new entries. Every 5 minutes a full read also forgets deleted characters. |
| `activity.rs` | Session lines → events → sessions, days, peaks, concurrency, account rows. |
| `act.rs` | `[act]` lines → `Presence` / `Chat`. |
| `logbook.rs` | 日志 entries → the game's own text, what a player is doing (`Doing`), rates and tallies. |
| `store.rs` | The local SQLite history (below). |
| `report.rs` | The FlatBuffers `Report` (identifier `XPDR`) and `PlayerDetail` (identifier `XPDP`). |
| `web.rs` | axum routes, the follow and poll loops, and the live WebSocket. A report is pushed after each change (0.5 s debounce) and every 30 s. |

### Local history (`history.sqlite3`)

| Table | Holds | Kept |
| --- | --- | --- |
| `events` | Session lines, unique per (source, time, kind, character, account, detail) | For good |
| `cursors` | The journald cursor per source | — |
| `character_state` | Each character's latest save, its revision and 日志 sequence | Replaced each poll; a full poll removes deleted characters |
| `log_entries` | Every 日志 entry seen, unique per (account, character, seq, time) | For good, beyond the save's 1,000 |
| `state_points` | Saves where level, experience, gold or position changed | For good |
| `presence` | `[act] presence` lines | 30 days |

**Chat is never stored.** The service keeps the newest 500 chat lines in
memory (`act::ChatBuffer`) to show them live, and they are gone when it
restarts. No table holds chat; an old `chat` table is dropped when the history
file is opened.

### What a player is doing

`logbook::activity` takes the first rule that matches:

1. dead: a 死亡 entry in the last 3 minutes, or a dead presence;
2. vending (摆摊);
3. 挂机: the latest assistant start has no later stop;
4. the commands of the last minute, checked in this order: fighting, 强化 or
   crafting, shop or trade, NPC and quests, chatting, moving;
5. the newest 日志 entry of the last 3 minutes: kill, quest, shop or trade,
   强化;
6. a position change in the last 2 minutes: moving;
7. idle.

## Boundaries and guarantees

- **Read-only toward the game host.** `sqlite3 -readonly` and `journalctl`
  only. No column holding a password or token is ever selected.
- **No JSON serving.** `/api/report`, `/api/refresh`, `/api/player/…` and
  `/api/live` answer `application/x-flatbuffers` or binary WebSocket frames.
  The page's build fails on `.json` files or JSON parsing
  (`web/scripts/no-json-gate.mjs`). Reading the save's JSON column on the
  host is reading versioned durable storage, and only the 日志 at schema
  version 1 is read.
- **Private network only.** The data names accounts, characters and private
  messages. Bind the service to a private address (for example a tailnet IP),
  never a public one. The WebSocket refuses a page whose `Origin` is not the
  `Host` it was sent to. Every HTTP response carries a CSP, `nosniff` and
  `no-referrer`.
- **Chat is shown, not kept.** The dashboard holds chat in memory only. The
  server's `[act] chat` lines also pass through the game host's system log
  (journald), which keeps lines until its own size or age limit. Keep that
  limit in mind, or keep chat out of the persistent journal; see
  [`ops/player-dashboard/TASKS.md`](../../ops/player-dashboard/TASKS.md).
- **Failure is visible.** A failed poll or a dropped follow shows on the page
  (live badge, error alert, staleness warning) and in the service log. It
  never blocks the game server.

## Where to edit

| If you want to change… | Start here |
| --- | --- |
| What the server logs for operators, or how often | `server/crates/server/src/activity_log.rs` (call sites: `ws/session_handler.rs`, `ws.rs`, the `C2sMsg::Chat` arm of `session.rs`) |
| Which server lines the dashboard follows | `REMOTE_GREP` and `RULES` in `ops/player-dashboard/src/activity.rs`, `act.rs` |
| Which save fields are read | `poll_sql` in `ops/player-dashboard/src/collect.rs` |
| The "doing" rules, rates and tallies | `ops/player-dashboard/src/logbook.rs` |
| What the page receives | `schema/ops/player_dashboard.fbs`, then `report.rs`. Regenerate the TypeScript bindings and fixtures (README) |
| What the page shows | `ops/player-dashboard/web/src/` (`LiveTab.tsx`, `PlayerDrawer.tsx`, `Dashboard.tsx`) |
