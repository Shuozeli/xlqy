#!/usr/bin/env bash
# Browser smoke for the web client via the dedicated CDP Chrome (~/AGENTS.md).
# Usage: scripts/browser-smoke.sh <page URL (MagicDNS)> [pwright state dir]
# Flow: login → 选择角色 → 进入游戏 → status bar with 网页端在线 → 导航 tab
# (map NPC table loaded) → 对话 with the first 附近NPC (the shared navigator
# walks there) → arrival and the NPC's dialogue modal, shop or 仓库 → for a
# text dialogue, 结束对话 until the server's End node closes it. No CSP
# violations. The page must be built with VITE_XLQY_WS_URL pointing at a local
# server whose XLQY_WEB_ORIGINS contains the page origin and whose storage
# holds a smoke-only account (codelabs). Never a real account.
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"
URL=${1:?page url}
STATE=${2:-$(mktemp -d)}
ACCOUNT=${SMOKE_ACCOUNT:?smoke account}
PASSWORD=${SMOKE_PASSWORD:?smoke password}
source "$(dirname "$0")/smoke-lib.sh"

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status >/dev/null
login "$STATE" "$URL" "$ACCOUNT" "$PASSWORD"
echo "PASS: web login entered the world (status bar shows 网页端在线)"
tab "$STATE" nav
wait_for "$STATE" '本地图NPC（[1-9]' '加载失败|连接已断开' 'map NPC table'
echo "PASS: map NPC table loaded"
click_text "$STATE" '对话' '[data-list=nearby]'
wait_for "$STATE" '已到达' '无法到达|被打断|连接已断开' 'walk to the nearby NPC'
wait_for "$STATE" '对话 ·|的商店|仓库（已打开）' '连接已断开' 'NPC dialogue or panel'
echo "PASS: walked to a nearby NPC and talked"
if in_tab "$STATE" text 2>/dev/null | grep -q '对话 ·'; then
  closed=""
  for _ in $(seq 1 8); do # a source Talk may hold several lines
    if ! in_tab "$STATE" text 2>/dev/null | grep -q '对话 ·'; then closed=1; break; fi
    click_text "$STATE" '结束对话' '[role=dialog]' || true
    sleep 0.75
  done
  if [[ -z "$closed" ]]; then echo "FAIL: 结束对话 did not close the dialogue"; in_tab "$STATE" text | head -40; exit 1; fi
  if in_tab "$STATE" text 2>/dev/null | grep -q '打开对话'; then echo "FAIL: stale 打开对话 banner"; exit 1; fi
  echo "PASS: 结束对话 closed the dialogue"
fi
page_scrolls "$STATE"
no_csp_violations "$STATE"
in_tab "$STATE" text 2>/dev/null | head -40
