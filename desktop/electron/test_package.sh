#!/bin/sh
# Smoke/E2E check of a packaged XLQY.app (macOS) with a hidden window and a
# fresh save: the bundled server starts, the web client loads from the
# private origin, logs in (auto-created account) and enters the map; a
# terminate signal then saves and stops the server, and the save directory
# is private. A second run enters the same character and chooses 退出游戏 in
# the exit popup: the character is saved and the app closes by itself.
#
# Then the reconnect and failure paths (offline mode, all-in-one package):
# the page drops its socket mid-game (debug-simulation hook) and reconnects
# (「断线重连成功」, a second [ws] connection); a server stopped (SIGSTOP)
# for 20 s ends in a reconnect or the login screen with a reason, and the
# reconnect standby keeps the last game frame (never black); a server killed
# with -9 makes the app log it and exit by itself; quitting while the
# server is stopped finishes within 20 s; the shell's log file has shell,
# server and page lines.
#
# With an app-only package (package.js --app-only) and its content dir, the
# same two runs repeat against a copy of the content outside the bundle
# (first via --xlqy-content, then via XLQY_CONTENT_DIR), after checking that
# the app-only package refuses to start without content or with incomplete
# content.
#
#   sh desktop/electron/test_package.sh /path/to/XLQY.app [/path/to/app-only/XLQY.app /path/to/content]
set -eu
app="$1"
split_app="${2:-}"
split_content="${3:-}"
if [ -n "$split_app" ] && [ -z "$split_content" ]; then
  echo "usage: $0 <XLQY.app> [<app-only XLQY.app> <content dir>]"; exit 2
fi
work="$(mktemp -d "${TMPDIR:-/tmp}/xlqy-electron-e2e.XXXXXX")"
work="$(cd "$work" && pwd -P)"
echo "evidence: $work"
# Shell, server and page logs of every run (instead of ~/Library/Logs/XLQY).
export XLQY_LOG_DIR="$work/logs"

# save_phase <app> <log> <account> [app args...]: log in, enter the map,
# terminate; the server saves and stops; the save dir is private.
save_phase() {
  phase_app="$1"; log="$2"; account="$3"; shift 3
  XLQY_MODE=offline XLQY_HIDE_WINDOW=1 XLQY_LOG_CONSOLE=1 XLQY_LOG_ASSETS=1 XLQY_SAVE_DIR="$work/save-$account" \
  XLQY_TEST_ACCOUNT="$account" XLQY_TEST_PASSWORD="e2e-pass" XLQY_TEST_CHAR="云游侠" \
    "$phase_app/Contents/MacOS/XLQY" "$@" >"$log" 2>&1 &
  pid=$!
  deadline=$(( $(date +%s) + 120 ))
  until grep -q '\[map\] .*loaded' "$log"; do
    if ! kill -0 "$pid" 2>/dev/null; then echo "FAIL: app exited early"; tail -20 "$log"; exit 1; fi
    if [ "$(date +%s)" -ge "$deadline" ]; then echo "FAIL: no map within 120s"; kill "$pid"; tail -20 "$log"; exit 1; fi
    sleep 2
  done
  grep -E '\[shell\] content|Desktop-local WebSocket|\[map\]|\[fbs\] catalogue' "$log" | sed 's/\x1b\[[0-9;]*m//g' | cut -c1-160
  if grep -q 'load-failed' "$log"; then echo "FAIL: page resource failed to load"; grep 'load-failed' "$log"; kill "$pid"; exit 1; fi
  # Sprites, paper dolls and mounts are rendered client-side from package
  # sheets; give the first frames time to load, then refuse any asset error.
  sleep 8
  if grep -q 'error while loading asset' "$log"; then
    echo "FAIL: client asset load error"; grep 'error while loading asset' "$log" | sed 's/%c//g' | sort | uniq -c | cut -c1-240; kill "$pid"; exit 1
  fi
  if grep -q '^\[asset\] 404' "$log"; then echo "FAIL: missing package file"; grep '^\[asset\] 404' "$log" | head; kill "$pid"; exit 1; fi
  grep -qE '^\[asset\] 200 (hd/)?player/' "$log" || { echo "FAIL: no player paper-doll layer was rendered from the package"; kill "$pid"; exit 1; }
  echo "assets served: $(grep -c '^\[asset\] 200' "$log"), player layers: $(grep -cE '^\[asset\] 200 (hd/)?player/' "$log")"
  if [ -n "${expect_content:-}" ]; then
    # The bundled server must read data/ and assets/ from the external dir
    # (UTF-8 locale: ps escapes non-ASCII paths otherwise).
    server_pid=$(pgrep -f "$phase_app/Contents/Resources/bin/server" | head -1)
    server_cmd=$(LC_ALL=en_US.UTF-8 ps -ww -o args= -p "$server_pid")
    case "$server_cmd" in
      *"--data $expect_content/data"*) ;;
      *) echo "FAIL: server not reading external data: $server_cmd"; kill "$pid"; exit 1 ;;
    esac
    grep -q "\[shell\] content: $expect_content " "$log" || { echo "FAIL: shell did not use $expect_content"; kill "$pid"; exit 1; }
    echo "server: --data $expect_content/data (the server reads no assets)"
  fi
  kill -TERM "$pid"
  wait "$pid" || true
  grep -q "saved" "$log" || { echo "FAIL: no save on quit"; tail -20 "$log"; exit 1; }
  pgrep -f "$phase_app/Contents/Resources/bin/server" >/dev/null && { echo "FAIL: server still running"; exit 1; }
  mode=$(stat -f %Lp "$work/save-$account")
  [ "$mode" = 700 ] || { echo "FAIL: save dir mode $mode"; exit 1; }
  echo "PASS: packaged app started its server, logged in, entered the map, saved on quit; save dir mode $mode"
}

# quit_phase <app> <log> <account> [app args...]: enter the same character
# and choose 退出游戏; the character is saved and the app closes itself.
quit_phase() {
  phase_app="$1"; quit_log="$2"; account="$3"; shift 3
  XLQY_MODE=offline XLQY_HIDE_WINDOW=1 XLQY_LOG_CONSOLE=1 XLQY_TEST_QUIT=1 XLQY_SAVE_DIR="$work/save-$account" \
  XLQY_TEST_ACCOUNT="$account" XLQY_TEST_PASSWORD="e2e-pass" XLQY_TEST_CHAR="云游侠" \
    "$phase_app/Contents/MacOS/XLQY" "$@" >"$quit_log" 2>&1 &
  pid=$!
  deadline=$(( $(date +%s) + 150 ))
  while kill -0 "$pid" 2>/dev/null; do
    if [ "$(date +%s)" -ge "$deadline" ]; then echo "FAIL: 退出游戏 did not close the app"; kill "$pid"; tail -20 "$quit_log"; exit 1; fi
    sleep 1
  done
  wait "$pid" || true
  grep -q '\[map\] .*loaded' "$quit_log" || { echo "FAIL: second run never entered the map"; tail -20 "$quit_log"; exit 1; }
  if [ -n "${expect_content:-}" ]; then
    grep -q "\[shell\] content: $expect_content " "$quit_log" || { echo "FAIL: shell did not use $expect_content"; exit 1; }
  fi
  grep -q 'test: choosing 退出游戏' "$quit_log" || { echo "FAIL: 退出游戏 was not chosen"; tail -20 "$quit_log"; exit 1; }
  grep -q "saved" "$quit_log" || { echo "FAIL: no save after 退出游戏"; tail -20 "$quit_log"; exit 1; }
  grep -q '\[shell\] quitting' "$quit_log" || { echo "FAIL: app did not take the save-and-stop quit path"; tail -20 "$quit_log"; exit 1; }
  connections=$(grep -c '\[ws\] new connection' "$quit_log" || true)
  [ "$connections" = 1 ] || { echo "FAIL: 退出游戏 reconnected ($connections connections)"; exit 1; }
  saved_line=$(grep -n 'saved' "$quit_log" | head -1 | cut -d: -f1)
  quit_line=$(grep -n '\[shell\] quitting' "$quit_log" | head -1 | cut -d: -f1)
  [ "$saved_line" -lt "$quit_line" ] || { echo "FAIL: window closed before the character was saved"; exit 1; }
  pgrep -f "$phase_app/Contents/Resources/bin/server" >/dev/null && { echo "FAIL: server still running after 退出游戏"; exit 1; }
  echo "PASS: 退出游戏 saved the character and closed the app"
}

# refuse_phase <app> <log> <expected message> [app args...]: the app must
# exit non-zero by itself, report the Chinese error and start no server.
refuse_phase() {
  phase_app="$1"; log="$2"; expected="$3"; shift 3
  status=0
  XLQY_MODE=offline XLQY_HIDE_WINDOW=1 XLQY_SAVE_DIR="$work/save-refused" "$phase_app/Contents/MacOS/XLQY" "$@" >"$log" 2>&1 || status=$?
  [ "$status" != 0 ] || { echo "FAIL: app started without valid content"; tail -20 "$log"; exit 1; }
  grep -q "$expected" "$log" || { echo "FAIL: expected '$expected'"; tail -20 "$log"; exit 1; }
  if grep -q 'Desktop-local WebSocket' "$log"; then echo "FAIL: server started without valid content"; exit 1; fi
  pgrep -f "$phase_app/Contents/Resources/bin/server" >/dev/null && { echo "FAIL: server running"; exit 1; }
  echo "PASS: refused to start (exit $status): $(grep -m1 'startup failed' "$log" | cut -c1-120)"
}

echo "== all-in-one package (content in the bundle) =="
save_phase "$app" "$work/app.log" "e2e$$"
quit_phase "$app" "$work/quit.log" "e2e$$"

# start_game <log> <account> [VAR=value...]: start the all-in-one app in the
# background (pid in $pid) and wait for the map.
start_game() {
  game_log="$1"; account="$2"; shift 2
  env XLQY_MODE=offline XLQY_HIDE_WINDOW=1 XLQY_LOG_CONSOLE=1 XLQY_SAVE_DIR="$work/save-$account" \
    XLQY_TEST_ACCOUNT="$account" XLQY_TEST_PASSWORD="e2e-pass" XLQY_TEST_CHAR="云游侠" "$@" \
    "$app/Contents/MacOS/XLQY" >"$game_log" 2>&1 &
  pid=$!
  wait_for "$game_log" '\[map\] .*loaded' 120
}

# wait_for <log> <pattern> <seconds>: fail unless the app logs it in time.
wait_for() {
  deadline=$(( $(date +%s) + $3 ))
  until grep -q "$2" "$1"; do
    if ! kill -0 "$pid" 2>/dev/null; then echo "FAIL: app exited while waiting for '$2'"; tail -20 "$1"; exit 1; fi
    if [ "$(date +%s)" -ge "$deadline" ]; then echo "FAIL: no '$2' within $3 s"; kill -9 "$pid"; tail -20 "$1"; exit 1; fi
    sleep 1
  done
}

server_pid() { pgrep -f "$app/Contents/Resources/bin/server" | head -1; }

# gone_within <pid> <seconds>: the process exits by itself in time.
gone_within() {
  deadline=$(( $(date +%s) + $2 ))
  while kill -0 "$1" 2>/dev/null; do
    [ "$(date +%s)" -lt "$deadline" ] || return 1
    sleep 1
  done
}

echo "== reconnect after a dropped socket =="
log="$work/drop.log"
start_game "$log" "drop$$" XLQY_TEST_DROP_SOCKET=1
wait_for "$log" '断线重连成功' 60
connections=$(grep -c '\[ws\] new connection' "$log" || true)
[ "$connections" -ge 2 ] || { echo "FAIL: no second connection after the drop ($connections)"; kill "$pid"; exit 1; }
kill -TERM "$pid"; wait "$pid" || true
echo "PASS: dropped socket reconnected (「断线重连成功」, $connections connections)"

echo "== server stopped for 20 s =="
log="$work/stall.log"
start_game "$log" "stall$$" XLQY_CAPTURE_PNG="$work/stall.png" \
  XLQY_CAPTURE_ON='[session] no server frames' XLQY_CAPTURE_DELAY_MS=1500
sleep 5
spid=$(server_pid)
kill -STOP "$spid"; sleep 20; kill -CONT "$spid"
deadline=$(( $(date +%s) + 90 ))
until grep -qE '断线重连成功|断线重连失败' "$log"; do
  if [ "$(date +%s)" -ge "$deadline" ]; then echo "FAIL: neither reconnected nor gave up"; kill -9 "$pid"; tail -30 "$log"; exit 1; fi
  sleep 1
done
outcome=$(grep -oE '断线重连成功|断线重连失败' "$log" | tail -1)
captured=$(grep -o 'captured [0-9x]* nonblack=[0-9.]*%' "$log" | head -1)
[ -n "$captured" ] || { echo "FAIL: the reconnect standby was not captured"; kill "$pid"; exit 1; }
share=$(echo "$captured" | sed 's/.*nonblack=\([0-9]*\).*/\1/')
[ "$share" -ge 5 ] || { echo "FAIL: black reconnect standby ($captured)"; kill "$pid"; exit 1; }
kill -TERM "$pid"; wait "$pid" || true
echo "PASS: stalled server -> $outcome; standby over the last frame ($captured)"

echo "== server killed with -9 =="
log="$work/kill9.log"
start_game "$log" "kill$$"
kill -9 "$(server_pid)"
gone_within "$pid" 15 || { echo "FAIL: app kept running without its server"; kill -9 "$pid"; exit 1; }
grep -q 'game server exited unexpectedly' "$log" || { echo "FAIL: server exit not logged"; tail -20 "$log"; exit 1; }
echo "PASS: app logged the server exit and closed by itself"

echo "== quit while the server is stopped =="
log="$work/quit-stalled.log"
start_game "$log" "qstall$$"
spid=$(server_pid)
kill -STOP "$spid"
wait_for "$log" 'no server frames' 30
started=$(date +%s)
kill -TERM "$pid"
gone_within "$pid" 21 || { echo "FAIL: app still running $(( $(date +%s) - started )) s after quit"; kill -9 "$pid" "$spid"; exit 1; }
kill -0 "$spid" 2>/dev/null && { echo "FAIL: stopped server left running"; kill -9 "$spid"; exit 1; }
echo "PASS: quit after the disconnect finished in $(( $(date +%s) - started )) s"

shell_log="$XLQY_LOG_DIR/xlqy.log"
[ -s "$shell_log" ] || { echo "FAIL: no log file at $shell_log"; exit 1; }
for marker in '\[shell\] XLQY' '\[server\] .*\[ws\] new connection' '\[page:' 'game server exited unexpectedly'; do
  grep -q "$marker" "$shell_log" || { echo "FAIL: log file lacks '$marker'"; exit 1; }
done
echo "PASS: log file $shell_log ($(wc -c <"$shell_log" | tr -d ' ') bytes)"

[ -n "$split_app" ] || exit 0

echo "== app-only package with external content =="
resources="$split_app/Contents/Resources"
for name in data assets; do
  [ ! -e "$resources/$name" ] || { echo "FAIL: app-only package contains $name/"; exit 1; }
done
[ -x "$resources/bin/server" ] && [ -d "$resources/client" ] || { echo "FAIL: app-only package lacks bin/server or client/"; exit 1; }
echo "PASS: app-only bundle has bin/ and client/ but no data/ or assets/"

refuse_phase "$split_app" "$work/no-content.log" '未找到游戏内容'
mkdir -p "$work/incomplete/data/tasks" "$work/incomplete/assets"
: >"$work/incomplete/data/tasks/task_ir.json"
refuse_phase "$split_app" "$work/incomplete.log" '游戏内容目录不完整' --xlqy-content "$work/incomplete"

# The launcher installs content beside the app; use a private copy (APFS
# clone when possible) in a path with CJK and a space.
content="$work/外部 内容"
mkdir -p "$content"
for name in data assets; do
  cp -cR "$split_content/$name" "$content/$name" 2>/dev/null || cp -R "$split_content/$name" "$content/$name"
done
expect_content="$content"
save_phase "$split_app" "$work/ext-app.log" "ext$$" --xlqy-content "$content"
export XLQY_CONTENT_DIR="$content"
quit_phase "$split_app" "$work/ext-quit.log" "ext$$"
unset XLQY_CONTENT_DIR
echo "PASS: app-only package played from external content ($content)"
