#!/usr/bin/env bash
# 日志 smoke for the web client via the dedicated CDP Chrome (~/AGENTS.md).
# Usage: scripts/browser-log-smoke.sh <page URL (MagicDNS)> [pwright state dir]
# Flow: login → 助手 开始挂机 / 停止挂机 (server-side 系统 entries) → 日志 tab:
# both lines arrive (first page + live append), newest first with a time;
# 系统 chip keeps them, 战斗 chip shows the empty state; 全部 again. The page
# still scrolls and no CSP violation fired. Same local setup as
# browser-smoke.sh (codelabs); a smoke-only account, never a real one.
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"
URL=${1:?page url}
STATE=${2:-$(mktemp -d)}
ACCOUNT=${SMOKE_ACCOUNT:?smoke account}
PASSWORD=${SMOKE_PASSWORD:?smoke password}
source "$(dirname "$0")/smoke-lib.sh"

log_lines() { in_tab "$STATE" eval "[...document.querySelectorAll('.xl-log-text')].map(e => e.textContent).join('|')" 2>/dev/null | tail -1 | tr -d '"'; }

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status >/dev/null
login "$STATE" "$URL" "$ACCOUNT" "$PASSWORD"
echo "PASS: web login entered the world"
tab "$STATE" log
wait_for "$STATE" '还没有日志|没有更早的日志|加载更多' '连接已断开' 'first 日志 page'
echo "PASS: 日志 tab loaded its first page"
tab "$STATE" assistant
wait_for "$STATE" '开始挂机|停止挂机' '连接已断开' '仙侣助手 controls'
click_text "$STATE" '开始挂机'
wait_for "$STATE" '停止挂机' '连接已断开' 'assistant started'
click_text "$STATE" '停止挂机'
wait_for "$STATE" '开始挂机' '连接已断开' 'assistant stopped'
tab "$STATE" log
wait_for "$STATE" '停止挂机（仙侣助手）' '连接已断开' 'live 日志 entries'
lines=$(log_lines)
if [[ "$lines" != 停止挂机（仙侣助手）\|开始挂机（仙侣助手）* ]]; then echo "FAIL: not newest first: $lines"; exit 1; fi
if ! in_tab "$STATE" text 2>/dev/null | grep -qE '[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2} · 系统'; then echo "FAIL: no time/category line"; exit 1; fi
echo "PASS: 开始/停止挂机 logged newest first with time and 系统"
click_text "$STATE" '战斗' '[aria-label=日志分类]'
wait_for "$STATE" '还没有日志' '连接已断开' '战斗 filter empty state'
click_text "$STATE" '系统' '[aria-label=日志分类]'
wait_for "$STATE" '停止挂机（仙侣助手）' '连接已断开' '系统 filter'
click_text "$STATE" '全部' '[aria-label=日志分类]'
wait_for "$STATE" '开始挂机（仙侣助手）' '连接已断开' '全部 filter'
echo "PASS: category chips filter on the server"
page_scrolls "$STATE"
no_csp_violations "$STATE"
in_tab "$STATE" text 2>/dev/null | head -30
