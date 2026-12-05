"""Real-time walking with interruptions through Pwright: never stuck.

Regression for the 2026-11-18 "stuck until reload" report: talking to the
second 杭州城 活动大使 (10139,10201) or 欧冶子 (9579,10951) from a distance and
then walking elsewhere could leave the character standing while the client
still believed it was moving (or the server held another position) until the
page was reloaded.

The clocks run in real time (no simulation pause), like a player. Every
scenario ends with a ground walk that must arrive, and then the client's
prediction, its server-confirmed position and an observer client's view of
the server position must agree. Scenarios:

1. walk, and click 欧冶子 mid-walk (real pointer) -> dialogue, close, walk;
2. walk, and click the second 活动大使 mid-walk (``clickid``, the pointer's
   DoWithObject path) -> dialogue, close, walk;
3. approach 欧冶子, click the 活动大使 mid-approach -> the last NPC talks;
4. approach the 活动大使, click the ground mid-approach -> no dialogue, the
   character goes to the ground point;
5. rapid alternation of NPC / ground clicks;
6. leave the game (退出游戏), log in again in the same page with the other
   character, open the 角色 window with Alt+A and with ``window 角色``: it must
   show the new character, not the previous one;
7. walk into the 天目山 portal and click the ground right after the map
   change; the character must walk on the new map; a page reload (server
   truth) must spawn it where the client last confirmed it.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import math
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

DAILY_PATH = Path(__file__).with_name("daily-loop-first-pwright.py")
DAILY_SPEC = importlib.util.spec_from_file_location("daily_loop_pwright", DAILY_PATH)
assert DAILY_SPEC is not None and DAILY_SPEC.loader is not None
DAILY = importlib.util.module_from_spec(DAILY_SPEC)
DAILY_SPEC.loader.exec_module(DAILY)

PASSWORD = "dev"
ACCOUNT = "movement-account"
MAIN = "移动甲"
SECOND = "移动乙"
OBSERVER_ACCOUNT = "movement-observer"
OBSERVER = "移动观察"
FAR_OBSERVER_ACCOUNT = "movement-far-observer"
FAR_OBSERVER = "天目观察"
CITY = "杭州城"
DESTINATION = "天目山"
AMBASSADOR = "活动大使"
SECOND_AMBASSADOR = (10139, 10201)
OUYEZI = "欧冶子"
OUYEZI_AT = (9579, 10951)
OUYEZI_OPTIONS_PREFIX = "强化装备"
# Since 2026-11-28 a click on 欧冶子 opens the 神兵工坊 window at once (the
# client bridges the old 强化装备 dialogue); it captures the pointer until it
# is closed with its own button.
WORKSHOP = "equipment-workshop"
WORKSHOP_CLOSE = "workshop.close"
# Ground points. The observer stands at (10144,10420); points 4-6 are in its
# view so it can report the server position of 移动甲.
# (10144, 10900) now lies in an obstacle cell of 杭州城's static grid: source
# FindPath falls back to the nearest reachable centre, (10144, 10672), and a
# walk from that centre finds no path at all (server and client agree).
FAR_SOUTH_EAST = (10144, 10672)
NEAR_OBSERVER = [(10144, 10480), (10000, 10460), (10260, 10380)]
PORTAL_AT = (385, 314)
ARRIVAL_BUDGET_S = 40.0
DIALOGUE_BUDGET_S = 40.0
STUCK_S = 3.0
ARRIVAL_TOLERANCE = 24.0
# A pointer click lands on the cell under the cursor, which the logical
# viewport estimate can miss by up to one 32 px cell row.
POINTER_ARRIVAL_TOLERANCE = 48.0
# A click on a moving camera (mid-approach) lands where the camera is when the
# pointer arrives, not where it was when the spot was computed; on a loaded
# machine that is a few cells further along. The arrival check uses the
# destination the client recorded, as long as it stays within this limit or
# within how far the camera moved by the time the landing was seen.
POINTER_DRIFT_LIMIT = 128.0
LANDING_BUDGET_S = 2.0
AGREEMENT_TOLERANCE = 2.0
R = "JSON.parse(window.xlqy_render())"
# Animation frames the page paints in 400 ms (a stalled page paints none, and
# then its render report cannot change either).
FRAMES_JS = (
    "new Promise(r=>{let n=0;const t0=performance.now();"
    "const f=()=>{n++;if(performance.now()-t0<400)requestAnimationFrame(f);else r(n);};"
    "requestAnimationFrame(f);setTimeout(()=>r(n),1000);})"
)


def dump(path: Path, value: object) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def page_url(options, account: str, character: str | None) -> str:
    query = {
        "locale": "zh",
        "asset-base": options.asset_base.rstrip("/"),
        "debug-simulation": "1",
        "ws-url": options.ws_url,
        "server-http-base": options.backend_url.rstrip("/"),
        "account": account,
        "password": PASSWORD,
    }
    if character:
        query["char"] = character
    return options.base_url.rstrip("/") + "/?" + urlencode(query)


def render(browser: GameBrowser) -> dict:
    return browser.ev(R)


def distance(a, b) -> float:
    return math.hypot(a[0] - b[0], a[1] - b[1])


def wait_game(browser: GameBrowser, name: str, map_name: str) -> None:
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R
        + ";return s.screen==='Game'&&r.hud?.name===" + json.dumps(name, ensure_ascii=False)
        + "&&r.map.name===" + json.dumps(map_name, ensure_ascii=False) + "&&r.map.ready;})()"
    )
    browser.activate()
    browser.ready()


def logical_to_page(browser: GameBrowser, x: float, y: float) -> tuple[int, int]:
    return tuple(browser.ev(
        "(()=>{const c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);"
        f"return [Math.round(c.left+(c.width-800*s)/2+{x}*s),"
        f"Math.round(c.top+(c.height-600*s)/2+{y}*s)];}})()"
    ))


def camera(view: dict) -> tuple[float, float]:
    """The view centre (world): screen_x = world_x - camera_x for entities."""
    for entity in view["entities"]:
        if entity.get("screen_x") is not None:
            return (
                entity["world_x"] - entity["screen_x"],
                entity["world_y"] - entity["screen_y"],
            )
    return tuple(view["player"]["predicted"])


def on_screen(view: dict, at) -> tuple[float, float] | None:
    cx, cy = camera(view)
    lx, ly = 400 + at[0] - cx, 300 + at[1] - cy
    # Keep clear of the HUD (bottom bar, minimap corner) and the edges.
    if 40 <= lx <= 760 and 60 <= ly <= 470:
        return lx, ly
    return None


def click_ground(browser: GameBrowser, at) -> dict:
    """A real pointer click on the ground; falls back to ``walk`` off-screen."""
    view = render(browser)
    spot = on_screen(view, at)
    if spot is None:
        browser.ev("window.xlqy_cmd(" + json.dumps(f"walk {at[0]} {at[1]}") + ");true")
        return {"driver": "xlqy_cmd walk", "at": list(at)}
    browser.activate()
    before = view["player"].get("last_navigation_request")
    x, y = logical_to_page(browser, *spot)
    browser.pw("click-at", str(x), str(y))
    click = {"driver": "real-pointer", "at": list(at), "logical": list(spot)}
    # Where the click landed: the client's latest navigation destination.
    started = time.monotonic()
    while time.monotonic() - started < LANDING_BUDGET_S:
        now = render(browser)
        landed = now["player"].get("last_navigation_request")
        if landed is not None and landed != before:
            click["landed"] = landed
            click["camera_shift"] = round(distance(camera(view), camera(now)), 1)
            break
        time.sleep(0.1)
    return click


def npc(view: dict, name: str, near) -> dict | None:
    matches = [e for e in view["entities"] if e["kind"] == "npc" and e["name"] == name]
    if not matches:
        return None
    return min(matches, key=lambda e: distance((e["world_x"], e["world_y"]), near))


def click_npc(browser: GameBrowser, name: str, near, prefer_pointer: bool = True) -> dict:
    view = render(browser)
    target = npc(view, name, near)
    assert target, f"{name} not visible from {view['player']['predicted']}"
    spot = on_screen(view, (target["world_x"], target["world_y"] - 30)) if prefer_pointer else None
    if spot is None:
        browser.ev("window.xlqy_cmd(" + json.dumps("clickid " + target["id"]) + ");true")
        driver = "xlqy_cmd clickid"
    else:
        browser.activate()
        x, y = logical_to_page(browser, *spot)
        browser.pw("click-at", str(x), str(y))
        driver = "real-pointer"
    return {"driver": driver, "npc": name, "id": target["id"],
            "at": [target["world_x"], target["world_y"]],
            "from": view["player"]["predicted"]}


class Motion:
    """Samples the player and flags a stall: moving state without progress."""

    def __init__(self) -> None:
        self.samples: list[dict] = []
        self.stalls: list[dict] = []
        # The browser painted no frame: not a movement stall (the game loop
        # did not run), recorded separately and the tab re-activated.
        self.frame_stalls: list[dict] = []

    def sample(self, browser: GameBrowser) -> dict:
        view = browser.ev(
            "(()=>{const r=" + R + ";return {player:r.player,"
            "visibility:document.visibilityState,focused:document.hasFocus()};})()"
        )
        player = view["player"]
        now = time.monotonic()
        row = {
            "visibility": view["visibility"],
            "focused": view["focused"],
            "t": round(now, 2),
            "predicted": [round(v, 1) for v in player["predicted"]],
            "confirmed": [round(v, 1) for v in player["confirmed"]],
            "moving": player["moving"],
            "run_active": player["run_active"],
            "path_waiting": player["path_waiting"],
            "waypoints": player["waypoints_remaining"],
            "gap": round(player["prediction_gap"], 1),
        }
        self.samples.append(row)
        if row["visibility"] != "visible":
            # Another tab of the shared Chrome took the foreground: a hidden
            # page paints no frames, so bring ours back (recorded, not a stall).
            self.frame_stalls.append({**row, "frames": 0, "reason": "hidden"})
            browser.activate()
        busy = row["moving"] or row["run_active"] or row["path_waiting"] or row["waypoints"]
        if busy and row["visibility"] == "visible":
            window = [s for s in self.samples if now - s["t"] <= STUCK_S]
            if (
                window and now - window[0]["t"] >= STUCK_S - 0.3
                and all(s["moving"] or s["run_active"] or s["path_waiting"] or s["waypoints"] for s in window)
                and distance(window[0]["predicted"], row["predicted"]) < 1
                and distance(window[0]["confirmed"], row["confirmed"]) < 1
            ):
                frames = browser.ev(FRAMES_JS)
                if frames < 2:
                    self.frame_stalls.append({**row, "frames": frames})
                    browser.activate()
                else:
                    self.stalls.append({**row, "frames": frames})
        return row


def settled(row: dict) -> bool:
    return (
        not row["moving"] and not row["run_active"] and not row["path_waiting"]
        and row["waypoints"] == 0 and row["gap"] < 1
    )


def arrival_goal(click: dict, at) -> tuple[float, float]:
    """Where a click should take the player: the recorded landing when the
    camera's drift explains it, else the clicked spot."""
    landed = click.get("landed")
    if landed is None:
        return at
    limit = max(POINTER_DRIFT_LIMIT, click.get("camera_shift", 0.0) + POINTER_ARRIVAL_TOLERANCE)
    return landed if distance(landed, at) <= limit else at


def walk_and_arrive(browser: GameBrowser, at, motion: Motion, clicker=click_ground) -> dict:
    click = clicker(browser, at)
    tolerance = POINTER_ARRIVAL_TOLERANCE if click["driver"] == "real-pointer" else ARRIVAL_TOLERANCE
    goal = arrival_goal(click, at)
    started = time.monotonic()
    row = motion.sample(browser)
    while time.monotonic() - started < ARRIVAL_BUDGET_S:
        time.sleep(0.2)
        row = motion.sample(browser)
        if settled(row) and distance(row["confirmed"], goal) <= tolerance:
            break
    return {
        "click": click,
        "destination": list(goal),
        "final": row,
        "elapsed_s": round(time.monotonic() - started, 2),
        "arrived": settled(row) and distance(row["confirmed"], goal) <= tolerance,
        "progress_m": round(distance(motion.samples[-1]["predicted"], click.get("from", row["predicted"])), 1),
    }


def wait_dialogue(browser: GameBrowser, motion: Motion, opened) -> dict:
    started = time.monotonic()
    dialogue = None
    while time.monotonic() - started < DIALOGUE_BUDGET_S:
        motion.sample(browser)
        dialogue = render(browser).get("dialogue")
        if opened(dialogue):
            break
        time.sleep(0.2)
    return {
        "opened": bool(opened(dialogue)),
        "speaker": (dialogue or {}).get("speaker"),
        "node_id": (dialogue or {}).get("node_id"),
        "options": (dialogue or {}).get("options"),
        "elapsed_s": round(time.monotonic() - started, 2),
        "player": motion.samples[-1],
    }


def is_ambassador(dialogue) -> bool:
    return bool(dialogue and dialogue.get("speaker") == AMBASSADOR)


def is_ouyezi(dialogue) -> bool:
    return bool(dialogue and (dialogue.get("options") or [""])[0].startswith(OUYEZI_OPTIONS_PREFIX))


def workshop_open(view: dict) -> bool:
    return any(node.get("id") == WORKSHOP for node in (view.get("ui_trace") or {}).get("nodes", []))


def wait_ouyezi(browser: GameBrowser, motion: Motion) -> dict:
    """欧冶子 answers with its 神兵工坊 window (or, before 2026-11-28, its
    强化装备 menu)."""
    started = time.monotonic()
    view: dict = {}
    while time.monotonic() - started < DIALOGUE_BUDGET_S:
        motion.sample(browser)
        view = render(browser)
        if workshop_open(view) or is_ouyezi(view.get("dialogue")):
            break
        time.sleep(0.2)
    dialogue = view.get("dialogue") or {}
    return {
        "opened": workshop_open(view) or is_ouyezi(view.get("dialogue")),
        "workshop": workshop_open(view),
        "speaker": dialogue.get("speaker"),
        "options": dialogue.get("options"),
        "elapsed_s": round(time.monotonic() - started, 2),
        "player": motion.samples[-1],
    }


def close_dialogue(browser: GameBrowser, actions: list[dict]) -> None:
    """Leave any dialogue the way a player does (real pointer clicks)."""
    for _ in range(40):
        dialogue = render(browser).get("dialogue")
        if dialogue is None:
            break
        if dialogue.get("requires_response") and not dialogue.get("response_pending"):
            if is_ouyezi(dialogue):
                DAILY.choose_option(browser, OUYEZI_OPTIONS_PREFIX, actions)
            elif DAILY.visible_control(browser, "dialogue.table.cancel"):
                DAILY.click_dialogue(browser, "dialogue.table.cancel", actions)
            else:
                DAILY.complete_dialogue(browser, actions)
        time.sleep(0.25)
    # 强化装备 opens the upgrade window: close every window.
    browser.ev("window.xlqy_cmd('close');true")
    time.sleep(0.25)
    # The 神兵工坊 is the server's upgrade window, not a UI window: a player
    # closes it with its own button.
    if workshop_open(render(browser)):
        browser.click(WORKSHOP_CLOSE)
        actions.append({"closed": WORKSHOP})
        for _ in range(40):
            if not workshop_open(render(browser)):
                break
            time.sleep(0.25)
    assert render(browser).get("dialogue") is None, render(browser).get("dialogue")
    assert not workshop_open(render(browser)), "神兵工坊 still open"


def observed(observer: GameBrowser, main: GameBrowser, name: str) -> dict:
    """The observer client's view of ``name`` (the server's broadcast position)."""
    observer.activate()
    seen = None
    for _ in range(20):
        time.sleep(0.25)
        view = render(observer)
        seen = next((e for e in view["entities"] if e["name"] == name), None)
        if seen:
            break
    main.activate()
    return {
        "visible": seen is not None,
        "server": [seen["authoritative_world_x"], seen["authoritative_world_y"]] if seen else None,
        "moving_state": seen.get("state") if seen else None,
    }


def agreement(main: GameBrowser, observer: GameBrowser | None, name: str) -> dict:
    player = render(main)["player"]
    result = {
        "predicted": [round(v, 1) for v in player["predicted"]],
        "confirmed": [round(v, 1) for v in player["confirmed"]],
    }
    result["client_agrees"] = distance(player["predicted"], player["confirmed"]) <= AGREEMENT_TOLERANCE
    if observer is not None:
        seen = observed(observer, main, name)
        result["observer"] = seen
        result["server_agrees"] = bool(
            seen["visible"] and distance(seen["server"], player["confirmed"]) <= AGREEMENT_TOLERANCE
        )
    return result


def character_window(browser: GameBrowser, how: str) -> dict:
    if how == "alt-a":
        browser.activate()
        browser.pw("press", "Alt+a")
    else:
        browser.ev("window.xlqy_cmd('window 角色');true")
    time.sleep(0.6)
    ui = browser.ev("JSON.parse(window.xlqy_ui_state())")
    text = browser.ev("window.xlqy_ui_text()")
    lines = [line for line in text.split("\n") if MAIN in line or SECOND in line or "Lv" in line or "等级" in line]
    browser.ev("window.xlqy_cmd('close');true")
    time.sleep(0.3)
    return {"how": how, "lines": lines, "windows": ui.get("windows") if isinstance(ui, dict) else None}


def run(options, main: GameBrowser, observer: GameBrowser, far: GameBrowser, evidence: dict) -> None:
    motion = Motion()
    actions: list[dict] = []
    evidence["dialogue_actions"] = actions
    evidence["motion"] = motion.samples
    evidence["stalls"] = motion.stalls
    evidence["frame_stalls"] = motion.frame_stalls
    scenarios: dict[str, dict] = {}
    evidence["scenarios"] = scenarios

    far.pw("open", page_url(options, FAR_OBSERVER_ACCOUNT, FAR_OBSERVER))
    wait_game(far, FAR_OBSERVER, DESTINATION)
    if options.only_map_change:
        main.pw("open", page_url(options, ACCOUNT, SECOND))
        wait_game(main, SECOND, CITY)
        map_change(options, main, far, scenarios)
        return
    observer.pw("open", page_url(options, OBSERVER_ACCOUNT, OBSERVER))
    wait_game(observer, OBSERVER, CITY)
    main.pw("open", page_url(options, ACCOUNT, MAIN))
    wait_game(main, MAIN, CITY)
    evidence["start"] = render(main)["player"]["confirmed"]

    # 1. walk south-east, click 欧冶子 mid-walk.
    s = scenarios["1_ouyezi_mid_walk"] = {}
    s["walk"] = click_ground(main, FAR_SOUTH_EAST)
    time.sleep(0.7)
    motion.sample(main)
    s["click"] = click_npc(main, OUYEZI, OUYEZI_AT)
    s["dialogue"] = wait_ouyezi(main, motion)
    close_dialogue(main, actions)
    s["walk_away"] = walk_and_arrive(main, NEAR_OBSERVER[0], motion)
    s["agreement"] = agreement(main, observer, MAIN)

    # 2. walk south, click the second 活动大使 mid-walk.
    s = scenarios["2_ambassador_mid_walk"] = {}
    s["walk"] = click_ground(main, FAR_SOUTH_EAST)
    time.sleep(0.7)
    s["click"] = click_npc(main, AMBASSADOR, SECOND_AMBASSADOR, prefer_pointer=False)
    s["dialogue"] = wait_dialogue(main, motion, is_ambassador)
    s["dialogue"]["target_is_second"] = s["click"]["at"] == list(SECOND_AMBASSADOR)
    close_dialogue(main, actions)
    s["walk_away"] = walk_and_arrive(main, NEAR_OBSERVER[1], motion)
    s["agreement"] = agreement(main, observer, MAIN)

    # 3. approach 欧冶子, click the 活动大使 mid-approach (another NPC).
    s = scenarios["3_npc_then_other_npc"] = {}
    s["first"] = click_npc(main, OUYEZI, OUYEZI_AT, prefer_pointer=False)
    time.sleep(1.0)
    s["second"] = click_npc(main, AMBASSADOR, SECOND_AMBASSADOR, prefer_pointer=False)
    s["dialogue"] = wait_dialogue(main, motion, lambda d: d is not None)
    s["dialogue"]["is_ambassador"] = is_ambassador(render(main).get("dialogue"))
    close_dialogue(main, actions)
    s["walk_away"] = walk_and_arrive(main, NEAR_OBSERVER[2], motion)
    s["agreement"] = agreement(main, observer, MAIN)

    # 4. approach the 活动大使 from a distance, click the ground mid-approach.
    s = scenarios["4_npc_then_ground"] = {}
    s["walk_south"] = walk_and_arrive(main, FAR_SOUTH_EAST, motion)
    s["click"] = click_npc(main, AMBASSADOR, SECOND_AMBASSADOR, prefer_pointer=False)
    time.sleep(1.0)
    s["ground"] = walk_and_arrive(main, NEAR_OBSERVER[0], motion)
    time.sleep(1.0)
    s["dialogue_after_ground"] = render(main).get("dialogue") is not None
    close_dialogue(main, actions)
    s["agreement"] = agreement(main, observer, MAIN)

    # 5. rapid alternation.
    s = scenarios["5_rapid_alternation"] = {}
    s["clicks"] = []
    for step in range(3):
        s["clicks"].append(click_npc(main, AMBASSADOR, SECOND_AMBASSADOR, prefer_pointer=False))
        time.sleep(0.3)
        s["clicks"].append(click_ground(main, NEAR_OBSERVER[(step + 1) % 3]))
        time.sleep(0.3)
        s["clicks"].append(click_npc(main, OUYEZI, OUYEZI_AT, prefer_pointer=False))
        time.sleep(0.3)
    close_dialogue(main, actions)
    s["final"] = walk_and_arrive(main, NEAR_OBSERVER[1], motion)
    time.sleep(0.5)
    close_dialogue(main, actions)
    s["final_again"] = walk_and_arrive(main, NEAR_OBSERVER[1], motion)
    s["agreement"] = agreement(main, observer, MAIN)
    evidence["main_stalls"] = list(motion.stalls)

    # 6. 退出游戏 -> log in again in this page as the other character.
    s = scenarios["6_switch_character"] = {}
    s["before"] = character_window(main, "command")
    main.activate()
    main.pw("press", "Escape")
    time.sleep(0.5)
    main.click("hud.exit.quit")
    main.wait("JSON.parse(window.xlqy_session_state()).screen==='Login'")
    main.click("session.login.clear")
    for identifier, value in (("account", ACCOUNT), ("password", PASSWORD)):
        main.click("session.login." + identifier)
        for character in value:
            main.pw("press", character)
    main.click("session.login.submit")
    main.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    state = main.ev("JSON.parse(window.xlqy_session_state())")
    index = next(i for i, c in enumerate(state["characters"]) if c.get("name") == SECOND)
    main.click(f"session.character-select.row.{index}")
    main.wait(f"JSON.parse(window.xlqy_session_state()).selected==={index}")
    main.click("session.character-select.enter")
    wait_game(main, SECOND, CITY)
    s["alt_a"] = character_window(main, "alt-a")
    s["command"] = character_window(main, "command")

    map_change(options, main, far, scenarios)


def map_change(options, main: GameBrowser, far: GameBrowser, scenarios: dict) -> None:
    # 7. portal into 天目山, click the ground right after the map change.
    s = scenarios["7_map_change"] = {}
    second_motion = Motion()
    if options.wire_log:
        main.ev("(()=>{window.__xlqy_logs=[];const o=console.log;console.log=(...a)=>{"
                "window.__xlqy_logs.push(a.map(String).join(' '));o(...a);};"
                "window.xlqy_debug(true);return true;})()")
    s["portal_walk"] = click_ground(main, PORTAL_AT)
    started = time.monotonic()
    while time.monotonic() - started < ARRIVAL_BUDGET_S:
        second_motion.sample(main)
        if render(main)["map"]["name"] == DESTINATION:
            break
        time.sleep(0.1)
    s["map_after_portal"] = render(main)["map"]["name"]
    arrival = render(main)["player"]["confirmed"]
    s["arrival"] = arrival
    # What the server broadcast: a 天目山 observer's view of 移动乙.
    s["arrival_observed"] = observed(far, main, SECOND)
    # Immediately (before the map finished loading) walk on: 80 px south-east.
    target = (round(arrival[0] + 80), round(arrival[1] + 60))
    s["walk_right_after"] = walk_and_arrive(main, target, second_motion)
    s["agreement"] = agreement(main, far, SECOND)
    if options.wire_log:
        s["wire_log"] = main.ev("window.__xlqy_logs.filter(l=>!/entity_motion|npc_run/.test(l)).slice(0,400)")
    s["stalls"] = second_motion.stalls
    s["motion"] = second_motion.samples
    # Server truth: a reload spawns the character at the server position.
    before = render(main)["player"]["confirmed"]
    main.pw("goto", page_url(options, ACCOUNT, SECOND))
    wait_game(main, SECOND, DESTINATION)
    after = render(main)["player"]["confirmed"]
    s["reload"] = {"before": before, "after": after,
                   "agrees": distance(before, after) <= AGREEMENT_TOLERANCE}


def assess(evidence: dict, only_map_change: bool = False) -> dict[str, bool]:
    sc = evidence["scenarios"]
    if only_map_change:
        change = sc["7_map_change"]
        return {
            "7_changed_map": change["map_after_portal"] == DESTINATION,
            "7_walks_right_after_map_change": change["walk_right_after"]["arrived"],
            "7_client_agrees": change["agreement"]["client_agrees"],
            "7_server_agrees": change["agreement"]["server_agrees"],
            "7_no_stall": not change["stalls"],
            "7_reload_matches_server": change["reload"]["agrees"],
        }
    checks: dict[str, bool] = {"no_stall_detected": not evidence["stalls"]}
    for name in ("1_ouyezi_mid_walk", "2_ambassador_mid_walk", "3_npc_then_other_npc"):
        checks[f"{name}_dialogue_opened"] = sc[name]["dialogue"]["opened"]
        checks[f"{name}_walks_after"] = sc[name]["walk_away"]["arrived"]
    checks["2_target_is_second_ambassador"] = sc["2_ambassador_mid_walk"]["dialogue"]["target_is_second"]
    checks["3_last_npc_talks"] = sc["3_npc_then_other_npc"]["dialogue"]["is_ambassador"]
    checks["4_ground_wins_over_approach"] = (
        sc["4_npc_then_ground"]["ground"]["arrived"]
        and not sc["4_npc_then_ground"]["dialogue_after_ground"]
    )
    checks["5_arrives_after_alternation"] = sc["5_rapid_alternation"]["final_again"]["arrived"]
    for name in ("1_ouyezi_mid_walk", "2_ambassador_mid_walk", "3_npc_then_other_npc",
                 "4_npc_then_ground", "5_rapid_alternation"):
        checks[f"{name}_client_agrees"] = sc[name]["agreement"]["client_agrees"]
        checks[f"{name}_server_agrees"] = sc[name]["agreement"]["server_agrees"]
    switch = sc["6_switch_character"]
    for how in ("alt_a", "command"):
        lines = switch[how]["lines"]
        checks[f"6_character_window_{how}_shows_new"] = any(SECOND in line for line in lines)
        checks[f"6_character_window_{how}_not_stale"] = not any(MAIN in line for line in lines)
    change = sc["7_map_change"]
    checks["7_changed_map"] = change["map_after_portal"] == DESTINATION
    checks["7_walks_right_after_map_change"] = change["walk_right_after"]["arrived"]
    checks["7_client_agrees"] = change["agreement"]["client_agrees"]
    checks["7_server_agrees"] = change["agreement"]["server_agrees"]
    checks["7_no_stall"] = not change["stalls"]
    checks["7_reload_matches_server"] = change["reload"]["agrees"]
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--only-map-change", action="store_true")
    parser.add_argument("--wire-log", action="store_true")
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    options.out.mkdir(parents=True, exist_ok=True)
    (options.work_dir / "main").mkdir(parents=True, exist_ok=True)
    (options.work_dir / "observer").mkdir(parents=True, exist_ok=True)
    (options.work_dir / "far-observer").mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    main_browser = GameBrowser(options.work_dir / "main")
    observer = GameBrowser(options.work_dir / "observer")
    far = GameBrowser(options.work_dir / "far-observer")
    report: dict[str, object] = {"scenario": "movement-interrupts-pwright", "status": "running"}
    evidence: dict[str, object] = {}
    try:
        run(options, main_browser, observer, far, evidence)
        checks = assess(evidence, options.only_map_change)
        report.update(checks=checks, passed=all(checks.values()))
        report["status"] = "passed" if report["passed"] else "failed"
    except Exception as error:  # noqa: BLE001 - recorded, then re-raised
        report.update(status="failed", passed=False, error=repr(error))
        try:
            report["failure_player"] = render(main_browser)["player"]
            report["failure_session"] = main_browser.ev("JSON.parse(window.xlqy_session_state())")
        except Exception as diagnostic:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic)
        raise
    finally:
        report["evidence"] = evidence
        dump(options.out / "report.json", report)
        for browser in (main_browser, observer, far):
            try:
                browser.pw("close")
            except RuntimeError:
                pass
    if report["status"] != "passed":
        raise SystemExit(f"movement checks failed: {json.dumps(report['checks'], ensure_ascii=False)}")


if __name__ == "__main__":
    main()

