#!/usr/bin/env bash
# Facade-tier E2E (docs: android redesign §6.7 tier 1): the real web-facade
# WASM in Node against the real game server on a throwaway Redis, with
# accounts seeded as resume tokens only (no password is ever typed or known).
#
#   pnpm run wasm            # build src/generated/facade + nav (once)
#   pnpm run e2e:facade      # this script
#
# Environment (all optional):
#   XLQY_SERVER_BIN     server binary (default: ../server/target/release/server)
#   XLQY_E2E_PORT       game server port (default 17631)
#   XLQY_E2E_REDIS_PORT throwaway Redis port (default 6431)
#   XLQY_E2E_BIND       bind address (default: $TAILSCALE_IP, else 127.0.0.1)
#   XLQY_E2E_LATENCY_MS one-way added latency of the actor (default 75 = 150 ms RTT)
#   XLQY_E2E_FACADE     facade build dir (default src/generated/facade)
#   XLQY_E2E_SCRIPT     run this Node script against the same setup instead
#                       of the tests (measurements, the v1 baseline probe)
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
web="$(cd "$here/../../.." && pwd)"
game="$(cd "$web/.." && pwd)"
server_bin="${XLQY_SERVER_BIN:-$game/server/target/release/server}"
port="${XLQY_E2E_PORT:-17631}"
redis_port="${XLQY_E2E_REDIS_PORT:-6431}"
bind="${XLQY_E2E_BIND:-${TAILSCALE_IP:-127.0.0.1}}"
work="$(mktemp -d "${TMPDIR:-/tmp}/xlqy-facade-e2e.XXXXXX")"
redis_pid=""
server_pid=""

cleanup() {
  [[ -n "$server_pid" ]] && kill "$server_pid" 2>/dev/null || true
  [[ -n "$redis_pid" ]] && kill "$redis_pid" 2>/dev/null || true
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

redis-server --port "$redis_port" --bind 127.0.0.1 --save "" --appendonly no \
  --dir "$work" >"$work/redis.log" 2>&1 &
redis_pid=$!
for _ in $(seq 1 50); do
  redis-cli -p "$redis_port" ping >/dev/null 2>&1 && break
  sleep 0.1
done
redis-cli -p "$redis_port" ping >/dev/null

# Resume-token accounts: the password field is a random value nobody knows.
: >"$work/tokens.txt"
chmod 600 "$work/tokens.txt"
for account in e2eactor e2eobs0 e2eobs1 e2eobs2 e2ereloc; do
  token="$(openssl rand -hex 32)"
  sha="$(printf %s "$token" | shasum -a 256 | cut -d' ' -f1)"
  redis-cli -p "$redis_port" HSET "xlqy3:account:$account" password "$(openssl rand -hex 32)" \
    account_kind 0 member_remaining_seconds 0 >/dev/null
  redis-cli -p "$redis_port" SET "xlqy3:resume_token:$sha" "$account" EX 3600 >/dev/null
  redis-cli -p "$redis_port" SET "xlqy3:resume_account:$account" "$sha" EX 3600 >/dev/null
  echo "$account $token" >>"$work/tokens.txt"
done

(cd "$game/server/crates/server" && exec "$server_bin" \
  --ws-plain-bind "$bind:$port" \
  --data "$game/data" \
  --redis-url "redis://127.0.0.1:$redis_port/0#xlqy3" \
  --debug-simulation) >"$work/server.log" 2>&1 &
server_pid=$!
for _ in $(seq 1 100); do
  curl -s -o /dev/null "http://$bind:$port/" && break
  kill -0 "$server_pid" 2>/dev/null || { tail -20 "$work/server.log" >&2; exit 1; }
  sleep 0.2
done

export XLQY_E2E_WS="ws://$bind:$port/ws"
export XLQY_E2E_HTTP="http://$bind:$port"
export XLQY_E2E_TOKENS="$work/tokens.txt"
export XLQY_E2E_SCHEMA="$game/schema/protocol/wrapper.fbs"
# The relocation test rewrites one saved position in the throwaway Redis.
export XLQY_E2E_REDIS_PORT="$redis_port"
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
