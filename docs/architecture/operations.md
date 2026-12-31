# Operations: Player Monitoring (`ops/player-dashboard/`, server `activity_log.rs`)

An operator watches, live, who plays, where each character is and what it is
doing, keeps the history of every character, and works through the bug
reports players send from inside the game. Chat is never logged.
Three pieces do this:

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
        Save["save.sqlite3<br/>characters (revision, JSON save)"]
        Server -->|"tracing, info"| Journal
        Server -->|"write-behind snapshots"| Save
        EventLog["save.event_log.sqlite3<br/>every character's 日志"]
        Server -->|"batches, every 50 ms"| EventLog
        Feedback["feedback.sqlite3<br/>players' bug reports"]
        Server -->|"one row per report"| Feedback
    end

    subgraph OpsHost["Private operator host"]
        Service["xlqy-player-dashboard<br/>(collect, store, report, web)"]
        History["history.sqlite3<br/>events, character_state, log_entries,<br/>log_positions, state_points, presence, feedback_triage"]
        Service --> History
    end

    Page["Dashboard page<br/>(React + Mantine)"]

    Journal -->|"ssh: journalctl -f -o export --grep<br/>(live, cursor-resumed)"| Service
    Save -->|"ssh: sqlite3 -readonly -ascii<br/>(every 10 s, changed saves only)"| Service
    EventLog -->|"ssh: sqlite3 -readonly, text as hex<br/>(every 10 s, new entries only)"| Service
    Feedback -->|"ssh: sqlite3 -readonly, text as hex<br/>(every 10 s, held in memory only)"| Service
    Service -->|"WebSocket /api/live<br/>binary FlatBuffers Report"| Page
    Page -->|"GET /api/player/&lt;account&gt;/&lt;name&gt;<br/>FlatBuffers PlayerDetail"| Service
    Page <-->|"GET and POST /api/feedback<br/>FlatBuffers FeedbackList, SetFeedback"| Service
```

## Sources

| Source | What it gives | How it is read | Latency |
| --- | --- | --- | --- |
| Session lines of the server log (`ws.rs`, `ws/session_handler.rs`, `session.rs`) | Enter, saved, left, taken over, restart save, offline trust expired, resumed, refused, server start and stop | `journalctl -f -o export --grep=…`, resumed from the journald cursor | About a second |
| `[act] presence` lines (`activity_log.rs`) | Map, position, level, life, mana, dead, the client commands since the last line | The same follow | 5 s while active, 60 s idle |
| The save (`characters` table) | Level, profession, rebirth tier, map, position, gold, experience, vending, guild | `sqlite3 -readonly -ascii` with the held revisions | `--poll-secs`, default 10 s |
| `<save name>.event_log.sqlite3` beside the save (`player_log/store.rs`, table `player_event_log`) | Every character's 日志 | `sqlite3 -readonly -ascii` with the last entry held of each character, text columns as hex | Right after the save, default 10 s |
| `feedback.sqlite3` beside the save ([feedback.md](../feedback.md)) | Each bug report: time, account, character, level, map, position, text, the client's details | `sqlite3 -readonly -ascii` with the newest id held, text columns as hex | `--poll-secs`, default 10 s |

The 日志 is the game's own per-character event log
(`server/crates/shared/src/player_log/`). It holds kills,
pickups, items gained and lost, shop buys and sells, trades, 强化, quests,
level-ups, deaths, gold changes and 挂机 start and stop, and no chat. The game
keeps the newest 1,000 entries per character and writes new ones within 50 ms.
The server snapshots a character after most actions, so the save is close to
live too.

## The operator log contract

`server/crates/server/src/activity_log.rs` writes these lines at `info`. They
only watch: nothing in the game reads or changes because of them.

```text
[act] "<character>" presence map="<map>" x=<n> y=<n> level=<n> life=<n>/<max> mana=<n>/<max> dead=0|1 cmds="<Name>:<n>,…" [end=1]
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
  log-page and login frames are not counted, and neither is `Chat`.
- **Never logged:**
  - chat: not its text, not its recipient, and not even that a player
    chatted (owner, 2026-12-09);
  - passwords and tokens of any kind;
  - characters in offline trust (托管), which run outside a session.

## Dashboard service (`ops/player-dashboard/src/`)

| Module | Role |
| --- | --- |
| `collect.rs` | **Follow:** a long-running SSH `journalctl -f` in export format, parsed record by record (text and binary fields). The cursor is saved after each record, and the follow reconnects after 5 s growing to 120 s. **Poll:** one `sqlite3 -readonly` query per `--poll-secs`, run as the server's account (`--save-owner`) with a 5 s lock wait. It sends a `VALUES` list of the held (account, name, revision), so the host parses only changed saves. Every 5 minutes a full read also forgets deleted characters. |
| `event_log.rs` | The 日志, right after each poll: a `VALUES` list of (name, sequence, time) of the last entry held, joined to the log by its primary key, 500 names and 5,000 entries at a time. Asks for the characters seen in 15 minutes, every 5 minutes for all. Names the server's numeric kinds and categories (`KINDS`, `CATEGORIES`), checks the table's columns, finds the account of a name. |
| `feedback.rs` | The players' feedback: the read (a loop of its own, so a hanging save poll does not stop it), the newest 500 in memory (`Inbox`), the states. A missing or empty file means no reports yet. |
| `activity.rs` | Session lines → events → sessions, days, peaks, concurrency, account rows. |
| `act.rs` | `[act] presence` lines → `Presence`; any other `[act]` kind is ignored. |
| `logbook.rs` | 日志 entries → the game's own text, what a player is doing (`Doing`), rates and tallies. |
| `store.rs` | The local SQLite history (below). |
| `report.rs` | The FlatBuffers `Report` (identifier `XPDR`) and `PlayerDetail` (identifier `XPDP`), the `FeedbackList` (`XPDF`) and the decoding of a `SetFeedback` (`XPDT`). |
| `web.rs` | axum routes, the follow and poll loops, and the live WebSocket. A report is pushed after each change (0.5 s debounce) and every 30 s. A report carries only the feedback's version, count of 新 and read status; an open 反馈 tab fetches `GET /api/feedback` when the version changes. `POST /api/feedback` stores one state and note and answers the list. |

### Local history (`history.sqlite3`)

| Table | Holds | Kept |
| --- | --- | --- |
| `events` | Session lines, unique per (source, time, kind, character, account, detail) | For good |
| `cursors` | The journald cursor per source | — |
| `character_state` | Each character's latest save and its revision | Replaced each poll; a full poll removes deleted characters |
| `log_entries` | Every 日志 entry seen, unique per (account, character, seq, time) | For good, beyond the game's 1,000 |
| `log_positions` | The last entry copied under each character name: sequence and time | — |
| `state_points` | Saves where level, experience, gold or position changed | For good |
| `presence` | `[act] presence` lines | 30 days |
| `feedback_triage` | Per (source, id) of a feedback: the report's time, the operator's state and note, when they changed. The source is always `game` today | For good |

No table holds a feedback's text, account or character, and none holds chat.
A `chat` table left by an earlier version is dropped when the history file is
opened.

### What a player is doing

`logbook::activity` takes the first rule that matches:

1. dead: a 死亡 entry in the last 3 minutes, or a dead presence;
2. vending (摆摊);
3. 挂机: the latest assistant start has no later stop;
4. the commands of the last minute, checked in this order: fighting, 强化 or
   crafting, shop or trade, NPC and quests, moving;
5. the newest 日志 entry of the last 3 minutes: kill, quest, shop or trade,
   强化;
6. a position change in the last 2 minutes: moving;
7. idle.

## Boundaries and guarantees

- **Read-only toward the game host.** `sqlite3 -readonly`, `test` and
  `journalctl` only. The feedback states are written to the dashboard's own
  file. No column holding a password or token is ever selected.
- **The save, the 日志 and the feedback are read as the server's account**
  (`setpriv --reuid xlqy`). The server closes the save after 10 s without a write, so its `-wal` and `-shm` files are deleted
  and recreated. A root reader that recreates them
  owns them for a moment, and a server write in that moment fails with
  "unable to open database file" (seen in production on 2026-12-09, fixed
  by reading as `xlqy`).
- **The 日志 read makes no file.** The server has that file open only while
  somebody plays, so its `-wal` and `-shm` come and go as well. The read opens
  it with `readonly_shm=1` while there is a `-wal`, else with `immutable=1`.
- **No JSON serving.** `/api/report`, `/api/refresh`, `/api/player/…`,
  `/api/feedback` and `/api/live` answer `application/x-flatbuffers` or binary
  WebSocket frames.
  The page's build fails on `.json` files or JSON parsing
  (`web/scripts/no-json-gate.mjs`). Reading the save's JSON column on the
  host is reading versioned durable storage.
- **Private network only.** The data names accounts, characters and their
  positions. Bind the service to a private address (for example a tailnet IP),
  never a public one. The WebSocket refuses a page whose `Origin` is not the
  `Host` it was sent to, and `POST /api/feedback` also refuses a request
  without one. Every HTTP response carries a CSP, `nosniff` and
  `no-referrer`.
- **Feedback stays on the game host.** The dashboard holds it in memory only
  and shows it as plain text. No log line or error quotes a player's words.
- **No chat anywhere.** The server writes no chat line, not even a count. The
  dashboard ignores any chat line an older server build might write, and
  stores and shows no chat.
- **Failure is visible.** A failed poll or a dropped follow shows on the page
  (live badge, error alert, staleness warning) and in the service log. It
  never blocks the game server.

## Alerts (`ops/alert-relay/`)

A second, independent program on the operator host. It follows the same
journal over its own SSH connection, reduces it to numbers, and pushes them as
OpenTelemetry metrics to a collector on the private network; the monitoring
stack behind it raises the alerts. The game host never contacts the chat
service and holds no token of it. Numbers are withdrawn, not repeated, when the
host or the server is gone. Metrics, rules and deployment are in
[`ops/alert-relay/README.md`](../../ops/alert-relay/README.md).

## Where to edit

| If you want to change… | Start here |
| --- | --- |
| What the server logs for operators, or how often | `server/crates/server/src/activity_log.rs` (call sites: `ws/session_handler.rs`, `ws.rs`) |
| Which server lines the dashboard follows | `REMOTE_GREP` and `RULES` in `ops/player-dashboard/src/activity.rs`, `act.rs` |
| Which save fields are read | `poll_sql` in `ops/player-dashboard/src/collect.rs` |
| How the 日志 is read, and the names of its kinds | `ops/player-dashboard/src/event_log.rs`, `logbook::text` |
| How feedback is read, held and triaged | `ops/player-dashboard/src/feedback.rs`, `web/src/FeedbackTab.tsx`, `web/src/feedback.ts` |
| The "doing" rules, rates and tallies | `ops/player-dashboard/src/logbook.rs` |
| What the page receives | `schema/ops/player_dashboard.fbs`, then `report.rs`. Regenerate the TypeScript bindings and fixtures (README) |
| Which numbers and log reasons raise alerts, and the rules | `ops/alert-relay/src/line.rs`, `reason.rs`, `state.rs`, `alerting/prometheus-rules.yaml` |
| What the page shows | `ops/player-dashboard/web/src/` (`LiveTab.tsx`, `FeedbackTab.tsx`, `PlayerDrawer.tsx`, `Dashboard.tsx`) |
