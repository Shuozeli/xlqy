# Player dashboard: pending tasks

Open work on the player monitoring dashboard and the server's operator log.
Design: [docs/design/player-monitoring.md](../../docs/design/player-monitoring.md).
Remove a line when it is done; add the PR to the design doc if it changes a
decision.

## Needs a decision

- [ ] **Chat in the game host's journal.** The dashboard keeps chat in memory
  only, but the server's `[act] chat` lines also pass through the host's
  persistent system journal, which keeps lines until its size limit. The
  choices are:
  - cap the journal's age on the host (`MaxRetentionSec`), which applies to
    all server logs;
  - send chat to the dashboard another way that never touches disk;
  - stop logging chat.
- [ ] **Telling players about chat monitoring.** Owner, 2026-12-09: not now.
- [ ] **Fixing flatc-rs upstream.** Its TypeScript reader follows one offset
  too many for `[string]` elements
  (`codegen/src/ts_table_gen/reader.rs` in Shuozeli/flatbuffers-rs). Fix it
  there with a TypeScript test, bump the pinned revision here, and drop the
  patch in `tests/ts_bindings.rs` (its
  `flatc_rs_still_needs_the_string_vector_patch` test fails once the fix
  lands).

## Coverage gaps

- [ ] **Characters in offline trust (托管)** play outside a session, so they
  write no presence or chat lines. Their 日志 still arrives through the save
  poll. A presence line from the trust loop would close the gap.
- [ ] **Session lines without a character name.** Refused logins carry only
  the account, and a resume line only links to a character when the enter
  line follows within 3 s.
- [ ] **One-off `ingest` skips `[act]` lines.** Only the live follow stores
  them, so a backfill of an older journal recovers sessions but not
  presence or chat.

## Product

- [ ] **A map view.** Plot online characters on the map image using the
  presence positions (source map units).
- [ ] **Per-player timelines across sources.** Merge 日志, chat and sessions
  into one ordered list in the drawer.
- [ ] **Search over all history.** The feed and chat panels search only the
  newest 200 lines; the drawer pages one character.
- [ ] **Alerts.** For example: a character online for more than 12 hours, gold
  jumps above a threshold, or many refused logins from one account.

## Engineering

- [ ] **Smaller page.** The JS bundle is about 950 KB (270 KB gzipped). Split
  out the charts, which only the 统计 tab and the drawer use.
- [ ] **Cheaper pushes.** Every push sends the whole `Report` (about 60 KB), and
  each open page encodes its own copy. Encode once per version and share it;
  consider a smaller live delta.
- [ ] **Browser E2E for the page.** It is covered by unit tests with the
  Rust-encoded fixtures and checked by hand in the Docker headless Chrome.
  Add the headless check as a script under `tools/e2e/`.
