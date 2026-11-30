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
  loads, an unexpected game-server exit and startup failure.
- Breadcrumbs: the last 100 console lines (page) and the last 100 shell log
  lines (Electron main).

Limits: at most 30 events per page load and 20 per Electron process. Errors
only: no performance tracing, sessions, replay, profiling, feedback or client
reports (GlitchTip supports none of the first four anyway). Release and
environment tags are set on every event.

## Privacy

- `sendDefaultPii: false`; `beforeSend` / `beforeBreadcrumb`
  (`client/web/observe/src/policy.js`) remove user info, IPs, cookies and all
  headers but the user agent, drop every URL query string and fragment
  (`account`, `password`, `char`, `ws-url`, …), redact secret `key=value`
  pairs (password, token, resume/remembered-login tokens, cookie, …) and
  secret object fields, and drop chat console lines entirely.
- Identity: an anonymous random per-device id (`localStorage["xlqy.device-id"]`;
  Electron main: `<userData>/error-report-id`) as `user.id`, plus the tag
  `character` = first 8 bytes of `blake3::derive_key("xlqy client error report
  character v1", <character name>)` (support can derive it from a name a
  player reports; the name itself is never sent).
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
| `XLQY_SENTRY_DSN` | `build_web_client.sh` → `web_deploy_tree.py finish`, `desktop/electron/package.js`, companion `vite.config.ts` (also `VITE_XLQY_SENTRY_DSN`) | GlitchTip project DSN; empty = off |
| `XLQY_SENTRY_ENVIRONMENT` | same | `production` (default), `staging` or `dev` |
| `XLQY_SENTRY_RELEASE` | same (optional) | default `xlqy@<desktop/electron version>+<git short sha>` |

The web build writes them into the page's `xlqy-sentry-dsn` /
`-environment` / `-release` metas; the Electron package bakes them into
`build_defaults.js` and the shell fills the metas of the page it serves;
the companion inlines them at build time. Never commit a DSN.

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
- companion: `test/error_reports.test.ts`
- local E2E: `tools/observe/fake_ingest.py` (test-only fake GlitchTip envelope endpoint) on the
  Tailscale IP, the trunk page served by serve-lib with a DSN pointing at it, a
  JS error and `window.xlqy_test_panic(msg)` (only on `?debug-simulation=1`
  pages) in the CDP Chrome; the sink must receive scrubbed events, and none
  with an empty DSN or with 发送错误报告 off.
