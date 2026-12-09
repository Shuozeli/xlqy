# Player monitoring dashboard

An operator page that shows, live, who is playing, what each player is doing,
and the full history of every character. It is read-only toward the game
host: it never writes there and never reads password columns.

- **Rust service** (`src/`, axum): follows the server's journal live, reads
  the save every few seconds over SSH, keeps everything in its own SQLite
  file, and serves the page and its data.
- **Page** (`web/`, React + Vite + Mantine): live player cards, an activity
  feed, a history drawer for each character, charts and tables.
- **Data:** FlatBuffers only (`schema/ops/player_dashboard.fbs`): a `Report`
  for the page, pushed over a WebSocket as binary frames, and a
  `PlayerDetail` per character. The repository's no-JSON rule holds: the
  server never answers JSON, and the page's build fails on JSON files or
  JSON parsing.

| Document | What it covers |
| --- | --- |
| [Architecture](../../docs/architecture/operations.md) | Data flow, the server's `[act]` line contract, tables, the "doing" rules, privacy boundaries, where to edit |
| [Design](../../docs/design/player-monitoring.md) | Why the save poll, the journal follow and log lines (not an admin API); measured costs; privacy decisions |
| [Codelab](CODELAB.md) | Hands-on: tests, real `[act]` lines, a local save poll, adding a line kind, changing a rule |
| [Tasks](TASKS.md) | Pending decisions, coverage gaps and follow-ups |

## What the page shows

- **Tiles:** online now; active accounts today (and yesterday); active
  accounts over 7 days; new characters over 7 days; total accounts and
  characters in the save.
- **实时 tab:**
  - one card per online player: what they are doing (挂机, 打怪, 做任务,
    买卖, 强化装备, 摆摊, 走动, 死亡, 空闲) and for how long, the monsters
    they are fighting, their map and position (updated every few seconds),
    life and mana, the commands of the last minute, kills of the last 10
    minutes, experience and net gold of the last hour, and their latest 日志
    lines;
  - 实时动态: every player's 日志 as it happens, filterable by category and
    searchable.
- **No chat.** Chat is never logged, so the page has none.
- **统计 tab:** daily active accounts and the peak at once, daily play
  hours, and players at once over the last 48 hours.
- **玩家 tab:** accounts of the last 7 days, searchable.
- **上线记录 tab:** sessions of the last 48 hours: one row per stint from
  entering the world to leaving it, with the maps visited and how it ended.
- **被拒绝的登录 tab:** refused logins by reason and day.
- **Player drawer** (click any character name):
  - where the character is, gold, experience, guild, total time online;
  - 日志: every entry ever seen, newest first, by category, with older pages
    on demand;
  - the last 7 days: time online, kills by monster with experience, items
    gained, gold in and out, level and gold over time;
  - its sessions of the last 30 days.

The page holds a WebSocket to the service and redraws whenever the history
changes. It falls back to fetching every 30 seconds while the socket is
down. **立即刷新** reads the save now (at most once every 5 seconds).

## Where the numbers come from

- **Server journal, followed live.** `journalctl -f -o export`, filtered on
  the host with `--grep` to the lines the dashboard knows: enter, saved,
  left, taken over, resumed, refused, server start and stop, and the
  operator lines below. It resumes from the last journald cursor and
  reconnects after a growing pause.
- **The server's operator lines** (`server/crates/server/src/activity_log.rs`):
  - `[act] "<name>" presence map=.. x=.. y=.. level=.. life=a/b mana=a/b
    dead=0|1 cmds="Attack:4,Move:2"`: every 5 seconds while the character
    moves, fights or sends commands, every 60 seconds otherwise, and once
    more with `end=1` when the session ends. `cmds` counts the client
    commands since the previous line, never chat.
  - Presence lines are kept 30 days.
  - The server logs no chat, and the dashboard ignores any chat line an
    older server build might write.
- **The save, read every `--poll-secs` (default 10).** One `sqlite3
  -readonly -ascii` query sends the save revision and 日志 sequence the
  dashboard already holds of every character. The host parses only the
  characters whose save changed, and returns their state and only their
  new 日志 entries. Every 5 minutes a full read also notices deleted
  characters.
  - The read runs as the game server's account (`--save-owner`, default
    `xlqy`, through `setpriv`, so the SSH login is root). The server opens
    a new SQLite connection for each write, so the save's `-wal` and
    `-shm` files come and go; a reader running as root that recreates
    them leaves a moment where the server cannot open them, and that write
    fails. The reader also waits up to 5 s for a lock instead of failing.
  - The 日志 is the game's own per-character event log (kills, pickups,
    items, shop, trades, 强化, quests, level-ups, deaths, gold, 挂机). The
    save keeps its newest 1,000 entries; the dashboard keeps every entry
    it has seen.
  - It reads the 日志 only at schema version 1; any other version is
    reported as an error and none of its entries are copied.
  - The game saves a character after most actions, so the save is close to
    live.
- **Sessions.**
  - A session runs from entering the world to the line that ends the
    connection: saved, left, taken over, saving for a restart, or offline
    trust expired.
  - A server start ends open sessions at the old process's last line, so a
    crash undercounts instead of overcounting.
  - When an account enters with another character, the previous session
    ends.
  - Characters are linked to accounts from the save, or from a resume line
    just before the character enters.
- **What a player is doing**, in order: dead (a recent 死亡 entry or a dead
  presence), a vending stall, a running 挂机 assistant, the commands of the
  last minute (attack, then 强化 or crafting, shop or trade, NPC and quests,
  moving), the newest 日志 entry of the last 3 minutes (kill, quest,
  shop or trade, 强化), a position change in the last 2 minutes, idle.
- **Days.** Days use `--tz-offset-minutes`, default 480 (UTC+8).

## Use

```sh
cd ops/player-dashboard/web && pnpm install && pnpm run build   # → web/dist
cd .. && cargo build --release

# first run: give where the live journal starts (UTC, with the suffix)
target/release/xlqy-player-dashboard --db history.sqlite3 serve \
  --bind 100.64.0.10:9993 --web-dir web/dist --since "2026-01-01 00:00:00 UTC" \
  --ssh "ssh -o BatchMode=yes -o ControlMaster=auto -o ControlPath=%d/.ssh/dash-%C -o ControlPersist=10m game-host"

# optional: history from a previous host; a bounded backfill keeps the cursor
target/release/xlqy-player-dashboard --db history.sqlite3 ingest --source old-host \
  --ssh "ssh old-host" --since "2025-12-01 00:00:00 UTC" --until "2026-01-01 00:00:00 UTC"
```

- **SSH connection sharing.** Give `ControlMaster`/`ControlPersist` as above:
  the save is read every 10 seconds, and a shared connection makes each read
  one round trip instead of a new login.
- **Time zone of `--since` and `--until`.** `journalctl` reads them in the
  game host's time zone unless they end in `UTC`.
- **Binding.** `--bind` must be a private network address: the data names
  accounts and characters. The WebSocket also refuses pages of another
  origin.
- **Save options.** `--save` (default `/var/lib/xlqy/save.sqlite3`) and
  `--save-owner` (default `xlqy`; give `""` when the SSH login already is
  the server's account).
- **Other commands.** `poll [--full]` reads the save once. `report --out
  FILE` writes the current report.

## Develop and test

```sh
cargo test --release            # sessions, save poll SQL, journal export, 日志, report, HTTP, WebSocket, bindings
cd web && pnpm run check        # types, tests, build, no-JSON gate
```

- **Save poll SQL.** `src/collect/tests.rs` runs the real query on an
  SQLite file shaped like the save, through a fake remote that prints rows
  the way `sqlite3 -ascii` does.
- **Generated TypeScript.** `web/src/generated/` is generated from the schema
  by flatc-rs, the same compiler the Rust side uses. After a schema change,
  run `UPDATE_TS_BINDINGS=1 cargo test --release --test ts_bindings`.
- **Sample bodies.** `web/src/fixtures/sample-report.bin` and
  `sample-detail.bin` are encoded by the Rust tests and decoded by the
  page's tests. Regenerate them with
  `UPDATE_FIXTURES=1 cargo test --release sample_fixtures`.
- **Development server.** `pnpm dev` serves the page with `/api` proxied to
  `DASHBOARD_API` (default `http://127.0.0.1:9993`), the live socket included.
