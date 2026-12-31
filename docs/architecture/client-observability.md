# Client observability (error reports)

Players' machines report client errors to a self-hosted
[GlitchTip](https://glitchtip.com/) (Sentry-protocol compatible) project.
Reporting is **build configuration**: without a DSN nothing is initialised
and no request is made.

## Surfaces

| Surface | Code | How it reports |
| --- | --- | --- |
| Browser web client (Bevy WASM) | `client/web/observe/` (bundle inlined into `client/index.html`) | pinned `@sentry/browser`, `window.xlqyReport` bridge |
| Electron game window | same page; `desktop/electron/main.js` fills its metas | same bundle |
| Electron main process | `desktop/electron/crash_report.js` | hand-built Sentry event envelopes via `net.fetch` |
| Phone app (Godot + Rust) | `client/crates/godot-client/src/error_report/`, fed by `mobile/godot/scripts/ClientLog.gd` | hand-built Sentry event envelopes, on a thread of its own |
| Web companion | `web-companion/src/platform/error_reports*.ts` | pinned `@sentry/browser`, lazily loaded chunk, same bridge |

All of them send straight to the DSN host's envelope endpoint,
`https://<dsn host>/api/<project>/envelope/?sentry_key=…&sentry_version=7`
(the SDK default; the store endpoint is never used). There is no tunnel: the
DSN host is the Cloudflare-proxied GlitchTip hostname, whose edge forwards
only `/api/<project>/envelope/` and `/api/<project>/store/`.

## What is captured

- JS errors and unhandled rejections (SDK global handlers), including startup
  loading-bar failures (`loading.js` → `xlqyReport.loadingFailed(stage, …)`,
  once per page; winit's control-flow exception is ignored).
- Rust panics in the WASM client: `client/src/runtime/crash_report` installs a
  panic hook after Bevy's (`CrashReportPlugin`, the last plugin of
  `engine_plugins::configure`); it formats `panicked at file:line:col:`, the
  message and a backtrace when one was captured, and calls
  `xlqyReport.panic(text)`. The bridge raises a fatal `RustPanic` error whose
  JS stack carries the wasm frames; panics mentioning WebGL/wgpu/adapter are
  tagged `gpu=yes`.
- WebGL/GPU: a WebGL2 probe before the client starts and `webglcontextlost`
  on `#game`; on desktop also GPU process crashes (`child-process-gone`).
- Asset/pack downloads that failed after their retries (not plain 404s):
  breadcrumb each, events for the 1st, 10th, 100th and 1000th failure with the
  first failing URL.
- WebSocket: every open/close (code, clean) is a breadcrumb (the bridge
  observes the page's `WebSocket` constructor); one event when a reconnect
  has failed for more than 3 minutes since the first unclean close.
- Electron: main-process uncaught exceptions / rejections, renderer crashes
  (not `clean-exit`/`killed`), page hangs longer than 10 s, failed page
  loads, an unexpected game-server exit, startup failure and every step of the
  graphics and page recovery (`kind: graphics` / `page` / `picture`, [desktop-graphics-recovery.md](../desktop-graphics-recovery.md)).
  Every report of the shell names the computer's graphics cards, the one that
  draws the game, the way to draw and the minutes since the start.
- Phone (`tags.kind`): errors of the engine and `push_error` (`engine`),
  script errors where the engine tells them (`script`), Rust panics (`panic`,
  written to a file by the hook and sent at the next start), and a run that
  ended while the game was on the screen, with Android's reason
  (`memory`, `crash`, `hang`, `cut`; `ApplicationExitInfo`, Android 11 on).
  **The release engine of Godot reports no runtime errors of scripts**: the
  phone E2E suites run on the debug engine and fail on every one of them.
- Breadcrumbs: the last 100 console lines (page) and the last 100 shell log
  lines (Electron main). The phone sends no log: up to 100 notes of its own
  (`error_report::Topic`: connection, loading, scene, memory, error).

Limits: at most 30 events per page load and 20 per Electron process. Errors
only: no performance tracing, sessions, replay, profiling, feedback or client
reports (GlitchTip supports none of the first four anyway). Release and
environment tags are set on every event.

Phone: at most 5 reports for each run and 10 for each day, the same error once
for each run and three times for each day, 64 KB each. Without a connection up
to 5 wait in the app's private folder; each gets one more try at the next start.

### Every field of a phone report

| Field | Holds |
| --- | --- |
| `event_id`, `timestamp`, `platform`, `level`, `logger` | a random number, the time, fixed words |
| `release`, `environment`, `tags.logic` | version and logic number of the run it happened in |
| `tags.kind`, `tags.process` | the kinds above, `phone` |
| `message.formatted` | place in the source and the words of the error, at most 2,000 characters; quoted values and everything that is not ASCII replaced by `…` |
| `extra.minutes_running`, `.free_memory_mb`, `.memory_mb` | numbers |
| `extra.minutes_until_the_end`, `.memory_at_the_end_mb` | only for a run that was cut, numbers |
| `user.id` | the random number of this installation, nothing else in `user` |
| `contexts.os`, `contexts.device.model` | `Android`, its version, the model's name |
| `breadcrumbs` | time, topic and words of the last 100 notes, treated like the error, at most 200 characters each |
| envelope header | `event_id`, the receiver's own address and public key, `sdk` |

## Privacy

- `sendDefaultPii: false`; `beforeSend` / `beforeBreadcrumb`
  (`client/web/observe/src/policy.js`) remove user info, IPs, cookies and all
  headers but the user agent, drop every URL query string and fragment
  (`account`, `password`, `char`, `ws-url`, …), redact secret `key=value`
  pairs (password, token, resume/remembered-login tokens, cookie, …) and
  secret object fields, and drop chat console lines entirely.
- Identity: an anonymous random per-device id (`localStorage["xlqy.device-id"]`;
  Electron main: `<userData>/error-report-id`) as `user.id`,
  nothing else.
- Phone (`error_report/scrub.rs`): account, password, tokens, server and other
  web and IP addresses, values of secret keys, names of the character, of
  friends, team, guild and everybody in sight or in the chat, home folders and
  the names of files in the phone's storage are taken out; then every quoted
  value and all that is not ASCII. What stays possible: a Latin name that an
  error of the program puts in without quotes and that the phone does not know
  as one. The random number of the installation is the only identity.
- Opt-out: 系统设置 「发送错误报告」 (`SystemOption::ErrorReports`, option index
  25, default on). The client calls `xlqyReport.setEnabled` on every change,
  so it applies at once; the page also reads `opt.25=0` from
  `localStorage["xlqy.options"]` at load. The page prints
  `[observe] error reports on|off`; the Electron shell applies that line and
  remembers it in `<userData>/error-reports-off`. The companion has the same
  switch on its 人物 tab (`localStorage["xlqy.error-reports"]`).

## Configuration

| Variable | Used by | Meaning |
| --- | --- | --- |
| `XLQY_SENTRY_DSN` | `build_web_client.sh` → `web_deploy_tree.py finish`, `desktop/electron/package.js`, the phone's Rust library (`option_env!`), companion `vite.config.ts` (also `VITE_XLQY_SENTRY_DSN`) | GlitchTip project DSN; empty = off |
| `XLQY_SENTRY_ENVIRONMENT` | same | `production` (default), `staging` or `dev` |
| `XLQY_SENTRY_RELEASE` | same (optional) | default `xlqy@<desktop/electron version>+<git short sha>` |

The web build writes them into the page's `xlqy-sentry-dsn` /
`-environment` / `-release` metas; the Electron package bakes them into
`build_defaults.js` and the shell fills the metas of the page it serves;
the companion and the phone's library inline them at build time (the phone
takes its release from `xlqy-update.cfg`). Never commit a DSN.

## CSP and CORS

- The companion's CSP (`web-companion/scripts/csp.mjs`) adds the DSN origin
  to `connect-src` only when a DSN is configured. The Bevy page has no CSP
  (its `_headers` sets none), so nothing changes there.
- The SDK's request is a CORS *simple* request (POST, `text/plain` body, no
  custom headers): there is no preflight, and the event is delivered even if
  the response lacks CORS headers. For the SDK to read the response (rate
  limits) the ingest must answer `Access-Control-Allow-Origin` for the play
  page, the m (companion) page and `http://xlqy.local` (Electron). Check
  with `curl -si -X POST -H 'Origin: http://xlqy.local' -H 'Content-Type:
  text/plain;charset=UTF-8' --data-binary @envelope 'https://<dsn
  host>/api/<project>/envelope/?sentry_key=<key>&sentry_version=7' | grep -i
  access-control`. If GlitchTip does not send it, add it at the Cloudflare
  edge (response header rule on `/api/*/envelope/`, origin echoed only for
  those three origins, plus `Access-Control-Expose-Headers:
  x-sentry-rate-limits, retry-after`).

## Tests

- `node --test client/web/observe/test/*.test.mjs` (policy, scrubbing,
  throttles, bridge; the built bundle makes no request without a DSN)
- `node --test client/web/loading.test.mjs`
- `cd desktop/electron && pnpm test` (`crash_report.test.js`, `page_hooks.test.js`)
- `uv run --with pytest pytest tools/web_assets/test_web_deploy_tree.py`
- Rust: `client/src/runtime/crash_report/tests.rs`, `client/crates/core/tests/system.rs`
- phone: `error_report/tests.rs`; on a device `mobile/test/e2e/35_error_reports.e2e.test.ts`
- companion: `test/error_reports.test.ts`
- local E2E: `tools/observe/fake_ingest.py` (test-only fake GlitchTip envelope endpoint) on the
  Tailscale IP, the trunk page served by serve-lib with a DSN pointing at it, a
  JS error and `window.xlqy_test_panic(msg)` (only on `?debug-simulation=1`
  pages) in the CDP Chrome; the sink must receive scrubbed events, and none
  with an empty DSN or with 发送错误报告 off.
