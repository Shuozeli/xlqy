# Player activity dashboard

An operator page showing who plays and for how long. It is read-only toward
the game host: it never writes there and never reads password columns.

- **Rust service** (`src/`, axum): collects on a timer over SSH, keeps the
  history in its own SQLite file, and serves the page and its data.
- **Page** (`web/`, React + Vite + Mantine): tiles, charts and searchable
  tables.
- **Data:** one FlatBuffers `Report` (`schema/ops/player_dashboard.fbs`). The
  repository's no-JSON rule holds: the server never answers JSON, and the
  page's build fails on JSON files or JSON parsing.

## What the page shows

- **Tiles:** online now; active accounts today (and yesterday); active
  accounts over 7 days; new characters over 7 days; total accounts and
  characters in the save.
- **概览 tab:**
  - who is online, with map and time online;
  - daily active accounts and the peak at once each day;
  - daily play hours;
  - players at once over the last 48 hours.
- **账号 tab:** accounts of the last 7 days, searchable, with each
  character's level, profession and rebirth tier, plus play time over 24
  hours and 7 days, sessions, last seen and first seen.
- **会话 tab:** sessions of the last 48 hours, searchable, with maps visited
  and how each ended.
- **被拒绝的登录 tab:** refused logins by reason and day.

The page reloads its data every minute, and **立即刷新** asks the service to
collect now (at most once every 20 seconds).

## How the numbers are made

- **Server log.** The game server's journal lines at info level are fetched
  over SSH: enter, saved, left, taken over, resumed, refused, server start
  and stop. Each fetch resumes from the last journald cursor.
- **Save snapshot.** `sqlite3 -readonly -ascii` queries read each character's
  account, level, profession, rebirth tier, online time and last save, plus
  the account count.
- **Sessions.**
  - A session runs from entering the world to the line that ends the
    connection: saved, left, taken over, saving for a restart, or offline
    trust expired.
  - A server start ends open sessions at the old process's last line, so a
    crash undercounts instead of overcounting.
  - When an account enters with another character, the previous session
    ends.
  - Characters are linked to accounts from the snapshot, or from a resume
    line just before the character enters.
- **Days.** Days use `--tz-offset-minutes`, default 480 (UTC+8).

## Use

```sh
cd ops/player-dashboard/web && pnpm install && pnpm run build   # → web/dist
cd .. && cargo build --release

# first run: give where the live journal starts (UTC, with the suffix)
target/release/xlqy-player-dashboard --db history.sqlite3 serve \
  --bind 100.64.0.10:9993 --web-dir web/dist \
  --ssh "ssh -o BatchMode=yes game-host" --since "2026-01-01 00:00:00 UTC"

# optional: history from a previous host; a bounded backfill keeps the cursor
target/release/xlqy-player-dashboard --db history.sqlite3 ingest --source old-host \
  --ssh "ssh old-host" --since "2025-12-01 00:00:00 UTC" --until "2026-01-01 00:00:00 UTC"
```

- **Time zone of `--since` and `--until`.** `journalctl` reads them in the
  game host's time zone unless they end in `UTC`.
- **Binding.** `--bind` must be a private network address: the report lists
  account and character names.
- **Other commands.** `snapshot` copies the character list once. `report
  --out FILE` writes the current report.

## Develop and test

```sh
cargo test --release            # parsing, sessions, report, HTTP, bindings
cd web && pnpm run check        # types, tests, build, no-JSON gate
```

- **Generated TypeScript.** `web/src/generated/` is generated from the schema
  by flatc-rs, the same compiler the Rust side uses. After a schema change,
  run `UPDATE_TS_BINDINGS=1 cargo test --release --test ts_bindings`.
- **Sample report.** `web/src/fixtures/sample-report.bin` is a report the
  Rust tests encode; the page's tests decode it. Regenerate it with
  `UPDATE_FIXTURES=1 cargo test --release sample_report_fixture`.
- **Development server.** `pnpm dev` serves the page with `/api` proxied to
  `DASHBOARD_API` (default `http://127.0.0.1:9993`).
