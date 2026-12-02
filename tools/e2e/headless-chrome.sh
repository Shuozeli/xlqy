#!/bin/sh
# Manage the Docker headless Chromium that the browser E2E suites drive over
# the Chrome DevTools Protocol. See docs/e2e-headless-chrome.md.
#
#   tools/e2e/headless-chrome.sh start        build if needed, run, wait until ready
#   tools/e2e/headless-chrome.sh status       print "ready: <browser> <ws url>" or fail
#   tools/e2e/headless-chrome.sh endpoint     print the CDP endpoint URL
#   tools/e2e/headless-chrome.sh close-pages  close every open tab (no suite running)
#   tools/e2e/headless-chrome.sh stop         remove the container
#   tools/e2e/headless-chrome.sh restart      stop + start
#   tools/e2e/headless-chrome.sh rebuild      rebuild the image, then restart
#
# The DevTools port grants full control of the browser, so it is published to
# the host's 127.0.0.1 only, never to a LAN, tailnet or 0.0.0.0.
#
# Environment (all optional):
#   XLQY_E2E_CHROME_PORT    host loopback port (default 9223)
#   XLQY_E2E_CHROME_NAME    container name (default xlqy-e2e-chrome)
#   XLQY_E2E_CHROME_WINDOW  window size "W,H" (default 1280,800)
#   XLQY_E2E_CHROME_MEMORY  container memory limit (default 4g)
#   XLQY_E2E_CHROME_CPUS    container CPU limit, e.g. 4 (default: no limit)
#   XLQY_E2E_CHROME_TZ      browser time zone (default: the host's)
#   XLQY_E2E_CHROME_LANG    browser UI language (default en-US)
#   XLQY_E2E_CHROME_RENDERER  software WebGL: llvmpipe (default) or swiftshader
#   XLQY_E2E_CHROME_SCALE   device scale factor (default 1, as players run;
#                           0.75 raises the frame rate; 0.5 broke the starter
#                           E2E: the player sprite never reported drawn)
#   XLQY_CDP_URL            the endpoint the suites use; when it names another
#                           browser, start/status only check that endpoint and
#                           this script manages no container
set -eu

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
context="$here/headless-chrome"
name="${XLQY_E2E_CHROME_NAME:-xlqy-e2e-chrome}"
port="${XLQY_E2E_CHROME_PORT:-9223}"
window="${XLQY_E2E_CHROME_WINDOW:-1280,800}"
memory="${XLQY_E2E_CHROME_MEMORY:-4g}"
cpus="${XLQY_E2E_CHROME_CPUS:-}"
lang="${XLQY_E2E_CHROME_LANG:-en-US}"
renderer="${XLQY_E2E_CHROME_RENDERER:-llvmpipe}"
scale="${XLQY_E2E_CHROME_SCALE:-1}"
managed_endpoint="http://127.0.0.1:${port}"
endpoint="${XLQY_CDP_URL:-$managed_endpoint}"
endpoint="${endpoint%/}"
managed=true
[ "$endpoint" = "$managed_endpoint" ] || managed=false

die() {
  echo "headless-chrome: $*" >&2
  exit 1
}

host_tz() {
  if [ -n "${XLQY_E2E_CHROME_TZ:-}" ]; then
    echo "$XLQY_E2E_CHROME_TZ"
    return
  fi
  zone=$(readlink /etc/localtime 2>/dev/null | sed -n 's#.*/zoneinfo/##p')
  echo "${zone:-UTC}"
}

# The image tag follows the build context, so editing the Dockerfile or the
# entrypoint rebuilds on the next start instead of reusing a stale image.
sha256_stdin() {
  if command -v shasum >/dev/null 2>&1; then shasum -a 256; else sha256sum; fi
}

image_tag() {
  sum=$(cat "$context/Dockerfile" "$context/entrypoint.sh" | sha256_stdin)
  echo "xlqy-e2e-chrome:$(echo "$sum" | cut -c1-12)"
}

# One string for everything the container is created from; a running
# container with a different one is replaced.
config_key() {
  echo "$(image_tag)|$port|$window|$memory|$cpus|$(host_tz)|$lang|$renderer|$scale"
}

need_docker() {
  command -v docker >/dev/null 2>&1 || die "docker is not installed"
  docker info >/dev/null 2>&1 || die "the Docker engine is not running (start Docker Desktop or the daemon)"
}

ready() {
  curl -fsS --max-time 2 "$endpoint/json/version" >/dev/null 2>&1
}

print_status() {
  ready || die "Chrome DevTools is not reachable at $endpoint"
  version=$(curl -fsS --max-time 2 "$endpoint/json/version")
  browser=$(printf '%s' "$version" | sed -n 's/.*"Browser": *"\([^"]*\)".*/\1/p')
  socket=$(printf '%s' "$version" | sed -n 's/.*"webSocketDebuggerUrl": *"\([^"]*\)".*/\1/p')
  echo "ready: ${browser:-HeadlessChrome} ${socket:-missing-websocket-url}"
}

build() {
  tag=$(image_tag)
  echo "headless-chrome: building $tag" >&2
  docker build --quiet --tag "$tag" "$context" >/dev/null
}

remove() {
  docker rm --force "$name" >/dev/null 2>&1 || true
}

start() {
  need_docker
  key=$(config_key)
  current=$(docker inspect --format '{{index .Config.Labels "xlqy.e2e.config"}} {{.State.Running}}' "$name" 2>/dev/null || true)
  if [ "$current" = "$key true" ] && ready; then
    print_status
    return
  fi
  remove
  tag=$(image_tag)
  docker image inspect "$tag" >/dev/null 2>&1 || build
  docker run --detach \
    --name "$name" \
    --label "xlqy.e2e.config=$key" \
    --publish "127.0.0.1:${port}:9223" \
    --shm-size 1g \
    --memory "$memory" \
    ${cpus:+--cpus "$cpus"} \
    --env "TZ=$(host_tz)" \
    --env "XLQY_CHROME_WINDOW=$window" \
    --env "XLQY_CHROME_LANG=$lang" \
    --env "XLQY_CHROME_RENDERER=$renderer" \
    --env "XLQY_CHROME_SCALE=$scale" \
    "$tag" >/dev/null
  i=0
  until ready; do
    i=$((i + 1))
    if [ "$i" -gt 120 ]; then
      docker logs --tail 40 "$name" >&2 || true
      die "Chrome started but DevTools did not become ready at $endpoint"
    fi
    sleep 0.25
  done
  print_status
}

close_pages() {
  ready || die "Chrome DevTools is not reachable at $endpoint"
  curl -fsS --max-time 5 "$endpoint/json/list" \
    | tr ',' '\n' \
    | sed -n 's/.*"id": *"\([^"]*\)".*/\1/p' \
    | while read -r target; do
        curl -fsS --max-time 5 -X PUT "$endpoint/json/close/$target" >/dev/null 2>&1 || true
      done
  echo "closed all tabs at $endpoint"
}

unmanaged() {
  die "XLQY_CDP_URL=$endpoint is not the container endpoint $managed_endpoint; manage that browser yourself"
}

case "${1:-status}" in
start)
  # An explicitly chosen browser is only checked, never started here.
  if [ "$managed" = true ]; then start; else print_status; fi
  ;;
status) print_status ;;
endpoint) echo "$endpoint" ;;
close-pages) close_pages ;;
stop)
  [ "$managed" = true ] || unmanaged
  need_docker
  remove
  echo "stopped $name"
  ;;
restart)
  [ "$managed" = true ] || unmanaged
  need_docker
  remove
  start
  ;;
rebuild)
  [ "$managed" = true ] || unmanaged
  need_docker
  build
  remove
  start
  ;;
*)
  echo "usage: $0 {start|status|endpoint|close-pages|stop|restart|rebuild}" >&2
  exit 2
  ;;
esac
