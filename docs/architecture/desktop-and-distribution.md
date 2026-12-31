# Desktop, Launcher & Distribution Architecture

To give players a zero-config native experience on **macOS (Apple Silicon)** and **Windows (x64)** without paid CDN infrastructure, XLQY combines three components: an Electron desktop app shell, a Tauri 2 auto-updating launcher, and a cryptographically signed static distribution pipeline.

## End-to-End Packaging & Update Flow

```mermaid
flowchart LR
    subgraph Build["Release Build Pipeline"]
        ServerBin["server binary<br/>(path-remapped release)"]
        ClientWasm["client/ trunk dist<br/>(Bevy WASM)"]
        ElectronPkg["desktop/electron/package.js<br/>--app-only"]
        DistCLI["xlqy-dist (dist/)<br/>chunk -> blob -> sign -> assemble"]
    end

    subgraph Hosting["Static Distribution"]
        Primary["Primary CDN<br/>(e.g. Cloudflare Pages Free,<br/><= 25 MiB blobs, < 20k files)"]
        Backup["Optional Backup Mirror<br/>(per-blob fallback only)"]
        OfflineZip["Optional Offline Full Bundle<br/>(Setup + signed blobs zip)"]
    end

    subgraph PlayerBox["Player Machine"]
        Launcher["Tauri 2 Launcher<br/>(pinned Ed25519 root pubkeys)"]
        Install["<install>/app + <install>/content"]
        Game["Electron App (XLQY)<br/>http://xlqy.local"]
    end

    ServerBin --> ElectronPkg
    ClientWasm --> ElectronPkg
    ElectronPkg --> DistCLI
    DistCLI --> Primary
    DistCLI --> Backup
    DistCLI --> OfflineZip

    Primary -->|"1. Verify keys.xsg -> channel -> manifest<br/>2. Fetch missing blobs only"| Launcher
    Backup -.->|"Fallback after primary fails"| Launcher
    OfflineZip -.->|"Zero-network first install"| Launcher
    Launcher -->|"Atomic journaled install"| Install
    Launcher -->|"Spawns with --xlqy-content"| Game
```

## 1. Electron Desktop Shell (`desktop/electron/`)

- **Origin isolation (`main.js`, `content.js`)**: Intercepts `http://xlqy.local` via Electron's `protocol.handle` to serve the bundled `client/` WASM files and the external `content/{data,assets}` directory — no loopback HTTP server is needed for static files.
- **Direct content reads (`preload.js`, `content_bridge.js`)**: With local content the page reads package files through `window.xlqyDesktop.readContent(path)` / `readContentBatch(paths)` (contextBridge; `contextIsolation` and the sandbox stay on, no Node API is exposed). The main process answers over IPC only for the game page's main frame and only plain `/`-separated paths inside `content/assets` (no traversal, symlink escape, JSON or files over 64 MiB). The page gets `asset-source=local|remote` with `desktop-shell=electron`; in remote-asset mode no handler is registered and the page fetches through the `/assets/` route. `asset-store=off` only turns the page's IndexedDB copy off.
- **Pages of the website (`guide_page.js`)**: The game window never opens a second window and never leaves the game. The only addresses that go out are a page below `https://xlqy.koevol.com/guide/` and the registration page `https://xlqy.koevol.com/account/`: the shell hands them to the system's browser. The check is on the parsed address (scheme, host, port, path), so an address from the server or from chat cannot get out.
- **Install-time packs (`launcher/.../xsf`, `launcher/.../xsb`)**: After verifying a version the launcher converts actor sheets to XSF sprite packs and copies the small startup images (skill icons, skill effect frame sets, `ui/<area>` pieces) byte for byte into XSB packs (`content/assets/xsb/`). The client reads a listed file from its pack (one read per family) and anything else as its own file. Beside the packs of each kind lies a list with the size, time and SHA-256 of every file (`sums.txt`, `launcher/.../packs`). Every start compares names, sizes and times; every byte is hashed after an update, after a game that did not end properly or could not read a pack (the shell leaves a word in `.inuse-<slot>`), and by 验证并修复. Missing or damaged packs are made again, with progress in the window.
- **Dual Play Modes (`mode.js`, `server_child.js`)**:
  - **Online (default)**: Connects directly to the configured online server (`wss://<host>/ws`, customizable via `XLQY_SERVER_URL` or baked in at package time via `package.js --default-server-url`).
  - **Offline (`--offline` / `XLQY_MODE=offline`)**: Spawns the bundled `bin/server` child process on `127.0.0.1` with `--desktop-local --strict-accounts`, storing saves in Electron's `userData` SQLite database and waiting for clean flush on quit.
- **Launcher Layout (`package.js --app-only`)**: Splits the output into `app/` (`XLQY.app` or `XLQY/`) and `content/` (`data/` + `assets/`) so game code updates do not re-package or re-download unchanged content blobs.

## 2. Signed Distribution Pipeline (`dist/`, `schema/dist/dist.fbs`)

`xlqy-dist` (`dist/crates/xlqy-dist-core`) turns built `app/` and `content/` trees into a static, verifiable CDN site compatible with free static hosts (every file `<= 25 MiB`, total file count well under `20,000`):

- **Content-Addressed Packing (`pack.rs`, `chunk.rs`, `blob.rs`, `prior.rs`)**:
  - Large files are chunked; small files are packed into deterministic blobs using the previous manifest (`--previous`) to maximize blob reuse across releases so updates download only changed bytes.
- **Cryptographic Trust Chain (`keys.rs`, `envelope.rs`, `trust.rs`)**:
  - **Root keys** (Ed25519, stored offline outside git — `keys.rs` refuses secret keys inside a git work tree and enforces `0600` permissions) sign `v1/keys.xsg` (the active release keyset).
  - **Release keys** sign `v1/channels/<channel>.xsg` (channel pointers with monotonic `seq`, `issued_unix`, `expires_unix`, `base_urls`, and optional `backup_base_urls`) and per-platform product manifests (`game` and `launcher`).
  - Every envelope is a signed FlatBuffers payload (`schema/dist/dist.fbs`).
- **Two-Step Atomic CDN Deploy (`dist/deploy/xlqy_pages_deploy.py`)**:
  1. Upload new blobs & manifests while keeping the currently live channel pointers (`content/`).
  2. Verify every new blob over HTTPS, then upload the flipped channel pointers (`flip/`). Players never observe a pointer referencing a missing blob.

## 3. Tauri 2 Launcher & Setup (`launcher/`)

`launcher/crates/xlqy-launcher-core` (shared core + headless CLI `xlqy-launcher-cli` + verifier `xlqy-launcher-verify`) and `launcher/crates/xlqy-launcher` (Tauri 2 GUI):

- **Single-Binary Setup + Launcher (`setup.rs`, `cli_setup.rs`)**: Running the launcher from outside the install directory enters **Setup mode** (installs itself to the user directory without admin privileges, creates shortcuts, checks WebView2 on Windows, and hands off to install the game).
- **Root-Pinned Verification (`build.rs`, `roots.rs`, `remote.rs`)**: Root public keys (`XLQY_LAUNCHER_ROOT_KEYS`) and `LAUNCHER_BUILD_SEQ` are baked in at compile time. Checks `keys.xsg` → channel pointer (rejecting replay/rollback/expiry via `TrustState`) → manifest → per-blob SHA-256.
- **Tiered Mirrors (`mirrors.rs`)**: Tries primary mirrors first for every file. On host-level failure, cools down the failing primary and falls back per-blob to `backup_base_urls` without letting a slow mirror take over the entire install.
- **Atomic Journaled Installs & Self-Update (`install.rs`, `journal.rs`, `materialize.rs`, `selfupdate.rs`, `recovery.rs`)**: Downloads are resumable; files are verified into staging before atomic swap, and interrupted updates recover cleanly on next launch.
- **Offline Full Bundles (`offline.rs`, `launcher/release/make-offline-bundle.sh`)**: Packages Setup + all signed files for a release into a single archive so players can install offline and still receive tiny differential updates afterward.
- **Diagnostics (`diagnostics.rs`)**: Built-in log viewer/copy tool that automatically redacts local home directories, tokens, and auth headers before players share logs.

## Related Design Docs
- [Installer & Launcher Design](../installer-launcher-design.md)
- [Offline Bundle Specification](../offline-bundle.md)
- [Self-Hosting & Deployment Guide](../deployment.md)
