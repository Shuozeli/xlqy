# Security Policy

## Reporting a Vulnerability

If you discover a security vulnerability in the game server, wire protocol, Electron desktop shell, Tauri launcher, or signed update pipeline (`dist/` / `launcher/`), please **do not** open a public issue with exploit details.

Instead, report it privately via GitHub Security Advisories on this repository so it can be investigated and patched before public disclosure.

## Security Boundaries

- **Game server (`server/`):** Binary FlatBuffers WebSocket frames capped at 256 KiB per frame/message, exact-match `Origin` allowlisting (`XLQY_WEB_ORIGINS`), Argon2id password hashing, per-address and per-account limits on wrong passwords (`login_guard.rs`; the address comes from the last `X-Forwarded-For` entry, so the server must only be reachable through the reverse proxy), and strict no-JSON-serving enforcement.
- **Desktop shell (`desktop/electron/`):** `contextIsolation: true`, `nodeIntegration: false`, `sandbox: true`, private `http://xlqy.local` protocol interception with path-traversal and symlink-escape protection.
- **Launcher & distribution (`launcher/`, `dist/`):** Compile-time pinned Ed25519 root public keys, signed keysets/channel pointers/manifests with monotonic sequence & expiry anti-rollback, and per-blob SHA-256 verification across untrusted mirrors.
