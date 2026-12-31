"""HUD 活动 shortcuts: the 每日日常 panel and the activity hub, far from the NPC.

The column of buttons beside the minimap (活动 / 打宝 / 工坊 / 仙坛 in 3.0,
`draw_v3_four_capsules`) opens windows without walking to the 活动大使. 活动
opens the activity hub (`WindowId::ActivityHub`); its 今日日常 tab opens the
每日日常 panel (`WindowId::DailyPanel`, docs/design/daily-panel.md) and 福利签到
stays in the hub. This proves the real browser path end
to end, starting next to 欧冶子 (far outside any 活动大使 talk rectangle), with
real pointer clicks only:

- 活动 opens the hub, 今日日常 there the panel on 今日; no NPC dialogue shows although the panel reads
  the 活动大使 page for today's offers;
- 每日任务 shows the five options of the day: 选这个 picks one, 退掉 gives it
  back, 交付 takes ten materials out of the bag once, and one of the three
  自选奖励 arrives in the bag, again without a dialogue; after the third pick
  the other two are closed;
- 领取 on the 每日签到 card is granted by the server and the card turns 已完成;
- 日历 shows the week strip, the time slots and the banner, 说明 a page;
- 福利 opens the hub on 福利签到, which knows the day is signed;
- on the next day there are five open options and a new sign-in;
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
DAILY_TAB = "activity-hub.tab.daily"
PANEL = "daily-panel"
PANEL_CLOSE = "daily-panel.close"
PANEL_SIGN = "daily-panel.card.signin"
TASKS_TAB = "daily-panel.tab.tasks"
REWARD = "强化宝石"
SIGN_IN = "activity-hub.welfare.sign-in"
SHORTCUTS = [
    "hud.activity-shortcuts.activity",
    "hud.v3-shortcuts.farm",
    "hud.v3-shortcuts.workshop",
    "hud.v3-shortcuts.altar",
]
LABELS = ["活动", "打宝", "工坊", "仙坛"]
# The fixture's clock (ambassador-dialogue.world.json) one day later.
NEXT_DAY_MS = 1_788_364_800_000 + 86_400_000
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


def task_rows(nodes: dict) -> list[dict]:
    """The 每日任务 rows: title, progress, place, state and their buttons."""
    rows = []
    for index in range(5):
        identifier = f"{PANEL}.task.{index}"
        if identifier not in nodes:
            continue
        title, progress, place, state = paint_texts(nodes[identifier])
        buttons = {
            name: nodes[f"{identifier}.{name}"].get("interaction")
            for name in ("choose", "deliver", "drop", "go")
            if f"{identifier}.{name}" in nodes
        }
        rows.append(
            {"title": title, "progress": progress, "place": place, "state": state, "buttons": buttons}
        )
    return rows


def bag_count(view: dict, name: str) -> int:
    bag = (view.get("inventory_state") or {}).get("bag") or []
    return sum(item["quantity"] for item in bag if item["name"] == name)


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
        "tasks": task_rows(nodes),
        "reward_buttons": sorted(
            i for i in nodes if i.startswith(PANEL + ".reward.deliver.")
        ),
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
    offered = evidence["tasks_offered"]
    dropped = evidence["tasks_dropped"]
    delivered = evidence["tasks_delivered"]
    rewarded = evidence["tasks_rewarded"]
    hand_in = evidence["hand_in"]
    full = evidence["tasks_full"]
    next_day = evidence["next_day"]
    claimed = evidence["panel_signed"]
    calendar = evidence["panel_calendar"]
    explain = evidence["panel_explain"]
    closed = evidence["closed"]
    welfare = evidence["welfare"]
    checks = {
        "four_buttons_rendered": all(buttons) and shape["labels"] == LABELS,
        "buttons_inside_800x600": all(
            b[0] >= 0 and b[0] + b[2] <= 800 and b[1] >= 18 and b[1] + b[3] <= 535
            for b in buttons
        ),
        "buttons_clear_of_minimap": minimap is not None
        and not any(overlaps(b, minimap) for b in buttons),
        "buttons_beside_minimap": minimap is not None
        and all(b[0] + b[2] <= minimap[0] for b in buttons),
        "started_far_from_every_ambassador": start["far"],
        "activity_opened_the_hub": evidence["hub_opened"]["open"]
        and evidence["hub_opened"]["dialogue"] is None,
        "daily_tab_opened_the_daily_panel": opened["open"]
        and opened["status"]["signin"] == "可领取"
        and "tasks" in opened["status"]
        and "可接取" not in opened["status"].values(),
        "five_options_of_two_kinds": len(offered["tasks"]) == 5
        and all(row["state"] == "open" for row in offered["tasks"]),
        "dropped_pick_is_open_again": dropped["tasks"][hand_in["kill"]]["state"] == "open",
        "hand_in_took_ten_once": hand_in["before"] == 10
        and hand_in["after"] == 0
        and delivered["tasks"][hand_in["index"]]["state"] == "done",
        "finished_task_cannot_be_dropped": not delivered["tasks"][hand_in["index"]]["buttons"],
        "three_rewards_offered": len(delivered["reward_buttons"]) == 3,
        "picked_reward_is_in_the_bag": hand_in["reward_after"] == hand_in["reward_before"] + 2
        and not rewarded["reward_buttons"],
        "three_picks_close_the_other_two": sorted(row["state"] for row in full["tasks"])
        == ["chosen", "chosen", "closed", "closed", "done"]
        and all(
            row["buttons"].get("choose") != "typed_ui_event"
            for row in full["tasks"]
            if row["state"] == "closed"
        ),
        "next_day_starts_anew": [row["state"] for row in next_day["tasks"]] == ["open"] * 5
        and next_day["today"]["status"]["signin"] == "可领取",
        "sign_in_claimed_in_the_panel": claimed["status"]["signin"] == "已完成"
        and PANEL_SIGN + ".action" not in claimed["actions"],
        "calendar_shows_the_week": calendar["days"] == 7
        and len(calendar["slots"]) >= 5
        and bool(calendar["banner"][0]),
        "explainer_shows_a_page": bool(explain["lead"]),
        "panel_stays_inside_its_sheet": all(
            state["inside_sheet"]
            for state in (opened, offered, delivered, claimed, calendar, explain)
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
        and len(evidence["actions"]) >= 12,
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
        evidence["hub_opened"] = wait_hub(browser, backend, lambda h: h["open"])
        click_hud(browser, DAILY_TAB, actions)
        opened = wait_panel(
            browser, backend, lambda p: p["open"] and "signin" in p["cards"] and "tasks" in p["cards"]
        )
        evidence["panel_opened"] = opened
        shot("01-panel.png")

        click_hud(browser, TASKS_TAB, actions)
        offered = wait_panel(browser, backend, lambda p: len(p["tasks"]) == 5)
        evidence["tasks_offered"] = offered
        shot("02-tasks.png")
        kill = next(i for i, row in enumerate(offered["tasks"]) if "击败" in row["title"])
        # The fixture carries ten of every 挖矿 material this character can be asked for.
        carried = {
            item["name"]: item["quantity"] for item in render(browser)["inventory_state"]["bag"]
        }
        index, material = next(
            (i, name)
            for i, row in enumerate(offered["tasks"])
            for name in carried
            if name in row["title"]
        )
        row = f"{PANEL}.task."
        click_hud(browser, f"{row}{kill}.choose", actions)
        wait_panel(browser, backend, lambda p: p["tasks"][kill]["buttons"].get("drop") == "typed_ui_event")
        click_hud(browser, f"{row}{kill}.drop", actions)
        evidence["tasks_dropped"] = wait_panel(
            browser, backend, lambda p: p["tasks"][kill]["buttons"].get("choose") == "typed_ui_event"
        )
        click_hud(browser, f"{row}{index}.choose", actions)
        ready = wait_panel(
            browser, backend,
            lambda p: p["tasks"][index]["buttons"].get("deliver") == "typed_ui_event",
        )
        view = render(browser)
        hand_in = {
            "index": index,
            "kill": kill,
            "material": material,
            "progress": ready["tasks"][index]["progress"],
            "before": bag_count(view, material),
            "reward_before": bag_count(view, REWARD),
        }
        evidence["hand_in"] = hand_in
        click_hud(browser, f"{row}{index}.deliver", actions)
        evidence["tasks_delivered"] = wait_panel(
            browser, backend,
            lambda p: p["tasks"][index]["state"] == "done" and len(p["reward_buttons"]) == 3,
        )
        hand_in["after"] = bag_count(render(browser), material)
        shot("03-delivered.png")
        click_hud(browser, PANEL + ".reward.deliver.0", actions)
        evidence["tasks_rewarded"] = wait_panel(browser, backend, lambda p: not p["reward_buttons"])
        hand_in["reward_after"] = bag_count(render(browser), REWARD)
        for pick in [i for i in range(5) if i != index][:2]:
            click_hud(browser, f"{row}{pick}.choose", actions)
            evidence["tasks_full"] = wait_panel(
                browser, backend, lambda p: p["tasks"][pick]["state"] == "chosen"
            )
        shot("03-three-picked.png")

        click_hud(browser, PANEL + ".tab.today", actions)
        wait_panel(browser, backend, lambda p: PANEL_SIGN + ".action" in p["actions"])
        click_hud(browser, PANEL_SIGN + ".action", actions)
        # A finished card moves to the last page.
        wait_panel(browser, backend, lambda p: "signin" not in p["cards"] or p["status"]["signin"] == "已完成")
        if "signin" not in panel_state(render(browser))["cards"]:
            click_hud(browser, PANEL + ".page.next", actions)
        evidence["panel_signed"] = wait_panel(
            browser, backend, lambda p: p["status"].get("signin") == "已完成"
        )
        shot("04-signed.png")
        click_hud(browser, PANEL + ".tab.calendar", actions)
        evidence["panel_calendar"] = wait_panel(browser, backend, lambda p: p["days"] == 7)
        shot("05-calendar.png")
        click_hud(browser, PANEL + ".tab.explain", actions)
        click_hud(browser, PANEL + ".topic.enhance", actions)
        evidence["panel_explain"] = wait_panel(browser, backend, lambda p: p["lead"])
        shot("06-explain.png")
        click_hud(browser, PANEL_CLOSE, actions)
        evidence["closed"] = wait_panel(browser, backend, lambda p: not p["open"])

        click_hud(browser, "hud.activity-shortcuts.activity", actions)
        wait_hub(browser, options.backend_url, lambda h: h["open"])
        click_hud(browser, "activity-hub.tab.welfare", actions)
        evidence["welfare"] = wait_hub(
            browser, backend, lambda h: h["open"] and not h["daily_tab"] and not h["sign_in_button"]
        )
        shot("07-welfare.png")

        # Midnight: the server's minute tick starts the new day.
        click_hud(browser, "activity-hub.close", actions)
        assert DAILY.post(f"{backend}/debug/simulation/set-unix-ms/{NEXT_DAY_MS}") == 204
        DAILY.advance(browser, backend, 60_000)
        click_hud(browser, "hud.activity-shortcuts.activity", actions)
        wait_hub(browser, backend, lambda h: h["open"])
        click_hud(browser, DAILY_TAB, actions)
        # The panel comes back on the page it was left on; what can be claimed is on the first.
        if "signin" not in wait_panel(browser, backend, lambda p: p["cards"])["cards"]:
            click_hud(browser, PANEL + ".page.prev", actions)
        today = wait_panel(browser, backend, lambda p: "signin" in p["cards"])
        click_hud(browser, TASKS_TAB, actions)
        evidence["next_day"] = {
            "today": today,
            "tasks": wait_panel(
                browser, backend,
                lambda p: [row["state"] for row in p["tasks"]] == ["open"] * 5,
            )["tasks"],
        }
        shot("08-next-day.png")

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
