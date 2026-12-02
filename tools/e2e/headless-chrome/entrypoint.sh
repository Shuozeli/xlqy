#!/bin/sh
# Container entrypoint: headless Chromium with DevTools on the container's
# loopback, forwarded by socat to port 9223 on the container interface. The
# launcher publishes 9223 to the host's 127.0.0.1 only; DevTools grants full
# browser control and must never be reachable from a LAN or tailnet.
set -eu

profile="$(mktemp -d /tmp/xlqy-chrome-profile.XXXXXX)"

# Software WebGL2. llvmpipe: ANGLE over Mesa GLES on a surfaceless EGL
# display. swiftshader: Chromium's bundled Vulkan rasterizer (fallback).
case "${XLQY_CHROME_RENDERER}" in
llvmpipe) renderer="--use-gl=angle --use-angle=gles-egl" ;;
swiftshader) renderer="--use-angle=swiftshader --enable-unsafe-swiftshader" ;;
*)
  echo "unknown XLQY_CHROME_RENDERER=${XLQY_CHROME_RENDERER} (llvmpipe|swiftshader)" >&2
  exit 2
  ;;
esac

# --no-sandbox: Docker's default seccomp profile denies the user namespaces
# Chromium's sandbox needs; the container is the isolation boundary. The
# throttling switches match the dedicated desktop Chrome the suites were
# written against, so background timers and rAF keep running.
# --force-device-scale-factor below 1 rasterizes fewer device pixels for the
# same CSS layout, so pages lay out, and tests click, exactly as at scale 1;
# raster is the cost of a software GPU.
# shellcheck disable=SC2086 # $renderer is a list of switches
chromium \
  --headless=new \
  --no-sandbox \
  --user-data-dir="$profile" \
  --remote-debugging-address=127.0.0.1 \
  --remote-debugging-port=9222 \
  --no-first-run \
  --no-default-browser-check \
  --disable-background-timer-throttling \
  --disable-backgrounding-occluded-windows \
  --disable-renderer-backgrounding \
  --disable-dev-shm-usage \
  $renderer \
  --ignore-gpu-blocklist \
  --force-device-scale-factor="${XLQY_CHROME_SCALE}" \
  --autoplay-policy=no-user-gesture-required \
  --mute-audio \
  --hide-scrollbars \
  --lang="${XLQY_CHROME_LANG}" \
  --window-size="${XLQY_CHROME_WINDOW}" \
  about:blank &
chrome=$!

i=0
until curl -fsS http://127.0.0.1:9222/json/version >/dev/null 2>&1; do
  i=$((i + 1))
  if [ "$i" -gt 100 ] || ! kill -0 "$chrome" 2>/dev/null; then
    echo "chromium DevTools did not come up" >&2
    exit 1
  fi
  sleep 0.2
done

# nodelay on both legs: without it Nagle + delayed ACK stall every burst of
# small DevTools frames by ~40 ms (Runtime.enable on a game page: 45 ms ->
# 8 ms; a whole pwright command: 67 ms -> 27 ms).
socat TCP-LISTEN:9223,fork,reuseaddr,nodelay TCP:127.0.0.1:9222,nodelay &
forward=$!

# Exit (and let Docker report it) as soon as either process dies.
while kill -0 "$chrome" 2>/dev/null && kill -0 "$forward" 2>/dev/null; do
  sleep 2
done
echo "chromium or the DevTools forwarder exited" >&2
exit 1
