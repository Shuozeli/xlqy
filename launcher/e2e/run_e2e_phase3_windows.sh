#!/bin/bash
# Phase 3 acceptance E2E on Windows x64 with the REAL game, orchestrated
# from the Mac: the Mac publishes windows-x64 game + launcher builds
# (throwaway keys) into <work>/site, served by serve-lib over Tailscale;
# each Windows step runs win_p3_steps.ps1 in the logged-in session through
# a one-time scheduled task (deleted at the end). No desktop control.
#
#   launcher/e2e/run_e2e_phase3_windows.sh <work> <base URL serving <work>/www/site> <ssh host> <game pkg> <content> <launchers>
#
# <game pkg>  = `package.js --app-only --no-content --platform win32 --arch x64` output
# <launchers> = <launchers>/<n>/XLQY Launcher.exe (n = 1 2 3), built on Windows with
#               XLQY_LAUNCHER_ROOT_KEYS=<work>/keys/root.key.pub XLQY_LAUNCHER_BUILD_SEQ=<n>;
#               the same files must already be at D:\xlqy-p3\launchers\<n>\ on the host.
set -u
E="$1"; BASE="$2"; HOST="$3"; PKG="$4"; CONTENT="$5"; LAUNCHERS="$6"
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
LOG="$E/logs"; mkdir -p "$LOG"
. "$(dirname "$0")/p3_lib.sh"
P=windows-x64; LEXE="XLQY Launcher.exe"; WDIR='D:\xlqy-p3'
[ -f "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}" ] && . "${XLQY_OPS_ENV:-$HOME/.config/xlqy-ops/deploy.env}"
SSH_USER="${XLQY_WIN_TEST_USER:-$USER}"
SSH() {
  if [ -n "${XLQY_WIN_SSH_PASS:-}" ]; then
    SSHPASS="$XLQY_WIN_SSH_PASS" sshpass -e ssh -o ConnectTimeout=15 "$SSH_USER@$HOST" "$@" 2>&1 | tr -d '\r'
  else
    ssh -o BatchMode=yes -o ConnectTimeout=15 "$SSH_USER@$HOST" "$@" 2>&1 | tr -d '\r'
  fi
}
SCP() {
  if [ -n "${XLQY_WIN_SSH_PASS:-}" ]; then
    SSHPASS="$XLQY_WIN_SSH_PASS" sshpass -e scp -q "$@"
  else
    scp -q -o BatchMode=yes "$@"
  fi
}
v() { kv "$1" "$LOG/w-$2.txt"; }

wstep() { # wstep <step> <timeout s>
  local step="$1" limit="$2" t0; t0=$(date +%s)
  SSH "echo $step> $WDIR\\step.txt & del /q $WDIR\\out\\$step.done 2>nul & schtasks /run /tn xlqy-p3-e2e" > /dev/null
  until SSH "if exist $WDIR\\out\\$step.done (echo yes)" | grep -q yes; do
    [ $(( $(date +%s) - t0 )) -lt "$limit" ] || { bad "step $step timed out"; return 1; }
    sleep 5
  done
  SCP "$SSH_USER@$HOST:D:/xlqy-p3/out/$step.txt" "$LOG/w-$step.txt"
  perl -i -pe 's/^\xEF\xBB\xBF//; s/\r$//' "$LOG/w-$step.txt"
  echo "--- $step ($(( $(date +%s) - t0 )) s)"; cat "$LOG/w-$step.txt"
}

# ---------- host prep: steps script (UTF-8 BOM for Windows PowerShell 5.1) ----------
printf '\xef\xbb\xbf' > "$E/w.ps1"; cat "$(dirname "$0")/win_p3_steps.ps1" >> "$E/w.ps1"
printf '%s\r\n' "$BASE" > "$E/base.txt"
printf '@echo off\r\nset /p STEP=<%s\\step.txt\r\npowershell -NoProfile -ExecutionPolicy Bypass -File %s\\w.ps1 -Step %%STEP%% -Dir %s\r\n' \
  "$WDIR" "$WDIR" "$WDIR" > "$E/step.bat"
SCP "$E/w.ps1" "$E/base.txt" "$E/step.bat" "$SSH_USER@$HOST:D:/xlqy-p3/"
SSH "mkdir $WDIR\\out 2>nul & schtasks /create /tn xlqy-p3-e2e /tr $WDIR\\step.bat /sc once /st 23:59 /f" > /dev/null

# ---------- 1. publish ----------
rm -rf "$STORE" "$SITE" "$E"/prev-*
t0=$(date +%s)
build_sign game "$P" 1 app/XLQY/XLQY.exe "app=$PKG/app" "content=$CONTENT"
echo "win game 1 build: $(( $(date +%s) - t0 )) s"
build_sign launcher "$P" 1 "$LEXE" "=$LAUNCHERS/1"
channel "game/$P=1" "launcher/$P=1"; deploy w1

# ---------- 2. Setup from a MOTW-marked download, hand-off installs the game ----------
wstep setup 3600
check "win setup exit" "$(grep '^rc=' "$LOG/w-setup.txt" | head -1 | cut -d= -f2)" 0
[ "$fail" = 0 ] || { echo "PHASE 3 WIN E2E: setup failed, stopping"; exit 1; }
check "win setup copy had MOTW" "$(v setup_motw setup)" True
check "win installed launcher" "$(v installed_exists setup)" True
check "win installed exe has no MOTW" "$(v installed_motw setup)" False
check "win handoff installed game 1" "$(v to setup),$(v handoff_exit setup)" "1,0"
check "win Start menu + desktop shortcuts" "$(v shortcuts setup)" 2
check "win shortcut target" "$(v shortcut_target_ok setup)" True
check "win HKCU uninstall entry" "$(v reg_display setup)" "仙侣奇缘2"
grep -q '^reg_uninstall=".*XLQY Launcher.exe" --uninstall$' "$LOG/w-setup.txt" && ok "win UninstallString" || bad "win UninstallString"
check "win installed launcher build" "$(v launcher_build_seq setup)" 1

# ---------- 3. real game ----------
wstep play 900
check "win running without pid record" "$(v running play)" "[1]"
check "win second launch refused" "$(v second_launch_rc play)" 15
check "win uninstall refused while playing" "$(v uninstall_while_playing_rc play)" 15
check "win game held versions\\1\\.inuse" "$(v lock_line play)" True
check "win content from install" "$(v content_from_install play)" True
check "win entered the map" "$(v map_loaded play)" True
check "win 退出游戏 chosen + saved" "$(v quit_chosen play),$(v saved play)" "True,True"
check "win not running after quit" "$(v after_quit_running_empty play)" True

# ---------- 4. self-update 1 -> 2 -> 3 ----------
for n in 2 3; do
  build_sign launcher "$P" "$n" "$LEXE" "=$LAUNCHERS/$n"
  channel "launcher/$P=$n"; deploy "w-launcher$n"; cp "$SITE/v1/channels/beta.xsg" "$E/pointer-$n.xsg"
  wstep "selfupdate$n" 600
  check "win self-update to $n" "$(v applied "selfupdate$n")" "$((n-1))->$n"
  check "win .old.exe removed by relaunched build" "$(v old_exe_left "selfupdate$n")" False
  check "win post-update logged" "$(v post_update_logged "selfupdate$n")" True
  check "win installed launcher now $n" "$(grep '^launcher_build_seq=' "$LOG/w-selfupdate$n.txt" | tail -1 | cut -d= -f2)" "$n"
done

# ---------- 5. rollback protection ----------
cp "$SITE/v1/channels/beta.xsg" "$E/pointer-live.xsg"
cp "$E/pointer-2.xsg" "$SITE/v1/channels/.b" && mv "$SITE/v1/channels/.b" "$SITE/v1/channels/beta.xsg"
wstep replay 300
check "win replayed pointer refused" "$(grep '^rc=' "$LOG/w-replay.txt" | head -1 | cut -d= -f2)" 11
check "win launcher still 3" "$(v launcher_build_seq replay)" 3
cp "$E/pointer-live.xsg" "$SITE/v1/channels/.b" && mv "$SITE/v1/channels/.b" "$SITE/v1/channels/beta.xsg"
build_sign game "$P" 2 app/XLQY/XLQY.exe "app=$PKG/app" "content=$CONTENT" -- --min-launcher-build-seq 4
channel "game/$P=2"; deploy w-game2
wstep toonew 300
check "win game needing launcher 4 refused" "$(grep '^rc=' "$LOG/w-toonew.txt" | head -1 | cut -d= -f2)" 18
check "win game still 1" "$(v current toonew)" 1

# ---------- 6. uninstall ----------
wstep uninstall 300
check "win uninstall exit" "$(grep '^rc=' "$LOG/w-uninstall.txt" | head -1 | cut -d= -f2)" 0
check "win exe + Programs\\XLQY removed (deferred)" "$(v exe_left uninstall),$(v app_dir_left uninstall)" "False,False"
check "win data removed" "$(v data_left uninstall)" False
check "win shortcuts removed" "$(v shortcuts_left uninstall)" 0
check "win uninstall key removed" "$(v reg_left uninstall)" False
[ "$(v save_files uninstall)" -gt 0 ] 2>/dev/null && ok "win saves kept" || bad "win saves gone"
SSH "schtasks /delete /tn xlqy-p3-e2e /f" > /dev/null
echo "PHASE 3 WIN E2E: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
