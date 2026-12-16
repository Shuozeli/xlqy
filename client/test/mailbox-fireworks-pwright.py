"""邮箱 + 过关烟花 on the desktop/web client, in a real browser.

The debug routes stand in for an activity dungeon (`docs/mailbox.md`,
`docs/stage-clear-fireworks.md`): a cleared 御风台 checkpoint plays the
fireworks with its banner over the world, the show never blocks the HUD (a
real pointer click on the 邮箱 button lands while it plays), it ends after its
time, and the finale plays with the grade banner. The run's reward then
arrives by mail: the HUD envelope switches to the "mail" icon with a count
badge, a real click opens the 邮箱 window, the mail shows its attachments,
领取 puts them in the bag and the purse, and the envelope goes quiet again.

Last, the mailbox status that every login sends must also cross a slow link:
with a new mail waiting, the harness drops the WebSocket twice, once on the
plain link and once with DevTools throttling the page (300 ms latency,
32 KB/s down, 16 KB/s up). The client must reconnect into the game both
times without the login screen, the throttled reconnect must take at least
one added latency longer (Chrome delays the WebSocket handshake by the
latency and the frames by the throughput, so the throttle reached the
socket), and the envelope must still show the waiting mail.

Client time is paused and advanced by the harness until the slow-link step,
so the fireworks and mail steps are deterministic. The browser is the headless Chromium of
`tools/e2e/headless-chrome.sh` (or `XLQY_CDP_URL`); this script opens no window.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import subprocess
from pathlib import Path
from urllib.parse import urlencode, urlsplit

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

DAILY_PATH = Path(__file__).with_name("daily-loop-first-pwright.py")
DAILY_SPEC = importlib.util.spec_from_file_location("daily_loop_pwright", DAILY_PATH)
assert DAILY_SPEC is not None and DAILY_SPEC.loader is not None
DAILY = importlib.util.module_from_spec(DAILY_SPEC)
DAILY_SPEC.loader.exec_module(DAILY)

ACCOUNT = "ambassador-account"
PASSWORD = "dev"
CHARACTER = "活动大使甲"
CITY = "杭州城"
BUTTON = "hud.mailbox"
BADGE = "hud.mailbox.badge"
FIREWORKS = "hud.fireworks"
BANNER = "hud.fireworks.banner"
WINDOW = "mailbox"
CLAIM = "mailbox.claim"
CLOSE = "mailbox.close"
ITEM = "坐骑灵羽"
MAIL_TITLE = "御风台（普通）通关奖励"
CHECKPOINT = "通过第2个检查点（2/4）"
FINALE = "御风台通关！评分S"
SECOND_MAIL = "灵兽谷（第1层）通关奖励"
R = "JSON.parse(window.xlqy_render())"
RECONNECTED = "断线重连成功……"
# A poor mobile link: DevTools latency is added per request and per frame
# burst, throughput is in bytes per second.
SLOW_LINK = {"latency": 300, "downloadThroughput": 32 * 1024, "uploadThroughput": 16 * 1024}
PLAIN_LINK = {"latency": 0, "downloadThroughput": -1, "uploadThroughput": -1}

# One raw DevTools session on the task's own tab (Node's built-in WebSocket):
# set the network conditions, drop the game socket with the debug-only
# `xlqy_disconnect`, sample until the client is back in game, then restore an
# unthrottled link. Prints one JSON line.
RECONNECT_JS = r"""
const socket = new WebSocket(process.env.XLQY_PAGE_WS);
const pending = new Map();
let next = 0;
socket.onmessage = (event) => {
  const message = JSON.parse(event.data);
  const waiter = pending.get(message.id);
  if (!waiter) return;
  pending.delete(message.id);
  message.error ? waiter.reject(new Error(JSON.stringify(message.error))) : waiter.resolve(message.result);
};
const send = (method, params = {}) => new Promise((resolve, reject) => {
  const id = ++next;
  pending.set(id, { resolve, reject });
  socket.send(JSON.stringify({ id, method, params }));
});
const value = async (expression) =>
  (await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.value;
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
const link = JSON.parse(process.env.XLQY_LINK);
await send("Network.enable");
await send("Network.emulateNetworkConditions", { offline: false, ...link });
const sample = `(()=>{const s=JSON.parse(window.xlqy_session_state()),r=JSON.parse(window.xlqy_render()),
  ids=new Set((r.ui_trace?.nodes||[]).map(n=>n.id));
  return {screen:s.screen,status:s.status,name:r.hud?.name||null,map_ready:r.map?.ready===true,
  login:ids.has('login')||s.screen==='Login'};})()`;
const started = Date.now();
await value("window.xlqy_disconnect();true");
const screens = new Set();
let outage = false;
let final = null;
while (Date.now() - started < Number(process.env.XLQY_TIMEOUT_MS)) {
  const state = await value(sample);
  screens.add(state.screen);
  if (state.screen !== "Game" || state.status !== process.env.XLQY_RECONNECTED || !state.map_ready) {
    outage = true;
  } else if (outage) {
    final = state;
    break;
  }
  await sleep(100);
}
const elapsed_ms = Date.now() - started;
await send("Network.emulateNetworkConditions", { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
socket.close();
console.log(JSON.stringify({ link, outage, elapsed_ms, screens: [...screens].sort(), final }));
"""


def dump(path: Path, value: object) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def build_url(base_url: str, ws_url: str, backend_url: str, asset_base: str) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            "asset-base": asset_base.rstrip("/"),
            "account": ACCOUNT,
            "password": PASSWORD,
            "char": CHARACTER,
            "profession": "2",
            "debug-simulation": "1",
            "ws-url": ws_url,
            "server-http-base": backend_url.rstrip("/"),
        }
    )


def render(browser: GameBrowser) -> dict:
    return browser.ev(R)


def node(view: dict, identifier: str) -> dict | None:
    return next((n for n in view["ui_trace"]["nodes"] if n["id"] == identifier), None)


def nodes(view: dict, prefix: str) -> list[dict]:
    return [n for n in view["ui_trace"]["nodes"] if n["id"].startswith(prefix)]


def texts(found: dict | None) -> list[str]:
    return [p["value"] for p in (found or {}).get("paint", []) if "value" in p]


def images(found: dict | None) -> list[str]:
    return [p["asset_id"] for p in (found or {}).get("paint", []) if "asset_id" in p]


def rect(found: dict | None) -> list[float] | None:
    if not found or not found.get("rect"):
        return None
    r = found["rect"]
    return [r["x"] / 100, r["y"] / 100, r["width"] / 100, r["height"] / 100]


def bag(view: dict, name: str) -> int:
    return sum(item["quantity"] for item in view["inventory_state"]["bag"] if item["name"] == name)


def envelope(view: dict) -> dict:
    button = node(view, BUTTON)
    return {
        "drawn": rect(button) is not None,
        "icon": images(button),
        "label": texts(button),
        "badge": texts(node(view, BADGE)),
    }


def show(view: dict) -> dict:
    return {
        "playing": node(view, FIREWORKS) is not None,
        "area": rect(node(view, FIREWORKS)),
        "banner": texts(node(view, BANNER)),
    }


def mailbox_window(view: dict) -> dict:
    return {
        "open": node(view, WINDOW) is not None,
        "rows": [n["id"] for n in nodes(view, "mailbox.row.") if n.get("rect")],
        "row_text": [t for n in nodes(view, "mailbox.row.") for t in texts(n)],
        "title": [t for n in nodes(view, "mailbox.detail.title") for t in texts(n)],
        "rewards": [t for n in nodes(view, "mailbox.detail.reward.") for t in texts(n)],
        "claim": node(view, CLAIM) is not None,
        "notice": texts(node(view, "mailbox.notice")),
    }


def post(backend_url: str, route: str, params: dict[str, object]) -> int:
    return DAILY.post(backend_url.rstrip("/") + "/debug/simulation/" + route, params)


def until(browser: GameBrowser, backend_url: str, probe, ready, steps: int = 40, step_ms: int = 100) -> dict:
    """Advance server and client time in small steps until `ready(probe(view))`."""
    for _ in range(steps):
        state = probe(render(browser))
        if ready(state):
            return state
        DAILY.advance(browser, backend_url, step_ms)
    raise AssertionError({"last": probe(render(browser))})


def reconnect(browser: GameBrowser, cdp: str, link: dict[str, int], timeout_ms: int = 90_000) -> dict:
    """Drop the game socket under `link` and report how the client came back."""
    state = json.loads((Path(browser.work_dir) / ".pwright/state.json").read_text())
    target = state.get("target_id")  # the DevTools target; `active_tab` is Pwright's own label
    if not target:
        raise RuntimeError("no Pwright tab to throttle")
    page_ws = f"ws://{urlsplit(cdp).netloc}/devtools/page/{target}"
    completed = subprocess.run(
        ["node", "--input-type=module", "--eval", RECONNECT_JS],
        env={
            **os.environ,
            "XLQY_PAGE_WS": page_ws,
            "XLQY_LINK": json.dumps(link),
            "XLQY_RECONNECTED": RECONNECTED,
            "XLQY_TIMEOUT_MS": str(timeout_ms),
        },
        text=True,
        capture_output=True,
        timeout=timeout_ms / 1000 + 30,
        check=False,
    )
    if completed.returncode != 0:
        raise RuntimeError(f"reconnect probe failed:\n{completed.stdout}\n{completed.stderr}")
    return json.loads(completed.stdout.strip().splitlines()[-1])


def click(browser: GameBrowser, identifier: str, actions: list[dict]) -> None:
    browser.activate()
    browser.click(identifier)
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")
    actions.append({"driver": "real-pointer", "target": identifier})


def reconnected(run: dict) -> bool:
    final = run.get("final") or {}
    return (
        run["outage"]
        and "Login" not in run["screens"]
        and final.get("screen") == "Game"
        and final.get("status") == RECONNECTED
        and final.get("name") == CHARACTER
        and final.get("map_ready") is True
    )


def assess(e: dict) -> dict[str, bool]:
    checks = {
        "quiet_envelope_before_mail": e["quiet"]["drawn"]
        and e["quiet"]["icon"] == ["mailbox-empty"]
        and e["quiet"]["badge"] == [],
        "checkpoint_plays_fireworks_with_banner": e["checkpoint"]["playing"]
        and e["checkpoint"]["area"] == [0.0, 0.0, 800.0, 600.0]
        and e["checkpoint"]["banner"] == [CHECKPOINT],
        "fireworks_never_block_the_hud": e["through"]["open"],
        "fireworks_end_after_their_time": not e["checkpoint_done"]["playing"],
        "finale_plays_with_grade_banner": e["finale"]["playing"] and e["finale"]["banner"] == [FINALE],
        "finale_ends": not e["finale_done"]["playing"],
        "reward_mail_lights_the_envelope": e["mail"]["icon"] == ["mailbox-full"]
        and e["mail"]["badge"] == ["1"],
        "window_lists_the_mail": e["listed"]["open"] and len(e["listed"]["rows"]) == 1
        and any(MAIL_TITLE in t for t in e["listed"]["row_text"]),
        "detail_shows_attachments": any(ITEM in t for t in e["detail"]["rewards"]) and e["detail"]["claim"],
        "claim_fills_bag_and_purse": e["claimed"]["bag"] == e["before"]["bag"] + 4
        and e["claimed"]["gold"] == e["before"]["gold"] + 50000,
        "claim_reports_success": any("领取成功" in t for t in e["claimed"]["notice"]),
        "envelope_quiet_after_claim": e["calm"]["icon"] == ["mailbox-empty"] and e["calm"]["badge"] == [],
        "window_closed": not e["closed"]["open"],
        "real_pointer_clicks": all(a["driver"] == "real-pointer" for a in e["actions"]) and len(e["actions"]) >= 5,
        "plain_reconnect_returns_to_game": reconnected(e["plain"]),
        "slow_link_reconnect_returns_to_game": reconnected(e["slow"]),
        # The handshake alone waits one latency: the throttle reached the socket.
        "slow_link_throttle_reached_the_socket": e["slow"]["elapsed_ms"]
        >= e["plain"]["elapsed_ms"] + SLOW_LINK["latency"],
        "waiting_mail_survives_slow_reconnect": e["after_slow"]["icon"] == ["mailbox-full"]
        and e["after_slow"]["badge"] == ["1"],
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--cdp", default=os.environ.get("XLQY_CDP_URL", "http://127.0.0.1:9223"))
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists() and not options.out.exists()
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)
    backend = options.backend_url
    url = build_url(options.base_url, options.ws_url, backend, options.asset_base)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir, cdp=options.cdp)
    report: dict[str, object] = {
        "status": "running",
        "scenario": "mailbox-fireworks-pwright",
        "url": url,
        "chrome": chrome,
    }
    actions: list[dict] = []
    e: dict[str, object] = {"actions": actions}
    try:
        browser.pw("open", url)
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R
            + ";return s.screen==='Game'&&r.hud?.name===" + json.dumps(CHARACTER, ensure_ascii=False) + ";})()"
        )
        browser.activate()
        browser.ready()
        report["websocket"] = browser.websocket_preflight()
        assert DAILY.post(backend.rstrip("/") + "/debug/simulation/pause") == 204
        browser.ev("window.xlqy_time('pause');true")
        browser.wait("(()=>{const r=" + R + ";return !!r.ui_trace.nodes.find(n=>n.id==='hud.mailbox'&&n.rect);})()")
        view = render(browser)
        assert view["map"]["name"] == CITY, view["map"]["name"]
        e["quiet"] = envelope(view)
        browser.pw("screenshot", "--filename", str(options.out / "00-quiet.png"))

        # A cleared checkpoint: fireworks + banner over the world.
        assert post(backend, "stage/clear", {"map": CITY, "activity": 2, "stage": 2, "stages": 4, "title": CHECKPOINT}) == 204
        e["checkpoint"] = until(browser, backend, show, lambda s: s["playing"] and s["banner"])
        DAILY.advance(browser, backend, 600)
        browser.pw("screenshot", "--filename", str(options.out / "01-checkpoint.png"))
        # The show is click-through: the 邮箱 button under it still opens the window.
        click(browser, BUTTON, actions)
        e["through"] = until(browser, backend, mailbox_window, lambda w: w["open"])
        click(browser, CLOSE, actions)
        until(browser, backend, mailbox_window, lambda w: not w["open"])
        e["checkpoint_done"] = until(browser, backend, show, lambda s: not s["playing"], steps=20, step_ms=250)

        # The whole run is cleared: the finale.
        assert post(backend, "stage/clear", {"map": CITY, "activity": 2, "stage": 4, "stages": 4, "finished": "true", "title": FINALE}) == 204
        e["finale"] = until(browser, backend, show, lambda s: s["playing"] and s["banner"])
        DAILY.advance(browser, backend, 900)
        browser.pw("screenshot", "--filename", str(options.out / "02-finale.png"))
        e["finale_done"] = until(browser, backend, show, lambda s: not s["playing"], steps=30, step_ms=250)

        # The run's reward arrives by mail.
        view = render(browser)
        e["before"] = {"bag": bag(view, ITEM), "gold": view["hud"]["gold"]}
        assert post(backend, "mailbox/send", {"name": CHARACTER, "title": MAIL_TITLE, "item": ITEM, "count": 4, "gold": 50000}) == 204
        e["mail"] = until(browser, backend, envelope, lambda v: v["icon"] == ["mailbox-full"] and v["badge"])
        browser.pw("screenshot", "--filename", str(options.out / "03-mail.png"))

        click(browser, BUTTON, actions)
        e["listed"] = until(browser, backend, mailbox_window, lambda w: w["open"] and w["rows"])
        click(browser, e["listed"]["rows"][0], actions)
        e["detail"] = until(browser, backend, mailbox_window, lambda w: w["rewards"] and w["claim"])
        browser.pw("screenshot", "--filename", str(options.out / "04-detail.png"))
        click(browser, CLAIM, actions)
        until(browser, backend, lambda v: bag(v, ITEM), lambda n: n == e["before"]["bag"] + 4)
        view = render(browser)
        e["claimed"] = {"bag": bag(view, ITEM), "gold": view["hud"]["gold"], "notice": mailbox_window(view)["notice"]}
        browser.pw("screenshot", "--filename", str(options.out / "05-claimed.png"))
        e["calm"] = until(browser, backend, envelope, lambda v: v["icon"] == ["mailbox-empty"])
        click(browser, CLOSE, actions)
        e["closed"] = until(browser, backend, mailbox_window, lambda w: not w["open"])

        # Slow link: the login sequence (with the mailbox status) on a poor link.
        assert post(backend, "mailbox/send", {"name": CHARACTER, "title": SECOND_MAIL, "item": ITEM, "count": 1, "gold": 0}) == 204
        until(browser, backend, envelope, lambda v: v["icon"] == ["mailbox-full"] and v["badge"] == ["1"])
        assert DAILY.post(backend.rstrip("/") + "/debug/simulation/resume") == 204
        browser.ev("window.xlqy_time('resume');true")
        e["plain"] = reconnect(browser, options.cdp, PLAIN_LINK)
        e["slow"] = reconnect(browser, options.cdp, SLOW_LINK)
        browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")
        e["after_slow"] = envelope(render(browser))
        browser.pw("screenshot", "--filename", str(options.out / "06-slow-link-reconnected.png"))
        report.update(status="passed", passed=True, checks=assess(e), evidence=e)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error), evidence=e)
        try:
            view = render(browser)
            report["failure_context"] = {
                "session": browser.ev("JSON.parse(window.xlqy_session_state())"),
                "map": view["map"].get("name"),
                "nodes": [
                    {k: n.get(k) for k in ("id", "rect", "paint")}
                    for n in view["ui_trace"]["nodes"]
                    if n["id"].startswith(("hud.mailbox", "hud.fireworks", "mailbox"))
                ],
            }
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except RuntimeError as diagnostic_error:
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        dump(options.out / "report.json", report)
        try:
            browser.pw("close")
        except RuntimeError as cleanup_error:
            report.update(status="failed", passed=False, cleanup_error=repr(cleanup_error))
            dump(options.out / "report.json", report)


if __name__ == "__main__":
    main()
