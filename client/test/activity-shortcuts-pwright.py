"""HUD 活动 shortcuts: open the standalone activity hub far from the NPC.

Since 6d0d542a6 the column of buttons beside the minimap opens the modern
activity hub window (`WindowId::ActivityHub`) on the matching tab and asks
the server for `C2sWelfareRequest { Status }`; no 活动大使 dialogue is opened.
This proves the real browser path end to end, starting next to 欧冶子 (far
outside any 活动大使 talk rectangle): a real pointer click on 活动 opens the
hub on 今日日常 with no NPC dialogue, the hub's close button closes it, a real
pointer click on 福利 opens it on 福利签到, and 立即签到 there is granted by
the server (the button gives way to 今日已签), while the character never
moves.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import subprocess
from pathlib import Path
from urllib.parse import urlencode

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
NPC = "活动大使"
CITY = "杭州城"
# The 杭州城 活动大使 the fixture is farthest from is still listed: the
# second one beside the tower return point.
KNOWN_AMBASSADORS = [(10139, 10201)]
HUB_WINDOW = "window.ActivityHub"
HUB_CLOSE = "activity-hub.close"
DAILY_CHEST = "activity-hub.daily.chest.0"
SIGN_IN = "activity-hub.welfare.sign-in"
SHORTCUTS = [
    "hud.activity-shortcuts.activity",
    "hud.v3-shortcuts.farm",
    "hud.v3-shortcuts.workshop",
    "hud.v3-shortcuts.altar",
]
LABELS = ["活动", "打宝", "工坊", "仙坛"]
R = "JSON.parse(window.xlqy_render())"


def dump(path: Path, value: object) -> None:
    path.write_text(
        json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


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


def dialogue_summary(dialogue: dict | None) -> dict | None:
    if not dialogue:
        return None
    return {
        key: dialogue.get(key)
        for key in ("interaction_id", "node_id", "kind", "speaker", "text", "options")
    }


def node(view: dict, identifier: str) -> dict | None:
    return next(
        (n for n in view["ui_trace"]["nodes"] if n["id"] == identifier), None
    )


def rect(view: dict, identifier: str) -> list[float] | None:
    found = node(view, identifier)
    if not found or not found.get("rect"):
        return None
    r = found["rect"]
    return [r["x"] / 100, r["y"] / 100, r["width"] / 100, r["height"] / 100]


def overlaps(a: list[float], b: list[float]) -> bool:
    return a[0] < b[0] + b[2] and b[0] < a[0] + a[2] and a[1] < b[1] + b[3] and b[1] < a[1] + a[3]


def layout(view: dict) -> dict:
    buttons = {identifier: rect(view, identifier) for identifier in SHORTCUTS}
    labels = []
    for identifier in SHORTCUTS:
        found = node(view, identifier) or {}
        labels.append(
            next(
                (p.get("value") for p in found.get("paint", []) if "value" in p),
                None,
            )
        )
    return {
        "buttons": buttons,
        "labels": labels,
        "minimap": rect(view, "hud.minimap"),
        "top_panel": rect(view, "hud.top"),
    }


def click_hud(browser: GameBrowser, identifier: str, actions: list[dict]) -> None:
    """A real pointer hover + left click at the HUD control's centre."""
    browser.activate()
    before = render(browser)
    assert rect(before, identifier), f"missing HUD control {identifier}"
    browser.click(identifier)
    browser.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")
    actions.append(
        {
            "driver": "real-pointer",
            "target": identifier,
            "player": before["player"]["confirmed"],
        }
    )


def hub_state(view: dict) -> dict:
    """What the hub shows: open, which tab's content, and the NPC dialogue."""
    return {
        "open": node(view, HUB_WINDOW) is not None,
        "daily_tab": node(view, DAILY_CHEST) is not None,
        "sign_in_button": node(view, SIGN_IN) is not None,
        "dialogue": dialogue_summary(view.get("dialogue")),
    }


def wait_hub(browser: GameBrowser, backend_url: str, ready) -> dict:
    for _ in range(40):
        state = hub_state(render(browser))
        if ready(state):
            return state
        DAILY.advance(browser, backend_url, 250)
    raise AssertionError({"hub": hub_state(render(browser))})


def far_from_every_ambassador(view: dict, position: list[int]) -> bool:
    visible = [
        (entity["authoritative_world_x"], entity["authoritative_world_y"])
        for entity in view["entities"]
        if entity["kind"] == "npc" and entity["name"] == NPC
    ]
    return all(
        not DAILY.inside_npc_talk_range(
            position, {"authoritative_world_x": x, "authoritative_world_y": y}
        )
        for x, y in visible + KNOWN_AMBASSADORS
    )


def assess(evidence: dict) -> dict[str, bool]:
    shape = evidence["layout"]
    buttons = list(shape["buttons"].values())
    minimap = shape["minimap"]
    start = evidence["start"]
    end = evidence["end"]
    main = evidence["main"]
    closed = evidence["closed"]
    welfare = evidence["welfare"]
    signed = evidence["signed"]
    checks = {
        "six_buttons_rendered": all(buttons) and shape["labels"] == LABELS,
        "buttons_inside_800x600": all(
            b[0] >= 0 and b[0] + b[2] <= 800 and b[1] >= 18 and b[1] + b[3] <= 535
            for b in buttons
        ),
        "buttons_clear_of_minimap": minimap is not None
        and not any(overlaps(b, minimap) for b in buttons),
        "buttons_beside_minimap": minimap is not None
        and all(b[0] + b[2] <= minimap[0] for b in buttons),
        "started_far_from_every_ambassador": start["far"],
        "activity_opened_hub_on_daily": main["open"]
        and main["daily_tab"]
        and main["dialogue"] is None,
        "hub_closed": not closed["open"],
        "welfare_opened_directly": welfare["open"]
        and welfare["sign_in_button"]
        and not welfare["daily_tab"]
        and welfare["dialogue"] is None,
        "signed_in_remotely": signed["open"]
        and not signed["daily_tab"]
        and not signed["sign_in_button"],
        "never_moved": end["map"] == CITY and end["confirmed"] == start["confirmed"],
        "real_pointer_clicks": all(
            row["driver"] == "real-pointer" for row in evidence["actions"]
        )
        and len(evidence["actions"]) >= 4,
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
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists() and not options.out.exists()
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)
    url = build_url(
        options.base_url, options.ws_url, options.backend_url, options.asset_base
    )
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {
        "status": "running",
        "scenario": "activity-shortcuts-pwright",
        "url": url,
        "backend_url": options.backend_url,
        "chrome": chrome,
    }
    actions: list[dict] = []
    evidence: dict[str, object] = {"actions": actions}
    try:
        browser.pw("open", url)
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r="
            + R
            + ";return s.screen==='Game'&&r.hud?.name==="
            + json.dumps(CHARACTER, ensure_ascii=False)
            + ";})()"
        )
        browser.activate()
        browser.ready()
        report["websocket"] = browser.websocket_preflight()
        assert DAILY.post(options.backend_url.rstrip("/") + "/debug/simulation/pause") == 204
        browser.ev("window.xlqy_time('pause');true")
        browser.wait("(()=>{const r=" + R + ";return !!r.ui_trace.nodes.find(n=>n.id==='hud.minimap'&&n.rect);})()")
        view = render(browser)
        assert view["map"]["name"] == CITY
        position = [round(value) for value in view["player"]["confirmed"]]
        evidence["start"] = {
            "confirmed": position,
            "far": far_from_every_ambassador(view, position),
        }
        evidence["layout"] = layout(view)
        browser.pw("screenshot", "--filename", str(options.out / "00-hud.png"))

        click_hud(browser, "hud.activity-shortcuts.activity", actions)
        evidence["main"] = wait_hub(
            browser, options.backend_url, lambda h: h["open"] and h["daily_tab"]
        )
        browser.pw("screenshot", "--filename", str(options.out / "01-hub-daily.png"))
        click_hud(browser, HUB_CLOSE, actions)
        evidence["closed"] = wait_hub(browser, options.backend_url, lambda h: not h["open"])

        click_hud(browser, "hud.activity-shortcuts.activity", actions)
        wait_hub(browser, options.backend_url, lambda h: h["open"])
        click_hud(browser, "activity-hub.tab.welfare", actions)
        evidence["welfare"] = wait_hub(
            browser, options.backend_url, lambda h: h["open"] and h["sign_in_button"]
        )
        browser.pw("screenshot", "--filename", str(options.out / "02-welfare.png"))
        click_hud(browser, SIGN_IN, actions)
        evidence["signed"] = wait_hub(
            browser,
            options.backend_url,
            lambda h: h["open"] and not h["daily_tab"] and not h["sign_in_button"],
        )
        browser.pw("screenshot", "--filename", str(options.out / "03-signed.png"))

        view = render(browser)
        evidence["end"] = {
            "map": view["map"]["name"],
            "confirmed": [round(value) for value in view["player"]["confirmed"]],
        }
        report.update(status="passed", passed=True, checks=assess(evidence), evidence=evidence)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error), evidence=evidence)
        try:
            view = render(browser)
            report["failure_context"] = {
                "session": browser.ev("JSON.parse(window.xlqy_session_state())"),
                "map": view["map"],
                "player": view["player"],
                "dialogue": dialogue_summary(view.get("dialogue")),
                "hud_nodes": [
                    {k: n.get(k) for k in ("id", "visible", "rect")}
                    for n in view["ui_trace"]["nodes"]
                    if n["id"].startswith(
                        ("hud.activity", "hud.minimap", "dialogue", "window.ActivityHub", "activity-hub")
                    )
                ],
                "last_action": view.get("last_action"),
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
