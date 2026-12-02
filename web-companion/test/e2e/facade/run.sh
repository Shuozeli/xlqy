#!/usr/bin/env bash
# Facade-tier E2E (docs: android redesign §6.7 tier 1): the real web-facade
# WASM in Node against the real game server on a throwaway SQLite file, with
# accounts seeded as resume tokens only (no password is ever typed or known).
#
#   pnpm run wasm            # build src/generated/facade + nav (once)
#   pnpm run e2e:facade      # this script
#
# Environment (all optional):
#   XLQY_SERVER_BIN     server binary (default: ../server/target/release/server)
#   XLQY_E2E_PORT       game server port (default 17631)
#   XLQY_E2E_BIND       bind address (default: $TAILSCALE_IP, else 127.0.0.1)
#   XLQY_E2E_LATENCY_MS one-way added latency of the actor (default 75 = 150 ms RTT)
#   XLQY_E2E_FACADE     facade build dir (default src/generated/facade)
#   XLQY_E2E_SCRIPT     run this Node script against the same setup instead
#                       of the tests (measurements, the v1 baseline probe)
#   XLQY_E2E_KEEP=1     keep the work directory (storage, tokens, server log)
#
# The tests and XLQY_E2E_SCRIPT get XLQY_E2E_STORAGE_FILE, the run's own
# SQLite file in a temp directory that is deleted afterwards (with its WAL).
# Needs the sqlite3 command-line shell.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
web="$(cd "$here/../../.." && pwd)"
game="$(cd "$web/.." && pwd)"
server_bin="${XLQY_SERVER_BIN:-$game/server/target/release/server}"
port="${XLQY_E2E_PORT:-17631}"
bind="${XLQY_E2E_BIND:-${TAILSCALE_IP:-127.0.0.1}}"
work="$(mktemp -d "${TMPDIR:-/tmp}/xlqy-facade-e2e.XXXXXX")"
# The server creates the schema in this fresh file when it starts.
storage="$work/save.sqlite3"
server_pid=""

cleanup() {
  [[ -n "$server_pid" ]] && kill "$server_pid" 2>/dev/null || true
  wait 2>/dev/null || true
  if [[ "${XLQY_E2E_KEEP:-}" == 1 ]]; then
    echo "[e2e] kept $work"
  else
    rm -rf "$work"
  fi
}
trap cleanup EXIT

[[ -x "$server_bin" ]] || { echo "[e2e] no server binary at $server_bin" >&2; exit 2; }
[[ -f "${XLQY_E2E_FACADE:-$web/src/generated/facade}/xlqy_web_facade_bg.wasm" ]] || {
  echo "[e2e] build the facade first: pnpm run wasm" >&2
  exit 2
}
command -v sqlite3 >/dev/null || { echo "[e2e] needs the sqlite3 command-line shell" >&2; exit 2; }

(cd "$game/server/crates/server" && exec "$server_bin" \
  --ws-plain-bind "$bind:$port" \
  --data "$game/data" \
  --storage-url "sqlite:$storage" \
  --debug-simulation) >"$work/server.log" 2>&1 &
server_pid=$!
for _ in $(seq 1 100); do
  curl -s -o /dev/null "http://$bind:$port/" && break
  kill -0 "$server_pid" 2>/dev/null || { tail -20 "$work/server.log" >&2; exit 1; }
  sleep 0.2
done
curl -s -o /dev/null "http://$bind:$port/" || {
  echo "[e2e] the server did not come up" >&2
  tail -20 "$work/server.log" >&2
  exit 1
}

# Resume-token accounts, seeded once the server has created the schema: the
# password column holds a random value nobody knows, and only the SHA-256 of
# each token is stored (same table as server/crates/server/src/db/resume_tokens.rs).
: >"$work/tokens.txt"
chmod 600 "$work/tokens.txt"
seed=".bail on
.timeout 10000
BEGIN IMMEDIATE;
CREATE TABLE IF NOT EXISTS resume_tokens (
    account TEXT PRIMARY KEY NOT NULL,
    token_sha256 TEXT NOT NULL UNIQUE,
    expires_at_unix_ms INTEGER NOT NULL
);
"
for account in e2eactor e2eobs0 e2eobs1 e2eobs2 e2ereloc; do
  token="$(openssl rand -hex 32)"
  sha="$(printf %s "$token" | shasum -a 256 | cut -d' ' -f1)"
  seed+="INSERT INTO accounts (account, password, account_kind, member_remaining_seconds)
  VALUES ('$account', '$(openssl rand -hex 32)', 0, 0);
INSERT INTO resume_tokens (account, token_sha256, expires_at_unix_ms)
  VALUES ('$account', '$sha', (CAST(strftime('%s', 'now') AS INTEGER) + 3600) * 1000);
"
  echo "$account $token" >>"$work/tokens.txt"
done
seed+="COMMIT;"
sqlite3 "$storage" <<<"$seed" >/dev/null

export XLQY_E2E_WS="ws://$bind:$port/ws"
export XLQY_E2E_HTTP="http://$bind:$port"
export XLQY_E2E_TOKENS="$work/tokens.txt"
export XLQY_E2E_SCHEMA="$game/schema/protocol/wrapper.fbs"
# The relocation test rewrites one saved position in the throwaway storage.
export XLQY_E2E_STORAGE_FILE="$storage"
status=0
if [[ -n "${XLQY_E2E_SCRIPT:-}" ]]; then
  node "$XLQY_E2E_SCRIPT" || status=$?
else
  node --test --test-concurrency=1 "$here/facade_tier.test.mjs" || status=$?
fi
if [[ $status -ne 0 ]]; then
  echo "[e2e] server log tail:" >&2
  tail -30 "$work/server.log" >&2
fi
exit $status
