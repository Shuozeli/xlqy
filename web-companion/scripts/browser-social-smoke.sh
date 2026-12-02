#!/usr/bin/env bash
# Two-tab browser smoke for the web client via the dedicated CDP Chrome (~/AGENTS.md).
# Usage: scripts/browser-social-smoke.sh <page URL (MagicDNS)> <state dir>
# Tab A (SMOKE_A_*) and tab B (SMOKE_B_*) log in as web clients on the same
# map; A invites B by name (社交 · 队伍), B accepts in the invitation pop-up,
# both see the team with 网页端在线. Then B browses 其他地图 (SMOKE_DEST,
# default 天目山) and 前往 its NPC nearest to the arrival point: the shared
# planner walks through the portal chain while the progress card shows it.
# Smoke-only accounts on a local server (codelabs); never a real account.
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"
URL=${1:?page url}
STATE=${2:?state dir}
DEST=${SMOKE_DEST:-天目山}
source "$(dirname "$0")/smoke-lib.sh"
A="$STATE/a"
B="$STATE/b"

social_team() { # <state dir>: open 社交 · 队伍
  tab "$1" social
  js "$1" "[...document.querySelectorAll('[data-social-sections] label')].find(l => l.textContent.trim() === '队伍').click(), 1"
}

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status >/dev/null
login "$A" "$URL" "${SMOKE_A_ACCOUNT:?}" "${SMOKE_A_PASSWORD:?}"
login "$B" "$URL" "${SMOKE_B_ACCOUNT:?}" "${SMOKE_B_PASSWORD:?}"
echo "PASS: two web tabs in the world"

# 队伍: A invites B by name; B accepts in the pop-up; both list the team with 网页端在线.
social_team "$A"
wait_for "$A" '邀请入队' '连接已断开' 'team section on tab A'
set_field "$A" 'input[name=team-invite]' "${SMOKE_B_CHARACTER:?}"
js "$A" "document.querySelector('input[name=team-invite]').form.requestSubmit(), 1"
wait_for "$B" '邀请你加入队伍' '连接已断开' 'team invitation pop-up on tab B'
click_text "$B" '同意' '[role=dialog]'
social_team "$B"
wait_for "$B" "${SMOKE_B_CHARACTER} [0-9]+级：网页端在线" '连接已断开' 'team list on tab B'
wait_for "$A" "${SMOKE_B_CHARACTER} [0-9]+级：网页端在线" '连接已断开' 'team list on tab A'
echo "PASS: team invite/accept between two web tabs (网页端在线)"

# Cross-map 前往: browse DEST, pick its NPC nearest to the portal arrival.
tab "$B" nav
js "$B" "(s => { s.value = '$DEST'; s.dispatchEvent(new Event('change', { bubbles: true })); return 1 })(document.querySelector('select[name=browse-map]'))"
for _ in $(seq 1 60); do
  LOADED=$(in_tab "$B" eval "document.querySelectorAll('[data-list=browse] li').length" 2>/dev/null | tail -1)
  [[ "$LOADED" =~ ^[1-9] ]] && break
  sleep 0.5
done
[[ "$LOADED" =~ ^[1-9] ]] || { echo "FAIL: browsed map NPC table"; exit 1; }
js "$B" "([...document.querySelectorAll('[data-list=browse] ~ button')].find(b => b.textContent.startsWith('显示全部'))?.click(), 1)"
js "$B" "(() => { const rows = document.querySelectorAll('[data-list=browse] li'); const at = ${SMOKE_ARRIVAL:-[196,295]}; let best = null, bestD = 1e12; rows.forEach(li => { const m = li.textContent.match(/\\((\\d+),(\\d+)\\)/); if (!m) return; const d = (m[1] - at[0]) ** 2 + (m[2] - at[1]) ** 2; if (d < bestD) { bestD = d; best = li; } }); [...best.querySelectorAll('button')].find(b => b.textContent === '前往').click(); return 1 })()"
wait_for "$B" "路线：[^→]+→ *$DEST|正在前往 传送点·$DEST" '没有通往|连接已断开' 'route planned'
echo "PASS: cross-map route planned through the portal table (progress card)"
wait_for "$B" "已进入 $DEST" '无法到达|连接已断开' 'portal crossed' 1600
echo "PASS: walked into the portal and entered $DEST"
wait_for "$B" '已到达' '无法到达|连接已断开' 'arrived at the NPC' 1600
echo "PASS: cross-map 前往 arrived at the NPC on $DEST"
no_csp_violations "$A"
no_csp_violations "$B"
