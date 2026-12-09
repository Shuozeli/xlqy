# Self-Hosting & Deployment Guide

All production hostnames, domains, server IPs, and secret paths are kept out of this repository. Every deployment and build script reads configuration from environment variables and automatically sources `${XLQY_OPS_ENV:-~/.config/xlqy-ops/deploy.env}` when present.

## 1. Configure Your Operator Environment

Copy [`ops/deploy.env.example`](../ops/deploy.env.example) to a private path outside git:

```bash
mkdir -p ~/.config/xlqy-ops
chmod 700 ~/.config/xlqy-ops
cp ops/deploy.env.example ~/.config/xlqy-ops/deploy.env
chmod 600 ~/.config/xlqy-ops/deploy.env
```

Edit `~/.config/xlqy-ops/deploy.env` with your own domains, build/deploy hosts, and optional backup mirror or community group ID.

## 2. Online Game Server (`server/deploy/online/`)

The dedicated server runs as a single Rust binary (`server`) backed by one SQLite file behind a TLS-terminating reverse proxy such as Caddy. `xlqy-server.service` sets `XLQY_STORAGE_URL=sqlite:/var/lib/xlqy/save.sqlite3`; the server refuses to start without a storage URL and creates the schema itself.

1. Customize `server/deploy/online/server.env` (or point `XLQY_ONLINE_SERVER_ENV` to a private copy) with your `XLQY_BIND` address and exact-match `XLQY_WEB_ORIGINS` allowlist.
2. Customize `server/deploy/online/Caddyfile` (or point `XLQY_ONLINE_CADDYFILE` to a private copy) with your game domain.
3. Deploy via `server/deploy/online/deploy-online.sh`:

```bash
server/deploy/online/deploy-online.sh \
  --build-host user@build-host \
  --target game-host \
  --domain game.example.com \
  --setup   # first-time host setup only
```

Use `--force` to restart when players are connected; `activate.sh` backs up `/var/lib/xlqy/save.sqlite3` before switching `/opt/xlqy/current` and rolls back automatically if the health check fails.

The unit file is installed only with `--setup`. A unit installed before the storage rename still sets `XLQY_REDIS_URL`, which the server accepts only as a temporary deprecated alias; deploy once with `--setup` to install the unit with `XLQY_STORAGE_URL`.

## 3. Web Graphical Client (`tools/web_assets/`)

The full Bevy/WASM client supports on-demand asset loading packed into <= 25 MiB blobs suitable for static hosts such as Cloudflare Pages Free:

```bash
# Build & pack into a local directory
tools/web_assets/build_web_client.sh \
  --out /tmp/xlqy-web-out \
  --ws-url wss://game.example.com/ws \
  --server-http-base https://game.example.com

# Deploy to static hosting (reads credentials on the deploy host)
tools/web_assets/deploy_web_client.sh \
  --tree /tmp/xlqy-web-out \
  --domain play.example.com \
  --zone example.com
```

See [docs/web-on-demand-assets.md](web-on-demand-assets.md) for packing details, content-hashed indexes, and WASM splitting.

Optional fallback origin (docs/web-on-demand-assets.md §3.7): set `XLQY_WEB_MIRROR_BASES`,
`XLQY_WEB_FALLBACK_ENTRY`, `XLQY_WEB_MIRROR_TARGET` and `XLQY_WEB_MIRROR_BASE` in `deploy.env`
(see `ops/deploy.env.example`) and add the `/web/` route of `server/deploy/online/Caddyfile` to the
mirror host; `deploy_web_client.sh` then publishes the same tree there (`sync_web_mirror.sh`) before
the Pages upload, and the page falls back to it after CDN failures (`--no-mirror` skips it).

## 4. Web Companion (`web-companion/`)

Build the lightweight mobile/browser companion pointing at your WebSocket server:

```bash
cd web-companion
pnpm install
VITE_XLQY_WS_URL=wss://game.example.com/ws pnpm run build
```

Deploy `web-companion/dist/` to any static host with the response headers in `web-companion/public/_headers` and add its origin to `XLQY_WEB_ORIGINS` on the game server.

## 5. Desktop App, Launcher & Distribution CDN (`desktop/electron/`, `launcher/`, `dist/`)

1. **Generate Ed25519 keys outside git** (enforced by `xlqy-dist`):
   ```bash
   (cd dist && cargo build --release)
   dist/target/release/xlqy-dist keygen ~/.config/xlqy-release/root-ed25519.key
   dist/target/release/xlqy-dist keygen ~/.config/xlqy-release/release-ed25519.key
   ```
2. **Build the Tauri 2 launcher** with your root public key embedded:
   - macOS arm64: `launcher/release/build-release.sh <build_seq> <out-dir>`
   - Windows x64: `launcher/release/build-release-windows.ps1 -BuildSeq <n> -RootPub <root.pub> -Src <repo> -Out <out-dir>`
   - Compile-time env vars `XLQY_DEFAULT_BASE_URL` and optional `XLQY_DEFAULT_BACKUP_BASE_URL` bake your CDN and fallback mirror into the launcher binary.
3. **Package the Electron game app** with `node desktop/electron/package.js --app-only ...` (set `XLQY_SERVER_URL` to bake your online server URL).
   - Build `--client` with `cd client && trunk build --release --dist <dir>` so `client/Trunk.toml`'s `public_url = "/xlqy-bevy-native/"` is used (matching Electron's `CLIENT_ROUTE`). **Never** pass the `--public-url /` `.trunk` directory created by `tools/web_assets/build_web_client.sh` — Electron serves client assets only under `/xlqy-bevy-native/`, and `package.js` will reject mismatched `index.html` files.
   - Smoke-test the packaged app locally (confirming zero 404s and Bevy WASM startup past the loading bar) before building or publishing distribution manifests.
4. **Build, sign, assemble, and verify the distribution tree** with `xlqy-dist` (`build` → `sign` → `keyset` → `channel` → `assemble` → `verify`), then deploy via `dist/deploy/deploy-pages.sh`.
5. **Optional offline full bundles:** run `launcher/release/make-offline-bundle.sh` to generate single-file archives combining the Setup launcher and all signed blobs for offline installation.

## 6. Client Error Reports (GlitchTip / Sentry protocol)

Optional. Put these in `~/.config/xlqy-ops/deploy.env` (never in git) before
building the web client, the companion or the desktop package:

```bash
XLQY_SENTRY_DSN=https://<public key>@<glitchtip host>/<project id>   # empty: reporting off, no requests
XLQY_SENTRY_ENVIRONMENT=production                                     # or staging / dev
# XLQY_SENTRY_RELEASE=...   # default xlqy@<desktop version>+<git short sha>
```

Clients post straight to `https://<glitchtip host>/api/<project id>/envelope/`
(no tunnel, no game-server or Caddy route). The ingest must answer CORS for
the play page, the companion page and `http://xlqy.local`. Details, captured
data and privacy rules: [architecture/client-observability.md](architecture/client-observability.md).

## 7. Player Monitoring Dashboard (`ops/player-dashboard/`)

Optional. A read-only operator page of who plays, where they are, what they
are doing and what they say, with every character's history. It runs on a
separate private host and reads the game host over SSH: the journal
(followed live) and the save (`sqlite3 -readonly`, every 10 s). It needs no
change to the game host beyond an SSH key that can run `journalctl` and
`sqlite3`.

```bash
cd ops/player-dashboard/web && pnpm install && pnpm run build
cd .. && cargo build --release
target/release/xlqy-player-dashboard --db history.sqlite3 serve \
  --bind <private address>:9993 --web-dir web/dist --since "2026-01-01 00:00:00 UTC" \
  --ssh "ssh -o BatchMode=yes -o ControlMaster=auto -o ControlPath=%d/.ssh/dash-%C -o ControlPersist=10m game-host"
```

- **Private network only.** The page lists account names, character names,
  positions and chat, private messages included. Bind it to a private
  address, never a public one. The service shows chat live and keeps it in
  memory only; it never writes chat to disk. The game server's chat lines
  also pass through the game host's system journal: set that journal's
  retention to suit your policy.
- **Run it as a service** (for example a systemd user unit with
  `Restart=always`). It reconnects to the game host by itself.
- **The game server's `[act]` lines** (live position and chat) need a server
  that has `activity_log.rs`. Older servers still give sessions and the
  save's 日志.

Usage and options: [`ops/player-dashboard/README.md`](../ops/player-dashboard/README.md).
Architecture and privacy: [architecture/operations.md](architecture/operations.md).

## 8. Static Website (`site/`)

Copy `site/site.toml` to `~/.config/xlqy-ops/site.toml` (or set `XLQY_SITE_CONFIG`), fill in your domains and version metadata, then build and deploy:

```bash
uv run python site/build.py
sh site/deploy/deploy-site.sh --domain xlqy.example.com --zone example.com
```
