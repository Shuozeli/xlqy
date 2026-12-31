"""Talk to the 杭州城 活动大使 through Pwright and drive its server menu.

The 活动大使 (formerly 游戏推广员) has no source dialogue: the production
server generates every node. This proves the real browser path end to end:
the debug ``clickid`` command (the same DoWithObject a pointer click starts)
auto-approaches from outside the strict talk rectangle, the dialogue panel
renders the server Choice node, a real pointer click on 活跃度与福利 updates
the page, and 进入通天塔 → 进入 moves the character into the private 小比武场
floor.

Regression (2026-11-18 campaign recording): 欧冶子 (9579,10951) and the
second 活动大使 (10139,10201, beside the tower return point) refused a click
from a distance with 交互目标无效、距离过远, because the talk fired between two
source waypoints while the server still held the previous one, and a walk
afterwards could stall. Both are now clicked from a distance where the last
waypoint before the talk rectangle is outside it, the dialogue must open,
the server-confirmed position must equal the stop point, and a walk away
afterwards must arrive.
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
# The second 杭州城 活动大使, beside the tower return point (10139,10265).
SECOND_AMBASSADOR = (10139, 10201)
OUYEZI = "欧冶子"
OUYEZI_AT = (9579, 10951)
WORKSHOP_CLOSE = "workshop.close"
# Starts whose source path enters each talk rectangle between two waypoints
# with the earlier waypoint still outside it (server unit test
# hangzhou_talk_approach): south of 欧冶子 (the fixture location) and south
# of the second 活动大使.
AMBASSADOR_START = (10144, 10576)
WALK_AWAY = (10144, 10480)
ARRIVAL_BUDGET_MS = 30_000
TOWER_MAP = "小比武场"
MAIN_NODE = "ambassador/main"
WELFARE_NODE = "ambassador/welfare"
TOWER_NODE = "ambassador/tower"
TRIALS_NODE = "ambassador/trials"
MAIN_OPTIONS = [
    "今日日常",
    "每日任务",
    "本周周常",
    "活跃度与福利",
    "赛季与成就",
    "进入通天塔",
    "灵兽谷与御风台",
    "灵兽使者（灵泉、资质、升阶）",
    "兑换礼包码",
    "活动日历",
    "离开",
]
APPROACH_BUDGET_MS = 30_000
R = "JSON.parse(window.xlqy_render())"


def dump(path: Path, value: object) -> None:
    path.write_text(
        json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


def build_url(base_url: str, ws_url: str, backend_url: str, asset_base: str) -> str:
    return base_url.rstrip("/") + "/?" + urlencode(
        {
            # The production server serves no art (only /, /ws and /path); the
            # static asset origin provides assets/ (maps, sprites, UI).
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
        for key in (
            "interaction_id",
            "node_id",
            "kind",
            "speaker",
            "text",
            "options",
            "requires_response",
            "page",
        )
    }


def ambassadors(view: dict) -> list[dict]:
    return [
        entity
        for entity in view["entities"]
        if entity["kind"] == "npc" and entity["name"] == NPC
    ]


def npc_at(view: dict, name: str, at: tuple[int, int]) -> dict:
    """The visible NPC called ``name`` closest to its declared position."""
    matches = [
        entity
        for entity in view["entities"]
        if entity["kind"] == "npc" and entity["name"] == name
    ]
    assert matches, f"{name} is not visible from {view['player']['confirmed']}"
    return min(
        matches,
        key=lambda entity: abs(entity["authoritative_world_x"] - at[0])
        + abs(entity["authoritative_world_y"] - at[1]),
    )


def walk_to(browser: GameBrowser, backend_url: str, at: tuple[int, int]) -> dict:
    """Ground walk; arrival means the server confirmed the destination."""
    browser.ev("window.xlqy_cmd(" + json.dumps(f"walk {at[0]} {at[1]}") + ");true")
    elapsed = 0
    for elapsed in range(0, ARRIVAL_BUDGET_MS + 1, 250):
        player = render(browser)["player"]
        if (
            not player["moving"]
            and not player["run_active"]
            and [round(value) for value in player["confirmed"]] == list(at)
        ):
            break
        DAILY.advance(browser, backend_url, 250)
    player = render(browser)["player"]
    return {
        "destination": list(at),
        "predicted": player["predicted"],
        "confirmed": player["confirmed"],
        "moving": player["moving"],
        "elapsed_ms": elapsed,
    }


def click_from_distance(
    browser: GameBrowser,
    backend_url: str,
    name: str,
    at: tuple[int, int],
    opened,
) -> dict:
    browser.activate()
    before = render(browser)
    target = npc_at(before, name, at)
    player = before["player"]["confirmed"]
    started_inside = DAILY.inside_npc_talk_range(player, target)
    # `clickid` is the release-smoke command: it targets that runtime entity
    # and auto-approaches exactly like a real pointer click on it.
    browser.ev(
        "window.xlqy_cmd(" + json.dumps("clickid " + target["id"]) + ");true"
    )
    elapsed = 0
    for elapsed in range(0, APPROACH_BUDGET_MS + 1, 250):
        if opened(render(browser).get("dialogue")):
            break
        DAILY.advance(browser, backend_url, 250)
    after = render(browser)
    dialogue = after.get("dialogue")
    assert opened(dialogue), {
        "npc": name,
        "dialogue": dialogue_summary(dialogue),
        "player": after["player"],
        "chat": after.get("chat", [])[-5:] if isinstance(after.get("chat"), list) else None,
    }
    return {
        "driver": "xlqy_cmd clickid",
        "start": player,
        "target": {
            key: target.get(key)
            for key in ("id", "name", "authoritative_world_x", "authoritative_world_y")
        },
        "started_inside_talk_range": started_inside,
        "arrived": after["player"]["confirmed"],
        "predicted": after["player"]["predicted"],
        "arrived_inside_talk_range": DAILY.inside_npc_talk_range(
            after["player"]["confirmed"], target
        ),
        "elapsed_ms": elapsed,
        "dialogue": dialogue_summary(dialogue),
    }


def is_ambassador_menu(dialogue: dict | None) -> bool:
    return bool(
        dialogue and dialogue.get("speaker") == NPC and dialogue.get("node_id") == MAIN_NODE
    )


def workshop_open(browser: GameBrowser) -> bool:
    return any(
        node["id"] == WORKSHOP_CLOSE and node.get("visible")
        for node in render(browser)["ui_trace"]["nodes"]
    )


def open_and_close_workshop(browser: GameBrowser, backend_url: str) -> dict:
    """A click on 欧冶子 walks up and opens 神兵工坊 without showing his menu."""
    browser.activate()
    target = npc_at(render(browser), OUYEZI, OUYEZI_AT)
    browser.ev("window.xlqy_cmd(" + json.dumps("clickid " + target["id"]) + ");true")
    elapsed = 0
    for elapsed in range(0, APPROACH_BUDGET_MS + 1, 250):
        if workshop_open(browser):
            break
        DAILY.advance(browser, backend_url, 250)
    view = render(browser)
    assert workshop_open(browser), {"npc": OUYEZI, "player": view["player"]}
    assert view.get("dialogue") is None, dialogue_summary(view.get("dialogue"))
    browser.click(WORKSHOP_CLOSE)
    for _ in range(20):
        DAILY.advance(browser, backend_url, 250)
        if not workshop_open(browser):
            break
    assert not workshop_open(browser), "神兵工坊 stayed open after its close button"
    return {"driver": "xlqy_cmd clickid", "elapsed_ms": elapsed, "opened": "神兵工坊"}


def wait_node(browser: GameBrowser, node_id: str) -> dict:
    browser.wait(
        "(()=>{const d=" + R + ".dialogue;return d?.node_id===" + json.dumps(node_id)
        + "&&d.requires_response===true;})()"
    )
    return dialogue_summary(render(browser)["dialogue"])


def approach_checks(prefix: str, approach: dict) -> dict[str, bool]:
    return {
        f"{prefix}_approached_from_outside_talk_range": not approach[
            "started_inside_talk_range"
        ],
        f"{prefix}_server_position_inside_talk_range": approach[
            "arrived_inside_talk_range"
        ],
        f"{prefix}_server_confirmed_the_stop_point": [
            round(value) for value in approach["arrived"]
        ]
        == [round(value) for value in approach["predicted"]],
    }


def assess(evidence: dict) -> dict[str, bool]:
    opened = evidence["approach"]["dialogue"]
    welfare = evidence["welfare"]
    tower = evidence["tower"]
    entered = evidence["entered"]
    walk_away = evidence["walk_away"]
    checks = {
        "ouyezi_opens_the_workshop": evidence["ouyezi"]["opened"] == "神兵工坊",
        **approach_checks("ambassador", evidence["approach"]),
        "ambassador_is_the_second_one": [
            evidence["approach"]["target"]["authoritative_world_x"],
            evidence["approach"]["target"]["authoritative_world_y"],
        ]
        == list(SECOND_AMBASSADOR),
        "character_window_shows_this_character": any(
            CHARACTER in line for line in evidence["character_window"]
        ),
        "moves_after_talking": [round(value) for value in walk_away["confirmed"]]
        == walk_away["destination"]
        and not walk_away["moving"],
        "server_menu_rendered": opened["speaker"] == NPC
        and opened["node_id"] == MAIN_NODE
        and opened["options"] == MAIN_OPTIONS,
        "welfare_page_rendered": welfare["node_id"] == WELFARE_NODE
        and "活跃度" in welfare["text"]
        and welfare["options"][-1] == "返回",
        "back_returns_to_main": evidence["back"]["node_id"] == MAIN_NODE,
        # A character who never cleared a floor starts on floor 1.
        "beast_valley_offers_todays_floor_once": [
            option for option in evidence["trials"]["options"] if option.startswith("灵兽谷")
        ]
        == ["灵兽谷·第1层（今日层数）"]
        and "最高通过0层" in evidence["trials"]["text"]
        and "伤害" not in evidence["trials"]["text"],
        "tower_page_rendered": tower["node_id"] == TOWER_NODE
        and tower["options"][0].startswith("进入通天塔（第")
        and tower["options"][-1] == "返回",
        "entered_tower_floor": entered["map"] == TOWER_MAP
        and entered["dialogue"] is None,
        "real_pointer_choices": len(evidence["dialogue_actions"]) >= 4
        and all(row["driver"] == "real-pointer" for row in evidence["dialogue_actions"]),
        "render_gate_healthy": entered["actor_sprites"]["failed"] == 0,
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
        "scenario": "ambassador-dialogue-pwright",
        "url": url,
        "backend_url": options.backend_url,
        "chrome": chrome,
    }
    actions: list[dict] = []
    evidence: dict[str, object] = {"dialogue_actions": actions}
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
        # Deterministic timeline: both clocks advance only together.
        assert DAILY.post(options.backend_url.rstrip("/") + "/debug/simulation/pause") == 204
        browser.ev("window.xlqy_time('pause');true")
        assert render(browser)["map"]["name"] == CITY
        # The character window (opened by command, like the recording) shows
        # this session's character.
        browser.ev("window.xlqy_cmd('window 角色');true")
        DAILY.advance(browser, options.backend_url, 250)
        evidence["character_window"] = browser.ev(
            "window.xlqy_ui_text().split(String.fromCharCode(10))"
            ".filter(line=>line.includes('Lv'))"
        )
        browser.ev("window.xlqy_cmd('close');true")
        DAILY.advance(browser, options.backend_url, 250)
        evidence["ouyezi"] = open_and_close_workshop(browser, options.backend_url)
        evidence["walk_to_ambassador_start"] = walk_to(
            browser, options.backend_url, AMBASSADOR_START
        )
        evidence["approach"] = click_from_distance(
            browser, options.backend_url, NPC, SECOND_AMBASSADOR, is_ambassador_menu
        )
        browser.pw("screenshot", "--filename", str(options.out / "01-main-menu.png"))

        # 离开 is below the table's visible rows: use the table's 取消 button.
        DAILY.click_dialogue(browser, "dialogue.table.cancel", actions)
        for _ in range(40):
            if render(browser).get("dialogue") is None:
                break
            DAILY.advance(browser, options.backend_url, 250)
        evidence["walk_away"] = walk_to(browser, options.backend_url, WALK_AWAY)
        evidence["reopen"] = click_from_distance(
            browser, options.backend_url, NPC, SECOND_AMBASSADOR, is_ambassador_menu
        )

        DAILY.choose_option(browser, "活跃度与福利", actions)
        evidence["welfare"] = wait_node(browser, WELFARE_NODE)
        browser.pw("screenshot", "--filename", str(options.out / "02-welfare.png"))
        DAILY.choose_option(browser, "返回", actions)
        evidence["back"] = wait_node(browser, MAIN_NODE)

        DAILY.choose_option(browser, "灵兽谷与御风台", actions)
        evidence["trials"] = wait_node(browser, TRIALS_NODE)
        browser.pw("screenshot", "--filename", str(options.out / "02b-trials.png"))
        DAILY.choose_option(browser, "返回", actions)
        wait_node(browser, MAIN_NODE)

        DAILY.choose_option(browser, "进入通天塔", actions)
        evidence["tower"] = wait_node(browser, TOWER_NODE)
        enter = evidence["tower"]["options"][0]
        DAILY.choose_option(browser, enter, actions)
        browser.wait(
            "(()=>{const r=" + R + ";return r.map.name==="
            + json.dumps(TOWER_MAP, ensure_ascii=False)
            + "&&r.dialogue===null;})()"
        )
        browser.ready()
        view = render(browser)
        evidence["entered"] = {
            "map": view["map"]["name"],
            "player": view["player"]["confirmed"],
            "dialogue": view["dialogue"],
            "actor_sprites": view["actor_sprites"],
        }
        browser.pw("screenshot", "--filename", str(options.out / "03-tower-floor.png"))
        report.update(status="passed", passed=True, checks=assess(evidence), evidence=evidence)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error), evidence=evidence)
        try:
            view = render(browser)
            report["failure_context"] = {
                "session": browser.ev("JSON.parse(window.xlqy_session_state())"),
                "map": view["map"],
                "visibility": browser.ev("document.visibilityState"),
                "resources": browser.ev(
                    "performance.getEntriesByType('resource').filter(r=>/maps|nav|fbs/.test(r.name)).map(r=>[r.name,r.responseStatus??null,r.transferSize])"
                ),
                "player": view["player"],
                "dialogue": view.get("dialogue"),
                "ambassadors": ambassadors(view),
                "dialogue_nodes": [
                    {k: node.get(k) for k in ("id", "visible", "rect", "text")}
                    for node in view["ui_trace"]["nodes"]
                    if node["id"].startswith("dialogue")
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
