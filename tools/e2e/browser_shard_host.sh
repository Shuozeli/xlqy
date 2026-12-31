#!/bin/bash
# One browser job on a shard host (a Mac); called over SSH by
# tools/e2e/browser_shards.py, which sets the XLQY_SHARD_* variables.
#
#   browser_shard_host.sh check             tools, page server and web tree are ready
#   browser_shard_host.sh run LABEL BINARY [FILTER]
#                                           run one test binary with a fresh Chrome
#   browser_shard_host.sh stop              end what an interrupted job left
#
# Chrome runs headless and opens no window. DevTools listens on 127.0.0.1 only.
set -u

state="$HOME/.xlqy-shard"
mkdir -p "$state/bin"
export PATH="$state/bin:/opt/homebrew/bin:/usr/local/bin:$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
chrome="${XLQY_SHARD_CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
cdp_port="${XLQY_SHARD_CDP_PORT:-9333}"
page_port="${XLQY_SHARD_PAGE_PORT:-9585}"
cdp="http://127.0.0.1:$cdp_port"
# Two runs on one Mac keep apart by their DevTools port.
profile="$state/chrome-$cdp_port"
test_pid="$state/test-$cdp_port.pid"
checkout=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)

die() { echo "shard host: $*" >&2; exit 70; }

tailnet() {
  if command -v tailscale >/dev/null 2>&1; then tailscale "$@"
  else /Applications/Tailscale.app/Contents/MacOS/Tailscale "$@"; fi
}

# The profile path names our Chrome; nothing else is ever stopped.
stop_chrome() {
  pkill -f -- "--user-data-dir=$profile" 2>/dev/null
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    pgrep -f -- "--user-data-dir=$profile" >/dev/null || break
    sleep 0.3
  done
  rm -rf "$profile"
}

stop() {
  if [ -f "$test_pid" ]; then
    pkill -P "$(cat "$test_pid")" 2>/dev/null
    kill "$(cat "$test_pid")" 2>/dev/null
    rm -f "$test_pid"
  fi
  stop_chrome
}

start_chrome() {
  stop_chrome
  "$chrome" --headless=new --remote-debugging-address=127.0.0.1 \
    --remote-debugging-port="$cdp_port" --user-data-dir="$profile" \
    --window-size=1280,800 --lang=en-US --mute-audio --no-first-run \
    --no-default-browser-check --disable-background-timer-throttling \
    --disable-renderer-backgrounding --disable-backgrounding-occluded-windows \
    about:blank >"$state/chrome.log" 2>&1 &
  for _ in $(seq 60); do
    curl -sf --max-time 2 "$cdp/json/version" >/dev/null && return
    sleep 0.25
  done
  die "Chrome did not answer on $cdp"
}

address() {
  ip=$(tailnet ip -4 2>/dev/null | head -1)
  name=$(tailnet status --json 2>/dev/null | sed -n 's/^ *"DNSName": *"\(.*\)\.",*$/\1/p' | head -1)
  [ -n "$ip" ] && [ -n "$name" ] || die "no address for the page (is Tailscale up?)"
  page="http://$name:$page_port"
}

# The served page must be the tree under test, not an older registration.
check() {
  for tool in uv node pwright serve-lib curl; do
    command -v "$tool" >/dev/null 2>&1 || die "$tool is not installed"
  done
  node --version >/dev/null 2>&1 || die "node does not start"
  [ -x "$chrome" ] || die "no Chrome at $chrome"
  address
  if ! serve-lib list >/dev/null 2>&1; then
    nohup serve-lib daemon run >"$state/serve.log" 2>&1 &
    sleep 2
  fi
  # Somebody may be reading the other tree right now: never take it away.
  served=$(serve-lib list | awk -F'\t' -v port="$page_port" '$1 == "/" && $4 == port { print $2 }')
  if [ -n "$served" ] && [ "$served" != "$XLQY_SHARD_TREE" ]; then
    die "port $page_port serves $served; set XLQY_SHARD_PAGE_PORT to a free port, or: serve-lib deregister --route / --bind $ip --port $page_port"
  fi
  [ -n "$served" ] ||
    serve-lib register "$XLQY_SHARD_TREE" --route / --bind "$ip" --port "$page_port" >/dev/null ||
    die "serve-lib did not take the web tree"
  curl -sf --max-time 10 "$page/index.html" | cmp -s - "$XLQY_SHARD_TREE/index.html" ||
    die "$page does not serve $XLQY_SHARD_TREE"
  echo "ready: $("$chrome" --version 2>/dev/null)"
}

run() {
  label=$1 binary=$2 filter=${3:-}
  address
  start_chrome
  out="$XLQY_SHARD_OUT/$label"
  rm -rf "$out"
  mkdir -p "$out"
  export XLQY_CDP_URL="$cdp" XLQY_E2E_BIND_IP="$ip" TAILSCALE_IP="$ip" XLQY_E2E_PUBLIC_HOST="$name"
  export XLQY_REVIEW_URL="$page/" XLQY_STATIC_ASSET_BASE="$page" XLQY_E2E_WEB_DIR="$XLQY_SHARD_TREE"
  export XLQY_BROWSER_OUTPUT="$out/evidence" XLQY_PWRIGHT_WORK_DIR="$out/pwright"
  unset XLQY_STORAGE_URL
  cd "$checkout/server/crates/server" || die "no server crate in $checkout"
  export CARGO_MANIFEST_DIR="$PWD"
  "$binary" --ignored --test-threads=1 ${filter:+"$filter"} >"$out/job.log" 2>&1 &
  echo $! >"$test_pid"
  wait $!
  code=$?
  rm -f "$test_pid"
  stop_chrome
  grep '^test result' "$out/job.log" | tail -1
  # A filter that matches nothing must not count as a pass.
  if [ $code -eq 0 ] && ! grep -Eq '^test result: ok\. [1-9][0-9]* passed' "$out/job.log"; then
    echo "no test ran"
    return 71
  fi
  return $code
}

case "${1:-}" in
check) check ;;
run) shift; run "$@" ;;
stop) stop ;;
*) die "usage: $0 check | run LABEL BINARY [FILTER] | stop" ;;
esac
