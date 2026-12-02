#!/usr/bin/env bash
# NPC task marks (! / ?) smoke via the dedicated CDP Chrome (~/AGENTS.md).
# Usage: scripts/browser-task-marks-smoke.sh <page URL (MagicDNS)> [pwright state dir]
# Flow: login with a fresh Lv1 character in 杭州城 → 导航 → 本地图NPC lists
# 新手指导员 with `!` (TaskNPC.ini 任务1=【启缘篇】 等级1=1) and 禄星 with `?`
# (VIP.ini 等级=10 标识=1), both from the server's S2cNpcTaskMarks frame.
# Same local setup as browser-smoke.sh (codelabs); run browser-register-smoke.sh
# first for the account. A smoke-only account, never a real one.
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"
URL=${1:?page url}
STATE=${2:-$(mktemp -d)}
ACCOUNT=${SMOKE_ACCOUNT:?smoke account}
PASSWORD=${SMOKE_PASSWORD:?smoke password}
source "$(dirname "$0")/smoke-lib.sh"

mark_of() { # <npc name> → its mark in the 本地图NPC list (empty when none)
  in_tab "$STATE" eval "(() => { const row = [...document.querySelectorAll('[data-list=map-npcs] li')].find(li => li.querySelector('.xl-row-main').textContent.includes('$1')); if (!row) return 'missing'; const mark = row.querySelector('[aria-label=任务标志]'); return mark ? mark.textContent : 'none'; })()" 2>/dev/null | tail -1 | tr -d '"'
}

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status >/dev/null
login "$STATE" "$URL" "$ACCOUNT" "$PASSWORD"
echo "PASS: web login entered the world"
tab "$STATE" nav
wait_for "$STATE" '本地图NPC（[1-9]' '连接已断开' '本地图NPC list'
js "$STATE" "[...document.querySelectorAll('button')].filter(b => b.textContent.startsWith('显示全部')).forEach(b => b.click()), 1"
for _ in $(seq 1 40); do
  [[ "$(mark_of 新手指导员)" == "!" ]] && break
  sleep 0.25
done
guide=$(mark_of 新手指导员)
if [[ "$guide" != "!" ]]; then echo "FAIL: 新手指导员 mark is '$guide', want '!'"; exit 1; fi
echo "PASS: 新手指导员 shows !"
star=$(mark_of 禄星)
if [[ "$star" != "?" ]]; then echo "FAIL: 禄星 mark is '$star', want '?'"; exit 1; fi
echo "PASS: 禄星 shows ?"
page_scrolls "$STATE"
no_csp_violations "$STATE"
