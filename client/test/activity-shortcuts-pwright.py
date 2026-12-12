"""HUD 活动 shortcuts: the 每日日常 panel and the activity hub, far from the NPC.

The column of buttons beside the minimap opens two remake windows without
walking to the 活动大使: 活动 / 每日 / 日历 open the 每日日常 panel
(`WindowId::DailyPanel`, docs/design/daily-panel.md), 福利 / 周常 / 副本 the
activity hub (`WindowId::ActivityHub`). This proves the real browser path end
to end, starting next to 欧冶子 (far outside any 活动大使 talk rectangle), with
real pointer clicks only:

- 活动 opens the panel on 今日; no NPC dialogue shows although the panel reads
  the 活动大使 page for today's offers;
- 接取 on one card starts that activity, 一键接取 accepts the rest, again
  without a dialogue;
- 领取 on the 每日签到 card is granted by the server and the card turns 已完成;
- 日历 shows the week strip, the time slots and the banner, 说明 a page;
- 福利 opens the hub on 福利签到, which knows the day is signed;
- the character never moves.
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
DAILY_CHEST = "activity-hub.daily.chest.0"
PANEL = "daily-panel"
PANEL_CLOSE = "daily-panel.close"
PANEL_SIGN = "daily-panel.card.signin"
ACCEPT_ALL = "daily-panel.accept-all"
SIGN_IN = "activity-hub.welfare.sign-in"
SHORTCUTS = [
    "hud.activity-shortcuts.activity",
    "hud.activity-shortcuts.daily",
    "hud.activity-shortcuts.welfare",
    "hud.activity-shortcuts.weekly",
    "hud.activity-shortcuts.dungeon",
    "hud.activity-shortcuts.calendar",
]
LABELS = ["活动", "每日", "福利", "周常", "副本", "日历"]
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


def paint_texts(found: dict | None) -> list[str]:
    return [p["value"] for p in (found or {}).get("paint", []) if "value" in p]


def panel_state(view: dict) -> dict:
    """The 每日日常 panel: its cards with their status, calendar and page."""
    nodes = {n["id"]: n for n in view["ui_trace"]["nodes"] if n["id"].startswith(PANEL)}
    cards = {
        identifier.removeprefix(PANEL + ".card."): paint_texts(found)
        for identifier, found in nodes.items()
        if identifier.startswith(PANEL + ".card.") and not identifier.endswith(".action")
    }
    inside = True
    sheet = nodes.get(PANEL, {}).get("rect")
    for found in nodes.values():
        r = found.get("rect")
        if sheet and r:
            inside &= r["x"] >= sheet["x"] and r["y"] >= sheet["y"]
            inside &= r["x"] + r["width"] <= sheet["x"] + sheet["width"]
            inside &= r["y"] + r["height"] <= sheet["y"] + sheet["height"]
    return {
        "open": PANEL in nodes,
        "cards": cards,
        "status": {name: texts[1] for name, texts in cards.items()},
        "actions": sorted(i for i in nodes if i.endswith(".action")),
        "accept_all": (nodes.get(ACCEPT_ALL) or {}).get("interaction"),
        "notice": paint_texts(nodes.get(PANEL + ".notice")),
        "banner": paint_texts(nodes.get(PANEL + ".calendar.banner")),
        "days": sum(i.startswith(PANEL + ".calendar.day.") for i in nodes),
        "slots": [paint_texts(n) for i, n in nodes.items() if i.startswith(PANEL + ".calendar.slot.")],
        "lead": paint_texts(nodes.get(PANEL + ".explain.lead")),
        "inside_sheet": inside,
        "dialogue": dialogue_summary(view.get("dialogue")),
    }


def wait_panel(browser: GameBrowser, backend_url: str, ready) -> dict:
    for _ in range(60):
        state = panel_state(render(browser))
        assert state["dialogue"] is None, {"npc dialogue shown": state["dialogue"]}
        if ready(state):
            return state
        DAILY.advance(browser, backend_url, 250)
    raise AssertionError({"panel": panel_state(render(browser))})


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
    opened = evidence["panel_opened"]
    one = evidence["panel_accepted_one"]
    every = evidence["panel_accepted_all"]
    claimed = evidence["panel_signed"]
    calendar = evidence["panel_calendar"]
    explain = evidence["panel_explain"]
    closed = evidence["closed"]
    welfare = evidence["welfare"]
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
        "activity_opened_the_daily_panel": opened["open"]
        and opened["status"]["signin"] == "可领取"
        and "可接取" in opened["status"].values(),
        "one_activity_accepted_in_the_panel": one["status"][evidence["accepted"]] == "进行中",
        "accept_notice_is_the_panels_own": "完成后自动发奖" in "".join(one["notice"])
        and "完成后自动发奖" in "".join(every["notice"]),
        "accept_all_left_nothing_open": "可接取" not in every["status"].values(),
        "sign_in_claimed_in_the_panel": claimed["status"]["signin"] == "已完成"
        and PANEL_SIGN + ".action" not in claimed["actions"],
        "calendar_shows_the_week": calendar["days"] == 7
        and len(calendar["slots"]) >= 5
        and bool(calendar["banner"][0]),
        "explainer_shows_a_page": bool(explain["lead"]),
        "panel_stays_inside_its_sheet": all(
            state["inside_sheet"] for state in (opened, every, claimed, calendar, explain)
        ),
        "panel_closed": not closed["open"],
        "welfare_opened_directly": welfare["open"]
        and not welfare["daily_tab"]
        and not welfare["sign_in_button"]
        and welfare["dialogue"] is None,
        "never_moved": end["map"] == CITY and end["confirmed"] == start["confirmed"],
        "real_pointer_clicks": all(
            row["driver"] == "real-pointer" for row in evidence["actions"]
        )
        and len(evidence["actions"]) >= 8,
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

        backend = options.backend_url

        def shot(name: str) -> None:
            browser.pw("screenshot", "--filename", str(options.out / name))

        click_hud(browser, "hud.activity-shortcuts.activity", actions)
        opened = wait_panel(
            browser, backend, lambda p: p["open"] and "可接取" in p["status"].values()
            and any(name.startswith("activity.") for name in p["cards"])
        )
        evidence["panel_opened"] = opened
        shot("01-panel.png")
        accepted = next(
            name for name, status in opened["status"].items()
            if name.startswith("activity.") and status == "可接取"
        )
        evidence["accepted"] = accepted
        click_hud(browser, f"{PANEL}.card.{accepted}.action", actions)
        evidence["panel_accepted_one"] = wait_panel(
            browser, backend, lambda p: p["status"].get(accepted) == "进行中" and p["notice"]
            and p["accept_all"] == "typed_ui_event"
        )
        click_hud(browser, ACCEPT_ALL, actions)
        evidence["panel_accepted_all"] = wait_panel(
            browser, backend,
            lambda p: "可接取" not in p["status"].values() and p["accept_all"] == "disabled",
        )
        click_hud(browser, PANEL_SIGN + ".action", actions)
        # A finished card moves to the last page.
        wait_panel(browser, backend, lambda p: "signin" not in p["cards"] or p["status"]["signin"] == "已完成")
        if "signin" not in panel_state(render(browser))["cards"]:
            click_hud(browser, PANEL + ".page.next", actions)
        evidence["panel_signed"] = wait_panel(
            browser, backend, lambda p: p["status"].get("signin") == "已完成"
        )
        shot("02-signed.png")
        click_hud(browser, PANEL + ".tab.calendar", actions)
        evidence["panel_calendar"] = wait_panel(browser, backend, lambda p: p["days"] == 7)
        shot("03-calendar.png")
        click_hud(browser, PANEL + ".tab.explain", actions)
        click_hud(browser, PANEL + ".topic.enhance", actions)
        evidence["panel_explain"] = wait_panel(browser, backend, lambda p: p["lead"])
        shot("04-explain.png")
        click_hud(browser, PANEL_CLOSE, actions)
        evidence["closed"] = wait_panel(browser, backend, lambda p: not p["open"])

        click_hud(browser, "hud.activity-shortcuts.welfare", actions)
        evidence["welfare"] = wait_hub(
            browser, backend, lambda h: h["open"] and not h["daily_tab"] and not h["sign_in_button"]
        )
        shot("05-welfare.png")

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
                        ("hud.activity", "hud.minimap", "dialogue", "window.ActivityHub", "activity-hub", "daily-panel")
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
