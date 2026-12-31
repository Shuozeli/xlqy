# Codelab: the player dashboard and the operator log

About 45 minutes. You will:

1. build and test the dashboard;
2. watch a real game server write its operator lines;
3. read a save the way the dashboard does, on your own machine;
4. add a new kind of operator line, end to end;
5. change a "what is this player doing" rule, test first.

You need the repository, a Rust toolchain, Node 20+ with pnpm, and `sqlite3`.
No game host, no art and no private files are needed. Background:
[docs/architecture/operations.md](../../docs/architecture/operations.md).

## 1. Build and test

```bash
cd ops/player-dashboard
cargo test --release                     # sessions, poll and 日志 SQL, journal export, 日志, report, HTTP, WebSocket
cd web && pnpm install && pnpm run check # types, tests, build, no-JSON gate
```

All tests pass. Two of them tie the Rust and TypeScript sides together:

- `tests/ts_bindings.rs` regenerates the TypeScript bindings and fails when
  `web/src/generated/` is stale;
- `sample_fixtures_are_current` encodes the report and detail that the
  page's tests decode (`web/src/fixtures/*.bin`).

## 2. Watch the server write operator lines

The production E2E harness starts the real server binary. Two variables pass
its log through:

```bash
cd server
XLQY_E2E_SERVER_STDOUT=1 XLQY_E2E_RUST_LOG=info \
  cargo test --release -p xlqy3-server --features test-world-harness \
  --test production_e2e chat_team -- --nocapture --test-threads=1 2>&1 | grep '\[act\]'
```

You get one presence line per character that entered the world:

```text
… [act] "世聊甲" presence map="杭州城" x=8142 y=7777 level=60 life=1370/1370 mana=2360/2360 dead=0 cmds=""
```

`server/crates/server/src/activity_log.rs` writes them from the session's
1 s heartbeat (`ws/session_handler.rs`). The test sends world chat, and the
log shows none of it: chat is never logged, not even in `cmds`.

## 3. Read a save the way the dashboard does

The dashboard runs its remote commands as `<--ssh prefix> '<command>'`. With
the prefix `sh -c`, they run on your own machine instead. Make a tiny save
with one character, and beside it the event log with one 日志 entry, using the
table from the server's source:

```bash
D=$(mktemp -d)
sqlite3 "$D/save.sqlite3" "
CREATE TABLE characters (account TEXT NOT NULL, name TEXT NOT NULL, data TEXT NOT NULL,
  revision INTEGER NOT NULL, deleted INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (account, name));
CREATE TABLE accounts (account TEXT PRIMARY KEY);
INSERT INTO accounts VALUES ('demo');
INSERT INTO characters VALUES ('demo', '甲侠客', '{\"saved_at_unix_ms\":1765000000000,\"player\":{\"level\":12,
  \"map\":\"杭州城\",\"x\":100,\"y\":200,\"gold\":50}}', 1, 0);"

cd ops/player-dashboard
L="$D/save.event_log.sqlite3"
sed -n '/^const SCHEMA_SQL/,/^";/p' ../../server/crates/server/src/player_log/store.rs | sed '1d;$d' | sqlite3 "$L"
KILL="INSERT INTO player_event_log (character_name, seq, at_ms, cat, kind, subject, quantity)"
sqlite3 "$L" "$KILL VALUES ('甲侠客', 1, 1765000000000, 1, 1, '小妖', 120)"
```

Poll it twice. `--ssh "sh -c"` runs the commands locally, and `--save-owner ""`
reads the files as you: on the game host the read switches to the server's
account with `setpriv` (see the README).

```bash
cargo build --release
B=target/release/xlqy-player-dashboard
$B --db "$D/history.sqlite3" poll --ssh "sh -c" --save "$D/save.sqlite3" --save-owner "" --full
#   1 characters changed, 0 removed
#   1 new 日志 entries
$B --db "$D/history.sqlite3" poll --ssh "sh -c" --save "$D/save.sqlite3" --save-owner ""
#   0 characters changed, 0 removed
#   0 new 日志 entries
sqlite3 "$D/history.sqlite3" "SELECT character, kind, subject, quantity FROM log_entries"
#   甲侠客|Kill|小妖|120
```

The second poll found nothing because it sent the save revision (1) and the
place in the log (sequence 1 and its time) it already held. Then:

- add an entry with `sqlite3 "$L" "$KILL VALUES ('甲侠客', 2, 1765000001000, 1, 1, '小妖', 130)"`
  and poll again. Only the new entry arrives;
- give an entry the kind 250, which no server writes: it is stored as
  `未知记录 250`;
- move the log away and poll: the command ends with an error, which on the
  page is the 采集出错 alert;
- run `$B --db "$D/history.sqlite3" report --out "$D/report.bin"` to write
  the FlatBuffers report the page would receive.

`poll_sql` in `src/collect.rs` builds the query, and `src/collect/tests.rs`
runs the same query on a save-shaped SQLite file. The 日志 is read by
`src/event_log.rs`.

## 4. Add a kind of operator line

As an example, log each player trade as
`[act] "<name>" trade with="<partner>" gold=<n>`. Work through the layers in
order, testing each one before the next.

1. **Server.** Add a `trade_line` builder and a `trade` function that logs it
   to `activity_log.rs`. Quote free text with `{:?}` as the presence line
   does. If the call sits in one of the large async handlers, keep the
   function out of line (`#[inline(never)]`) so the handler's state machine
   does not grow. Call it where the trade completes (`direct_trade.rs`), and
   add a unit test for the exact line.
2. **Parse.** Add a `parse_trade` next to `parse_presence` in `src/act.rs`
   (it can share `quoted` and `fields`), with tests in `src/act/tests.rs`.
   Copy a real line from step 2's output.
3. **Store.** Add a table to `SCHEMA` in `src/store.rs` (`CREATE TABLE IF NOT
   EXISTS`, so old history files upgrade on open), an `add_trade`, a query,
   and a test in `src/store/tests.rs`. Give `apply_record` in
   `src/collect.rs` a branch for it.
4. **Schema and report.** Add a table to `schema/ops/player_dashboard.fbs`
   (append fields; never renumber), encode it in `src/report.rs`, then
   regenerate:

   ```bash
   UPDATE_TS_BINDINGS=1 cargo test --release --test ts_bindings
   UPDATE_FIXTURES=1 cargo test --release sample_fixtures
   ```

5. **Page.** Decode it in `web/src/report.ts`, show it (`LiveTab.tsx` or
   `PlayerDrawer.tsx`), and assert on the fixture in `web/src/*.test.ts*`.
6. **Check** with `cargo test --release` and `pnpm run check`, and repeat
   step 2 with a test that trades.

The host-side filter `REMOTE_GREP` already passes every `[act] ` line, so
the live follow needs no change.

## 5. Change a "doing" rule, test first

Say a player whose 挂机 assistant runs but who talked to an NPC in the last
minute should show 做任务 rather than 挂机. In `src/logbook/tests.rs`, add a
test that builds an `AssistantStarted` entry 5 minutes old and a `Recent` with
`TalkToNpc`, and expects `Doing::Questing` (today it gets `Doing::Auto`). Run
`cargo test --release logbook` to watch it fail, then change `activity`
(`src/logbook.rs`) until the new test passes and the others still do.
`a_dead_presence_and_a_running_assistant_win_over_commands` states that an
attack does not override 挂机; keep it passing. The order and its reasons are in
[docs/architecture/operations.md](../../docs/architecture/operations.md#what-a-player-is-doing).

## 6. Run the page against a dashboard

With a dashboard service running somewhere you can reach (see `README.md`,
"Use"):

```bash
cd ops/player-dashboard/web
DASHBOARD_API=http://<dashboard host>:9993 pnpm dev
```

Vite proxies `/api`, the live WebSocket included, so the page updates as the
service pushes reports. Bind both to a private address: the data names
players.

## Clean up

```bash
rm -rf "$D"
```
