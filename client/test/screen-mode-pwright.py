#!/usr/bin/env python3
"""显示模式 (窗口/全屏) in a real browser (POST-04).

Driven by ``server/crates/server/tests/screen_mode_pwright_e2e.rs`` against a
local test-world server (the movement-interrupts fixture in 杭州城):

1. a fresh page is windowed, and the 显示模式 card says 「当前 窗口」 although
   the stored default is 全屏 (a browser grants fullscreen only to a click);
2. a real click on 全屏 puts ``#game-frame`` in fullscreen, the card says
   「当前 全屏」 and the choice is stored;
3. a real click on 窗口 leaves fullscreen and the card follows;
4. leaving fullscreen outside the game (the browser's Esc, or the page's own
   exit) is picked up from ``fullscreenchange``;
5. a refused request leaves the page windowed, the card on 「当前 窗口」 and
   no page error;
6. 恢复默认 (a real click) returns to the default 全屏.

A browser grants fullscreen only to a focused window. When the real request
in step 2 is refused (for example while the machine's screen is locked), the
report records the browser's own refusal as the real-browser evidence for
step 5, and steps 2-6 then run against an in-page stand-in for the Fullscreen
API (``fullscreenElement`` / ``requestFullscreen`` / ``exitFullscreen`` /
``fullscreenchange``), with ``evidence.mode = "stand-in"``. Every click is
still a real pointer click on the game canvas.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

PASSWORD = "dev"
ACCOUNT = "movement-account"
MAIN = "移动甲"
CITY = "杭州城"
R = "JSON.parse(window.xlqy_render())"
FULLSCREEN = "document.fullscreenElement?.id||''"
WAIT_S = 10.0


def dump(path: Path, value: object) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def page_url(options) -> str:
    query = {
        "locale": "zh",
        "asset-base": options.asset_base.rstrip("/"),
        "ws-url": options.ws_url,
        "server-http-base": options.backend_url.rstrip("/"),
        "account": ACCOUNT,
        "password": PASSWORD,
        "char": MAIN,
        "render-report": "1",
    }
    return options.base_url.rstrip("/") + "/?" + urlencode(query)


def wait_game(browser: GameBrowser) -> None:
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R
        + ";return s.screen==='Game'&&r.hud?.name===" + json.dumps(MAIN, ensure_ascii=False)
        + "&&r.map.name===" + json.dumps(CITY, ensure_ascii=False) + "&&r.map.ready;})()"
    )
    browser.activate()
    browser.ready()


def card(browser: GameBrowser) -> str:
    """The painted text of the 显示模式 card (title and 「当前 …」 value)."""
    return browser.ev(
        "JSON.stringify(" + R + ".ui_trace.nodes.find(n=>n.id==='system.screen')||null)"
    )


def state(browser: GameBrowser) -> dict:
    text = card(browser)
    return {
        "fullscreen_element": browser.ev(FULLSCREEN),
        "card_windowed": "当前 窗口" in text,
        "card_fullscreen": "当前 全屏" in text,
        "stored": browser.ev("localStorage.getItem('xlqy.options')||''"),
    }


def ensure_settings(browser: GameBrowser) -> None:
    """Reopen 系统设置 if an in-game Esc closed it (KmGame::ShowExit)."""
    if not browser.ev(R + ".ui_trace.nodes.some(n=>n.id==='system.screen.fullscreen')"):
        browser.pw("press", "Alt+o")
        browser.wait(R + ".ui_trace.nodes.some(n=>n.id==='system.screen.fullscreen')")


def wait_for(browser: GameBrowser, fullscreen: bool) -> dict:
    """Poll until the page and the card both show `fullscreen`."""
    started = time.monotonic()
    current = state(browser)
    while time.monotonic() - started < WAIT_S:
        ensure_settings(browser)
        current = state(browser)
        page_ok = bool(current["fullscreen_element"]) == fullscreen
        card_ok = current["card_fullscreen"] if fullscreen else current["card_windowed"]
        if page_ok and card_ok:
            break
        time.sleep(0.2)
    current["elapsed_s"] = round(time.monotonic() - started, 2)
    return current


def consistent(current: dict, fullscreen: bool) -> bool:
    if fullscreen:
        return current["fullscreen_element"] == "game-frame" and current["card_fullscreen"]
    return current["fullscreen_element"] == "" and current["card_windowed"]


# Same-shape stand-in for the page Fullscreen API: requests and exits resolve
# and fire `fullscreenchange` the way the browser does; a test can refuse.
STAND_IN = """(()=>{let el=null;const fire=()=>document.dispatchEvent(new Event('fullscreenchange'));
Object.defineProperty(Document.prototype,'fullscreenElement',{configurable:true,get(){return el}});
window.__xlqy_refuse_fullscreen=false;
Element.prototype.requestFullscreen=function(){if(window.__xlqy_refuse_fullscreen)
return Promise.reject(new TypeError('refused by test'));el=this;setTimeout(fire,0);return Promise.resolve()};
Document.prototype.exitFullscreen=function(){if(!el)return Promise.reject(new TypeError('not fullscreen'));
el=null;setTimeout(fire,0);return Promise.resolve()};return true})()"""


def screenshot(browser: GameBrowser, out: Path, name: str) -> str:
    path = out / f"{name}.png"
    browser.pw("screenshot", "--filename", str(path))
    return str(path)


def run(options, main: GameBrowser, evidence: dict) -> dict[str, bool]:
    checks: dict[str, bool] = {}
    main.pw("open", page_url(options))
    wait_game(main)
    main.ev(
        "window.__xlqy_page_errors=[];"
        "window.addEventListener('error',e=>window.__xlqy_page_errors.push(String(e.message)));"
        "window.addEventListener('unhandledrejection',e=>window.__xlqy_page_errors.push(String(e.reason)));true"
    )
    main.pw("press", "Alt+o")
    main.wait(R + ".ui_trace.nodes.some(n=>n.id==='system.screen.fullscreen')")

    # 1. Fresh page: windowed, and the card says so.
    evidence["fresh"] = state(main)
    checks["fresh_page_is_windowed_and_card_says_window"] = consistent(evidence["fresh"], False)
    evidence["screenshot_fresh"] = screenshot(main, options.out, "fresh-windowed")

    # 2. A real click on 全屏, against the browser's own Fullscreen API.
    main.ev(
        "window.__xlqy_fs_probe='';Element.prototype.__xlqy_rf=Element.prototype.requestFullscreen;"
        "Element.prototype.requestFullscreen=function(){const p=this.__xlqy_rf();"
        "p.then(()=>window.__xlqy_fs_probe='granted',e=>window.__xlqy_fs_probe=String(e));return p};true"
    )
    main.click("system.screen.fullscreen")
    real = wait_for(main, True)
    real["browser_answer"] = main.ev("window.__xlqy_fs_probe")
    evidence["real_fullscreen_click"] = real
    evidence["mode"] = "real" if consistent(real, True) else "stand-in"
    if evidence["mode"] == "stand-in":
        # Real-browser evidence for step 5: the browser refused, and the page
        # stayed windowed with an honest card and no page error.
        checks["real_refusal_stays_windowed_with_an_honest_card"] = consistent(real, False)
        checks["real_refusal_raises_no_page_error"] = main.ev("window.__xlqy_page_errors") == []
        evidence["screenshot_real_refusal"] = screenshot(main, options.out, "real-refusal-windowed")
        main.ev(STAND_IN)
        main.click("system.screen.fullscreen")
    evidence["after_fullscreen_click"] = wait_for(main, True)
    checks["fullscreen_click_enters_fullscreen"] = consistent(evidence["after_fullscreen_click"], True)
    checks["fullscreen_choice_is_stored"] = (
        "screen_mode=fullscreen\n" in evidence["after_fullscreen_click"]["stored"])
    evidence["screenshot_fullscreen"] = screenshot(main, options.out, "fullscreen")

    # 3. A real click on 窗口.
    main.click("system.screen.windowed")
    evidence["after_windowed_click"] = wait_for(main, False)
    checks["windowed_click_leaves_fullscreen"] = consistent(evidence["after_windowed_click"], False)

    # 4. Leaving fullscreen outside the game: the browser's Esc first; if the
    # automation key does not reach the browser UI, the page's own exit
    # (the same `fullscreenchange` path).
    main.click("system.screen.fullscreen")
    entered = wait_for(main, True)
    main.pw("press", "Escape")
    by_escape = wait_for(main, False)
    evidence["external_exit"] = {"entered": entered, "after_escape": by_escape}
    if consistent(by_escape, False):
        evidence["external_exit"]["method"] = "Escape"
    else:
        main.ev("document.fullscreenElement?document.exitFullscreen().then(()=>true):true")
        evidence["external_exit"]["method"] = "document.exitFullscreen()"
        evidence["external_exit"]["after_exit"] = wait_for(main, False)
    final = evidence["external_exit"].get("after_exit", by_escape)
    checks["external_exit_updates_the_card"] = consistent(entered, True) and consistent(final, False)
    ensure_settings(main)

    # 5. A refused request.
    main.ev(
        "window.__xlqy_real_request=Element.prototype.requestFullscreen;window.__xlqy_refuse_fullscreen=true;"
        "Element.prototype.requestFullscreen=function(){return Promise.reject(new TypeError('refused by test'))};true"
    )
    main.click("system.screen.fullscreen")
    time.sleep(1.0)
    evidence["refused"] = wait_for(main, False)
    evidence["page_errors"] = main.ev("window.__xlqy_page_errors")
    checks["refused_request_stays_windowed_with_an_honest_card"] = consistent(evidence["refused"], False)
    checks["refused_request_raises_no_page_error"] = evidence["page_errors"] == []
    main.ev("Element.prototype.requestFullscreen=window.__xlqy_real_request;window.__xlqy_refuse_fullscreen=false;true")
    evidence["screenshot_refused"] = screenshot(main, options.out, "refused-windowed")

    # 6. 恢复默认 by a real click: the default 全屏.
    main.click("system.reset")
    evidence["after_reset"] = wait_for(main, True)
    checks["restore_defaults_returns_to_fullscreen"] = consistent(evidence["after_reset"], True)
    evidence["screenshot_reset"] = screenshot(main, options.out, "reset-fullscreen")

    # Leave the dedicated browser windowed.
    main.click("system.screen.windowed")
    evidence["cleanup"] = wait_for(main, False)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    options.out.mkdir(parents=True, exist_ok=True)
    options.work_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {"scenario": "screen-mode-pwright", "status": "running"}
    evidence: dict[str, object] = {}
    try:
        checks = run(options, browser, evidence)
        report.update(checks=checks, passed=all(checks.values()))
        report["status"] = "passed" if report["passed"] else "failed"
    except Exception as error:  # noqa: BLE001 - recorded, then re-raised
        report.update(status="failed", passed=False, error=repr(error))
        raise
    finally:
        report["evidence"] = evidence
        dump(options.out / "report.json", report)
        try:
            browser.ev("document.fullscreenElement?document.exitFullscreen().then(()=>true):true")
        except RuntimeError:
            pass
        try:
            browser.pw("close")
        except RuntimeError:
            pass
    if report["status"] != "passed":
        raise SystemExit(f"screen mode checks failed: {json.dumps(report['checks'], ensure_ascii=False)}")


if __name__ == "__main__":
    main()
