# Shared helpers for the browser smoke scripts (sourced). Drives the headless
# E2E Chromium (tools/e2e/headless-chrome.sh start → pwright --cdp "$xlqy_cdp_url").
# Each tab/state dir keeps its own .pwright/ state.
# Browser E2E: Docker headless Chromium (docs/e2e-headless-chrome.md).
xlqy_e2e_chrome="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/../.." && pwd)/tools/e2e/headless-chrome.sh"
xlqy_cdp_url="${XLQY_CDP_URL:-http://127.0.0.1:9223}"
P=(pwright --cdp "$xlqy_cdp_url")

in_tab() { # <state dir> <pwright args…>
  local dir="$1"; shift
  mkdir -p "$dir" && (cd "$dir" && "${P[@]}" "$@")
}

wait_for() { # <state dir> <text regex> <fail regex> <what> [tries]
  local text
  for _ in $(seq 1 "${5:-80}"); do
    text=$(in_tab "$1" text 2>/dev/null || true)
    if grep -qE "$2" <<<"$text"; then return 0; fi
    if grep -qE "$3" <<<"$text"; then echo "FAIL: $4"; echo "$text" | head -60; exit 1; fi
    sleep 0.25
  done
  echo "FAIL: timed out waiting for $4"; echo "$text" | head -60; exit 1
}

js() { in_tab "$1" eval "$2" >/dev/null 2>&1; }

# Set a React-controlled input (native value setter + input event).
set_field() { # <state dir> <css selector> <value>
  js "$1" "(e => { const proto = e instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype; Object.getOwnPropertyDescriptor(proto, 'value').set.call(e, $(printf '%s' "$3" | jq -Rs .)); e.dispatchEvent(new Event('input', { bubbles: true })); return 1 })(document.querySelector('$2'))"
}

click_text() { # <state dir> <button text> [scope selector]
  js "$1" "[...document.querySelectorAll('${3:-body} button')].find(b => b.textContent.trim() === '$2').click(), 1"
}

tab() { # <state dir> <character|bag|nav|social|assistant|chat|log>
  js "$1" "document.querySelector('[data-tab=$2]').click(), 1"
}

login() { # <state dir> <url> <account> <password>
  in_tab "$1" open "$2" >/dev/null 2>&1
  wait_for "$1" '记住账号' '加载失败' "$1 login form"
  set_field "$1" 'input[name=account]' "$3"
  set_field "$1" 'input[name=password]' "$4"
  js "$1" "document.querySelector('button[name=login]').click(), 1"
  wait_for "$1" '选择角色' '帐号密码有误|不合法|连接已断开' "$1 character select"
  js "$1" "document.querySelector('button[type=submit]').click(), 1"
  wait_for "$1" '网页端在线' '角色已经在线|连接已断开|别处登录' "$1 in-world home"
}

page_scrolls() { # <state dir> — with no modal open the page must not be scroll-locked
  local overflow
  overflow=$(in_tab "$1" eval "getComputedStyle(document.documentElement).overflowY" 2>/dev/null | tail -1 | tr -dc 'a-z')
  if [[ "$overflow" == "hidden" ]]; then echo "FAIL: page is scroll-locked with no modal open"; exit 1; fi
  echo "PASS: page scrolls"
}

no_csp_violations() { # <state dir>
  local count
  count=$(in_tab "$1" eval "document.documentElement.dataset.cspViolations || '0'" 2>/dev/null | tail -1 | tr -dc '0-9')
  if [[ "${count:-0}" != "0" ]]; then echo "FAIL: $count CSP violations"; exit 1; fi
  echo "PASS: no CSP violations"
}
