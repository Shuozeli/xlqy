#!/usr/bin/env bash
# Browser smoke of the pre-game screens via the dedicated CDP Chrome (~/AGENTS.md).
# Usage: scripts/browser-register-smoke.sh <page URL (MagicDNS)> [pwright state dir]
# Flow: 注册新账号 (password twice) → empty 选择角色 → 创建角色 (道家, 女, name)
# → 确定 → the server enters the world → 网页端在线.
# Only against a local throwaway server (codelabs Codelab 1). Never a real server.
set -euo pipefail
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "$0")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"
URL=${1:?page url}
STATE=${2:-$(mktemp -d)}
ACCOUNT=${SMOKE_ACCOUNT:?new smoke account}
PASSWORD=${SMOKE_PASSWORD:?smoke password}
CHARACTER=${SMOKE_CHARACTER:-网页新人}
source "$(dirname "$0")/smoke-lib.sh"

"$xlqy_e2e_chrome" start >/dev/null
"$xlqy_e2e_chrome" status >/dev/null
in_tab "$STATE" open "$URL" >/dev/null 2>&1
wait_for "$STATE" '记住账号' '加载失败' 'login form'
js "$STATE" "[...document.querySelectorAll('label')].find(l => l.textContent.trim() === '注册新账号').click(), 1"
wait_for "$STATE" '确认密码' '加载失败' 'register form'
set_field "$STATE" 'input[name=account]' "$ACCOUNT"
set_field "$STATE" 'input[name=password]' "$PASSWORD"
set_field "$STATE" 'input[name=qq]' "${SMOKE_REGISTRATION_CONTACT:-12345}"
set_field "$STATE" 'input[name=password-repeat]' "$PASSWORD"
js "$STATE" "document.querySelector('button[name=register]').click(), 1"
wait_for "$STATE" '这个账号还没有角色' '该帐号已经存在|不合法|密码不能为空|连接已断开' 'empty character list'
echo "PASS: registered $ACCOUNT"
js "$STATE" "document.querySelector('button[name=create-character]').click(), 1"
wait_for "$STATE" '门派' '连接已断开' 'create screen'
js "$STATE" "document.querySelectorAll('input[name=profession]')[2].click(), 1"
js "$STATE" "document.querySelectorAll('input[name=gender]')[1].click(), 1"
set_field "$STATE" 'input[name=character-name]' "$CHARACTER"
wait_for "$STATE" '将创建：道士女' '连接已断开' 'archetype choice'
js "$STATE" "document.querySelector('form button[type=submit]').click(), 1"
wait_for "$STATE" '网页端在线' '角色名称不合法|已经存在|连接已断开' 'in-world home'
echo "PASS: created $CHARACTER and entered the world"
page_scrolls "$STATE"
no_csp_violations "$STATE"
in_tab "$STATE" text 2>/dev/null | head -20
