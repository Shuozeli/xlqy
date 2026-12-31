# Desktop Shell (`desktop/electron/`)

The desktop build of **XLQY** packages the Bevy/WASM graphical client (`client/`) inside an Electron shell (`desktop/electron/`) together with the authoritative Rust server binary (`server/`).

## Modes

- **Online (default):** Connects to the configured WebSocket server (`XLQY_SERVER_URL`, or baked into the bundle at package time via `--default-server-url`; defaults to `wss://game.example.com/ws`).
- **Offline / Solo (`--offline` or `XLQY_MODE=offline`):** Spawns the bundled local `server` binary on loopback (`127.0.0.1`) with `--desktop-local --strict-accounts`, storing saves in a private SQLite database under Electron's `userData` directory.

The shell serves client HTML/WASM and local assets over a custom `http://xlqy.local` protocol handler — no local HTTP port is exposed for static files.

## Packaging

```bash
# 1. Build a path-remapped release server binary
sh desktop/electron/build_release_server.sh /tmp/xlqy-release-target

# 2. Build the Bevy WASM client
(cd client && trunk build --release --dist dist-desktop)

# 3. Package all-in-one (local dev) or --app-only (launcher layout)
cd desktop/electron
pnpm install
node package.js \
  --server /tmp/xlqy-release-target/server/release/server \
  --client ../../client/dist-desktop \
  --out ./out
```

`--app-only` needs the app icon, which is not in the repository
([tools/app_icon](../tools/app_icon/README.md)); without it the packaging stops.

Set `XLQY_SERVER_URL` (or pass `--default-server-url wss://game.your-domain.com/ws`) to bake your online server URL into the packaged app.

## Tests

```bash
cd desktop/electron
node --test *.test.js
```

See [docs/architecture/desktop-and-distribution.md](../docs/architecture/desktop-and-distribution.md) for the full desktop and launcher architecture.
