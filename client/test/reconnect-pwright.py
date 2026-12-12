"""Browser evidence for the automatic reconnect (2026-11-23).

`login` opens the page, checks that 记住用户名 and 记住登录状态 start checked,
logs in through the real login screen and enters the game. `reload` reloads
the page (like reopening it or restarting Electron) and must land back in
the game without the login screen. `watch` then samples the page while the Rust test breaks the link
(server restart, half-open link, crash): it must see the outage, never the
login screen, the small reconnect banner over a still-drawn HUD, and finally
the same character back in game with the reconnect announced. With
`--afk`, `login` also starts the 仙侣助手 (挂机) and `watch` requires it to
be running again after each reconnect (断线续挂).
"""

from __future__ import annotations

import argparse
import json
import subprocess
import time
from pathlib import Path
from urllib.parse import parse_qsl, urlencode, urlsplit, urlunsplit

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

RECONNECTED = "断线重连成功……"
RECONNECTING = "连接中断，正在重连…"

SAMPLE_JS = (
    "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=JSON.parse(window.xlqy_render()),"
    "ids=new Set((r.ui_trace?.nodes||[]).map(n=>n.id));return {"
    "screen:s.screen,status:s.status,account:s.account,"
    "name:r.hud?.name||null,map:r.map?.id||r.map?.name||null,map_ready:r.map?.ready===true,"
    "x:r.player?.x??null,y:r.player?.y??null,"
    "banner:ids.has('screen.reconnect-banner'),standby:ids.has('screen.standby'),"
    "hud:[...ids].some(id=>id.startsWith('hud.')),"
    "afk:r.assistant_status_ui?.run_checkbox_checked===true};})()"
)


def page_url(base: str, ws_url: str, server_http_base: str, asset_base: str) -> str:
    parts = urlsplit(base)
    query = dict(parse_qsl(parts.query, keep_blank_values=True))
    query.update(
        {
            "asset-base": asset_base.rstrip("/"),
            "ws-url": ws_url,
            "server-http-base": server_http_base,
        }
    )
    return urlunsplit((parts.scheme, parts.netloc, parts.path, urlencode(query), parts.fragment))


def sample(browser: GameBrowser) -> dict:
    observed = browser.ev(SAMPLE_JS)
    observed["t"] = round(time.monotonic(), 3)
    return observed


def login(options, browser: GameBrowser) -> dict:
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    browser.pw("open", page_url(options.url, options.ws_url, options.server_http_base, options.asset_base))
    browser.activate()
    browser.websocket_preflight()
    # Start from a device that remembers no login (the profile is shared).
    browser.ev("localStorage.removeItem('xlqy.remembered-login');location.reload();true")
    browser.pw("press", "Shift")
    browser.wait("window.xlqy_ready===true&&JSON.parse(window.xlqy_session_state()).screen==='Login'")
    # The first render export only requests the trace; wait for one.
    browser.wait(
        "(JSON.parse(window.xlqy_render()).ui_trace?.nodes||[])"
        ".some(n=>n.id==='session.login.remember-login')"
    )
    boxes = browser.ev(
        "(()=>{const n=JSON.parse(window.xlqy_render()).ui_trace.nodes,"
        "v=id=>n.find(x=>x.id===id)?.paint?.[0]?.value??null;"
        "return {account:v('session.login.remember'),login:v('session.login.remember-login')};})()"
    )
    assert boxes["account"] == "true" and str(boxes["login"]).endswith(":true"), boxes
    browser.pw("screenshot", "--filename", str(options.out / "0-login-screen.png"))
    # The real login screen, typed key by key (GameBrowser.login reloads).
    browser.click("session.login.clear")
    for identifier, value in [("account", options.account), ("password", "play")]:
        browser.click("session.login." + identifier)
        for character in value:
            browser.pw("press", character)
    browser.click("session.login.submit")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.enter")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    state = sample(browser)
    assert state["screen"] == "Game" and state["name"] == options.character, state
    browser.pw("screenshot", "--filename", str(options.out / "1-in-game.png"))
    if options.afk:
        start_afk(browser)
        state = sample(browser)
        assert state["afk"], state
    return {"status": "passed", "state": state, "remember_boxes": boxes}


def start_afk(browser: GameBrowser) -> None:
    """开始挂机 (Ctrl+K's command) once the session's assistant status is in."""
    browser.wait("JSON.parse(window.xlqy_render()).assistant_status_ui?.can_start===true")
    browser.ev("window.xlqy_cmd('autoplay');true")
    browser.wait("JSON.parse(window.xlqy_render()).assistant_status_ui?.run_checkbox_checked===true")


def reload_page(options, browser: GameBrowser) -> dict:
    browser.ev("location.reload();true")
    samples: list[dict] = []
    deadline = time.monotonic() + options.timeout
    while time.monotonic() < deadline:
        try:
            state = sample(browser)
        except RuntimeError:
            samples.append({"screen": "loading"})
            time.sleep(0.25)
            continue
        state.setdefault("screen", "loading")
        samples.append(state)
        if state["screen"] == "Login" or (
            state["screen"] == "Game" and state.get("map_ready") and state.get("name") == options.character
        ):
            break
        time.sleep(0.25)
    browser.pw("screenshot", "--filename", str(options.out / "reload-resumed.png"))
    screens = sorted({state.get("screen", "loading") for state in samples})
    final = samples[-1]
    problems = []
    if "Login" in screens:
        problems.append("the reloaded page showed the login screen")
    if final.get("screen") != "Game" or final.get("name") != options.character:
        problems.append("the reloaded page did not return to the game")
    return {
        "label": "reload",
        "status": "failed" if problems else "passed",
        "problems": problems,
        "screens_seen": screens,
        "samples": len(samples),
        "final": final,
    }


def watch(options, browser: GameBrowser) -> dict:
    samples: list[dict] = []
    deadline = time.monotonic() + options.timeout
    outage_seen = False
    outage_shot = False
    while time.monotonic() < deadline:
        state = sample(browser)
        state.setdefault("screen", "loading")
        samples.append(state)
        if state["screen"] == "Login":
            break
        if state["screen"] != "Game" or state["status"] == RECONNECTING or state["banner"]:
            outage_seen = True
            if state["banner"] and not outage_shot:
                browser.pw("screenshot", "--filename", str(options.out / f"{options.label}-reconnecting.png"))
                outage_shot = True
        elif (
            outage_seen
            and state["status"] == RECONNECTED
            and state["map_ready"]
            and (state["afk"] or not options.afk)
        ):
            break
        time.sleep(0.25)
    final = samples[-1]
    browser.pw("screenshot", "--filename", str(options.out / f"{options.label}-resumed.png"))
    screens = sorted({state["screen"] for state in samples})
    report = {
        "label": options.label,
        "samples": len(samples),
        "screens_seen": screens,
        "banner_seen": any(state["banner"] for state in samples),
        "banner_with_hud": any(state["banner"] and state["hud"] for state in samples),
        "full_standby_seen": any(state["standby"] for state in samples),
        "outage_seen": outage_seen,
        "outage_seconds": round(
            sum(0.25 for state in samples if state["screen"] != "Game" or state["banner"]), 2
        ),
        "final": final,
        "first": samples[0],
        "afk_before": samples[0]["afk"],
        "afk_after": final["afk"],
    }
    problems = []
    if not outage_seen:
        problems.append("no outage observed")
    if "Login" in screens:
        problems.append("fell back to the login screen")
    if final["screen"] != "Game" or final["status"] != RECONNECTED:
        problems.append("did not resume the game")
    if final["name"] != options.character:
        problems.append("resumed a different character")
    if not report["banner_with_hud"]:
        problems.append("no non-blocking reconnect banner over the HUD")
    if options.afk and not final["afk"]:
        problems.append("the assistant (挂机) did not resume after the reconnect")
    report["status"] = "failed" if problems else "passed"
    report["problems"] = problems
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phase", choices=["login", "watch", "reload"])
    parser.add_argument("--url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--server-http-base", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--account", required=True)
    parser.add_argument("--character", required=True)
    parser.add_argument("--label", default="watch")
    parser.add_argument("--timeout", type=float, default=90.0)
    parser.add_argument("--afk", action="store_true", help="start 挂机 and require it to resume")
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    options.work_dir.mkdir(parents=True, exist_ok=True)
    options.out.mkdir(parents=True, exist_ok=True)
    browser = GameBrowser(options.work_dir)
    try:
        phases = {"login": login, "watch": watch, "reload": reload_page}
        report = phases[options.phase](options, browser)
    except Exception as error:  # noqa: BLE001
        report = {"status": "failed", "error": repr(error)}
        try:
            report["page"] = sample(browser)
            browser.pw("screenshot", "--filename", str(options.out / f"{options.label}-failure.png"))
        except Exception as diagnostic:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic)
    (options.out / f"{options.phase}-{options.label}.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    )
    print(json.dumps(report, ensure_ascii=False))
    if report["status"] != "passed":
        raise SystemExit(1)


if __name__ == "__main__":
    main()
