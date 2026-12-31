# Headless Chrome for browser E2E

Every browser E2E suite (the `client/test/*-pwright.*` scripts, the Node
`*-browser-e2e.mjs` harnesses, the server `*_pwright_e2e` / `*_browser_e2e`
tests, and the `web-companion/scripts` smokes) drives one headless Chromium in
Docker over the Chrome DevTools Protocol (CDP). Nothing opens a window on the
developer's desktop, and every run uses the same pinned browser image.

## Use

```bash
tools/e2e/headless-chrome.sh start      # build the image if needed, run, wait until ready
tools/e2e/headless-chrome.sh status     # ready: Chrome/<version> ws://127.0.0.1:9223/devtools/browser/…
```

The suites call `start` and `status` themselves, so in practice you only need
Docker running. They connect to `http://127.0.0.1:9223` unless `XLQY_CDP_URL`
says otherwise:

```bash
export XLQY_CDP_URL=$(tools/e2e/headless-chrome.sh endpoint)   # tests that require it explicitly
```

When you are done:

```bash
tools/e2e/headless-chrome.sh close-pages   # close every tab; only when no suite is running
tools/e2e/headless-chrome.sh stop          # remove the container
```

`restart` recreates the container. `rebuild` rebuilds the image and then
restarts. The image tag is a hash of `tools/e2e/headless-chrome/`, so editing
the Dockerfile or the entrypoint rebuilds the image automatically on the next
`start`.

## What runs

- **Image:** `tools/e2e/headless-chrome/Dockerfile`. It is Debian trixie-slim,
  pinned by digest, plus Debian's `chromium`, Mesa's EGL/GLES drivers, Noto
  CJK fonts and `socat`.
  Debian's build is used because Google ships no Linux arm64 Chrome, and the
  image has to run natively on Apple-silicon Docker as well as on x86_64.
- **Browser:** `--headless=new`, with a 1280×800 window (the page viewport is
  1280×713). It uses the same timer and renderer throttling switches as a
  desktop E2E profile, so `requestAnimationFrame` and background timers keep
  running.
- **WebGL:** there is no GPU in the container (Docker Desktop's VM exposes
  none). WebGL2 runs in software on Mesa llvmpipe, through ANGLE on a
  surfaceless EGL display (`ANGLE (Mesa, llvmpipe …, OpenGL ES 3.2)`).
  Chromium's bundled SwiftShader is the fallback
  (`XLQY_E2E_CHROME_RENDERER=swiftshader`). WebGPU is unavailable, and the
  client falls back to WebGL2.
- **Time zone and language:** the browser uses the host's time zone and
  `en-US`, the same as a desktop browser on the host.

## Security

DevTools grants full control of the browser. The container publishes it on the
host's `127.0.0.1` only (`--publish 127.0.0.1:9223:9223`). Never publish it on
`0.0.0.0`, a LAN address or a tailnet address.

Inside the container, Chromium listens on its own loopback (it ignores
`--remote-debugging-address` for other addresses), and `socat` forwards the
container interface to it with `TCP_NODELAY` on both legs.

Chromium runs with `--no-sandbox`. Docker's default seccomp profile denies the
user namespaces that the Chromium sandbox needs, so the container is the
isolation boundary. Use this browser only for the project's own pages.

## Network

The browser reaches pages by the same URLs the host uses. Docker Desktop
forwards container traffic and DNS through the host, which includes Tailscale
addresses and MagicDNS names. Serve test pages and throwaway servers on a host
address, as the suites already do.

`localhost` and `127.0.0.1` inside the container mean the container itself. A
service that listens only on the host's loopback is reachable as
`host.docker.internal` on Docker Desktop.

File uploads and downloads in the suites stay inside the page: uploads build a
`File` through `DataTransfer`, and downloads are caught on the anchor. No
host paths are handed to the browser.

## Performance

Measured on an Apple-silicon Mac (10 cores; Docker VM with 10 CPUs and 8 GB),
with the title scene and the starter E2E (`client/test/starter-pwright.py`,
all six characters):

| Setup | Title scene | Starter E2E, one run | Six runs, one per character |
|---|---|---|---|
| SwiftShader, plain `socat` (first version) | 38 fps (24 under host load) | 542 s | |
| llvmpipe, `socat nodelay` (current) | 48 fps, ~8 cores while a game tab is open | 346 s | 372 s |
| the same, two lanes (`browser_lanes.py -j 2`) | | | 254 s wall |
| desktop Chrome with a GPU, one tab at a time | 60 fps | 234 s | |

The host was not idle during these runs (load 5–14 from other work), so
expect ±10%.

What made the difference:

- **llvmpipe instead of SwiftShader:** about 25% more frames on the same CPUs.
  Rasterizing is the bottleneck: the GPU process runs ten llvmpipe threads at
  about 75% each, while the game's WASM thread uses less than one core.
- **`TCP_NODELAY` in the forwarder:** without it, Nagle's algorithm and delayed
  ACKs held back every burst of small DevTools frames by about 40 ms.
  Attaching to a game tab (`Runtime.enable`) dropped from 45 ms to 8 ms, and a
  whole `pwright` command from 67 ms to 27 ms (desktop Chrome: 9 ms). The
  suites issue a few hundred commands per character.
- **Parallel lanes:** see below.

What did not help:

- **A device scale below 1:** `XLQY_E2E_CHROME_SCALE=0.75` reaches 60 fps, but
  the starter E2E ran no faster (66.9 s against 70.2 s per character, within
  noise). At 0.5 the player sprite never reported drawn. The default is 1,
  which is how players run.
- **Fewer llvmpipe threads, software compositing, lavapipe:** the first two
  made no measurable difference; lavapipe crashed the GPU process.

An idle browser uses no CPU. Close your tab when a run ends (`pwright close`;
most scripts already do). `close-pages` cleans up after scripts that don't.

## Parallel lanes

Every headless tab is visible and keeps rendering, unlike a background tab in a
desktop browser. A browser profile still runs one live game at a time: a
second game tab on the same origin never starts (`window.xlqy_render` stays
undefined). So suites run in parallel only in separate browsers.
`tools/e2e/browser_lanes.py` gives each lane its own container
(`xlqy-e2e-chrome-lane<n>`, loopback ports 9225, 9227, …), evidence directory
and Pwright directory. It never touches the default browser on 9223:

```bash
tools/e2e/browser_lanes.py -j 2 --out artifacts/lanes --jobs lanes.txt
```

`lanes.txt` holds one `label=command` per line, for example
`cash_shop=cargo test --release -p xlqy3-server --features test-world-harness --test cash_shop_pwright_e2e -- --ignored --test-threads=1`.
Each job gets `XLQY_CDP_URL`, `XLQY_BROWSER_OUTPUT` and
`XLQY_PWRIGHT_WORK_DIR` for its lane. Idle lanes take the next job, and the
lane containers are removed at the end (`--keep-lanes` keeps them).

Build the test binaries first; otherwise the lanes wait on cargo's build lock.

Two lanes is the right number on a 10-core Mac. Three lanes ran the three
starter characters in 106 s of wall time against about 195 s in one lane, but
one of them timed out waiting 45 s for its map under the CPU contention.

## Several Macs

`tools/e2e/browser_shards.py` runs the whole gate
(`tools/e2e/browser_jobs.txt`) on several Macs. With
`--jobs tools/e2e/browser_jobs_extended.txt` it runs the guild, trade, chat
and quest-line suites; the two-player social and chat-menu suites are in the gate. On three Mac minis the gate takes about 27 minutes.

```bash
export XLQY_SHARD_HOSTS="mac-a.example.com mac-b.example.com"
tools/e2e/browser_shards.py --tree <web tree> --release <target>/release --out artifacts/shards
```

It copies the checkout, the web tree, the test server and the test binaries to
every host, at the same absolute paths, so the hosts need the same home
directory. An idle host takes the longest job left. Every job gets its own
headless Chrome (the installed Google Chrome, with the GPU; no Docker and no
window) with an empty profile, on loopback port 9333.

Two runs on one Mac need their own ports: set `XLQY_SHARD_CDP_PORT` (Chrome,
9333) and `XLQY_SHARD_PAGE_PORT` (the web tree, 9585) for the second one. A
page port that already serves another folder is refused, with the command that
frees it.

- **A failed job** runs once more on another host. If it then passes, the
  summary still names it; treat it as a defect of the test or the game.
- **What was not run** stands at the end of the summary: the jobs of the other
  list, those that `--only` left out, and browser tests that are in no list. A
  new browser test belongs in `browser_jobs.txt`, or it is named there.
- **A host that drops out** gives its job back, and the run goes on.
- **Hosts need** `uv`, `node`, `pwright`, `serve-lib`, Chrome and Tailscale,
  and SSH login by key. The `*-browser-e2e.mjs` suites also need Playwright's
  Chromium (`pnpm exec playwright install chromium`). `browser_shard_host.sh check` reports what is missing.
- **Private inputs** (original data, the asset registry) go through
  `XLQY_SHARD_ALSO`, local paths separated by `:`.

Chrome on a Mac differs from the Linux one in two ways that broke suites:

- A synthetic key without a character (Escape, Shift, F1) also triggers the
  menu item "About Google Chrome". Its page hides the game, which then gets no
  frames. `GameBrowser.pw` closes it after each key press.
- Select-all is Cmd+A. Use `browser.on_mac()`.

A faster browser also exposed waits that only a slow login had covered. Wait
for the game's own interval, not for a typical run.

## Settings

| Variable | Default | Meaning |
|---|---|---|
| `XLQY_CDP_URL` | `http://127.0.0.1:9223` | Endpoint the suites use. When it names another browser, the launcher's `start` and `status` only check that endpoint, and it manages no container. |
| `XLQY_CDP_URL_SECOND` | none | A second Chrome for the second player of `couple-pwright.py`. A page behind another one draws no frames, so the suite needs it; the lanes give each job only one, and it is not in the job lists. |
| `XLQY_E2E_CHROME_PORT` | `9223` | Host loopback port. |
| `XLQY_E2E_CHROME_NAME` | `xlqy-e2e-chrome` | Container name. |
| `XLQY_E2E_CHROME_WINDOW` | `1280,800` | Window size `W,H`. |
| `XLQY_E2E_CHROME_MEMORY` | `8g` | Container memory limit. Under 4 GiB, the multi-tab suites (`world_zoom`, `movement_interrupts`) lost renderers to the kernel OOM killer when a tab navigated to a new login. One browser kept across all 16 browser suites peaked at about 7 GB, so 6 GiB lost a renderer partway through a full pass. Each parallel lane gets the same limit, so two lanes need about 16 GiB in the Docker VM, or a lower value. |
| `XLQY_E2E_CHROME_CPUS` | no limit | Container CPU limit (for example `4`) to keep the host responsive, at some frame rate. |
| `XLQY_E2E_CHROME_TZ` | host zone | Browser time zone. |
| `XLQY_E2E_CHROME_LANG` | `en-US` | Browser UI language. |
| `XLQY_E2E_CHROME_RENDERER` | `llvmpipe` | Software WebGL: `llvmpipe` or `swiftshader`. |
| `XLQY_E2E_CHROME_SCALE` | `1` | Device scale factor. Below 1 rasterizes fewer pixels for the same CSS layout; see Performance. |

## Troubleshooting

- **`the Docker engine is not running`:** start Docker Desktop (or the daemon),
  then check that `docker info` answers.
- **`DevTools did not become ready`:** the launcher prints the container log.
  `docker logs xlqy-e2e-chrome` shows it again.
- **A suite hangs on the first `open`:** another browser may hold port 9223.
  Run `lsof -nP -iTCP:9223 -sTCP:LISTEN`.
- **A suite was run against another browser:** check `XLQY_CDP_URL` in your
  environment.
- **A tab stops answering mid-suite:** this shows up as a `wait-until` that
  outlives its own timeout, a page-state dump that fails, or "failed to
  reattach tab", or a login stuck on 正在登录服务器. The container probably
  reached its memory limit and the kernel killed a renderer. Check
  `docker exec xlqy-e2e-chrome grep oom_kill /sys/fs/cgroup/memory.events`
  (the count since the container started). If it is above 0, raise
  `XLQY_E2E_CHROME_MEMORY`.
