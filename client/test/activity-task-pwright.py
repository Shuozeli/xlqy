"""Pick a 每日任务 at the 活动大使 and follow it in the 任务 window.

活动任务 (2026-11-19): what the player picks on the 活动大使's 今日日常 page
becomes an ordinary task-log entry. Through Pwright and the dedicated Chrome
this proves the whole browser path: the server-generated 今日日常 page lists
one 接取 row per option of the day (docs/design/daily-tasks-v2.md), a real pointer choice accepts one, the 任务 window
shows it with ``kill <target> 0/30``, the retained 土地卷轴 reaches its map, one
real basic-attack kill of the target follows, and the 任务 window then shows
``1/30``.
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

AMBASSADOR_PATH = Path(__file__).with_name("ambassador-dialogue-pwright.py")
AMBASSADOR_SPEC = importlib.util.spec_from_file_location("ambassador_pwright", AMBASSADOR_PATH)
assert AMBASSADOR_SPEC is not None and AMBASSADOR_SPEC.loader is not None
AMBASSADOR = importlib.util.module_from_spec(AMBASSADOR_SPEC)
AMBASSADOR_SPEC.loader.exec_module(AMBASSADOR)

ACCOUNT = "activity-task-account"
PASSWORD = "dev"
CHARACTER = "活动任务甲"
NPC = "活动大使"
DAILY_NODE = "ambassador/daily"
CATEGORY = "活动任务"
ACCEPT_PREFIX = "接取：每日任务：击败"
HAND_IN_PREFIX = "接取：每日任务：上交"
# Kill options in the city where the character starts, or on maps the
# 土地卷轴's 我要去华东 page reaches. 3.0 raised the open maps of 华东 to level
# 60, so the level-15 character of the fixture is offered the city's monsters.
HOME = "杭州城"
SCROLL_MAPS = {HOME, "仙霞岭", "天台山", "天目山", "雁荡山"}
DECLARATION = Path(__file__).resolve().parents[2] / "data/afk/daily_commissions.json"
SCROLL_TARGETS = {
    row["target"]: row["map"]
    for row in json.loads(DECLARATION.read_text(encoding="utf-8"))["kills"]
    if row["map"] in SCROLL_MAPS
}
R = "JSON.parse(window.xlqy_render())"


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


def is_menu(dialogue: dict | None) -> bool:
    return bool(
        dialogue and dialogue.get("speaker") == NPC and dialogue.get("node_id") == "ambassador/main"
    )


def activity_task(view: dict, title: str) -> dict | None:
    return next((task for task in view.get("tasks", []) if task["title"] == title), None)


def wait_progress(browser: GameBrowser, title: str, progress: int) -> None:
    browser.wait(
        "(()=>{const t=" + R + ".tasks.find(t=>t.title===" + json.dumps(title, ensure_ascii=False)
        + ");return t?.status==='进行中'&&t.objectives[0]?.progress===" + str(progress) + ";})()"
    )


def task_window_lines(browser: GameBrowser, backend_url: str) -> list[str]:
    """Open the desktop 任务 window and return its visible text lines."""
    browser.ev("window.xlqy_cmd('window 任务');true")
    DAILY.advance(browser, backend_url, 250)
    browser.wait(R + ".window.open.includes('Task')")
    lines = browser.ev(
        "window.xlqy_ui_text().split(String.fromCharCode(10)).filter(line=>line.trim()!=='')"
    )
    return lines


def close_windows(browser: GameBrowser, backend_url: str) -> None:
    browser.ev("window.xlqy_cmd('close');true")
    DAILY.advance(browser, backend_url, 250)


def close_dialogue(browser: GameBrowser, backend_url: str, actions: list[dict]) -> None:
    for _ in range(40):
        dialogue = render(browser).get("dialogue")
        if dialogue is None:
            return
        if dialogue.get("node_id") in (DAILY_NODE, "ambassador/main"):
            DAILY.click_dialogue(browser, "dialogue.table.cancel", actions)
        elif dialogue.get("requires_response") and not dialogue.get("response_pending"):
            # The accept answer is one Line back to 今日日常: continue once.
            DAILY.click_dialogue(browser, "dialogue.continue", actions)
            AMBASSADOR.wait_node(browser, DAILY_NODE)
            continue
        DAILY.advance(browser, backend_url, 250)
    raise AssertionError(AMBASSADOR.dialogue_summary(render(browser).get("dialogue")))


def assess(evidence: dict) -> dict[str, bool]:
    title = evidence["title"]
    target = evidence["target"]
    accepted = evidence["accepted_task"]
    killed = evidence["after_kill_task"]
    checks = {
        "daily_page_lists_five_options": [
            sum(option.startswith(prefix) for option in evidence["daily_page"]["options"])
            for prefix in (ACCEPT_PREFIX, HAND_IN_PREFIX)
        ]
        == [2, 3],
        "daily_page_ends_with_back": evidence["daily_page"]["options"][-1] == "返回",
        "accepted_task_is_in_progress": accepted["title"] == title
        and accepted["status"] == "进行中",
        "accepted_task_starts_at_zero": accepted["objectives"][0]["progress"] == 0
        and accepted["objectives"][0]["required"] == 30,
        "task_window_shows_zero": any(
            f"kill {target} 0/30" in line for line in evidence["task_window_accepted"]
        )
        and any(title in line for line in evidence["task_window_accepted"]),
        "task_window_is_open": any(
            "──── 任务 ────" in line for line in evidence["task_window_accepted"]
        ),
        "reached_commission_map": evidence["map_travel"]["to"] == SCROLL_TARGETS[target],
        "real_kill": evidence["combat"]["accepted"] and evidence["combat"]["killed_seq"] > 0,
        "progress_after_one_kill": killed["objectives"][0]["progress"] == 1,
        "task_window_shows_one": any(
            f"kill {target} 1/30" in line for line in evidence["task_window_after_kill"]
        ),
        "real_pointer_choices": len(evidence["dialogue_actions"]) >= 2
        and all(
            row["driver"] == "real-pointer" for row in evidence["dialogue_actions"]
        ),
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
    url = build_url(options.base_url, options.ws_url, options.backend_url, options.asset_base)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {
        "status": "running",
        "scenario": "activity-task-pwright",
        "url": url,
        "backend_url": options.backend_url,
        "chrome": chrome,
    }
    actions: list[dict] = []
    evidence: dict[str, object] = {"dialogue_actions": actions}
    try:
        # Arrange
        browser.pw("open", url)
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R
            + ";return s.screen==='Game'&&r.hud?.name==="
            + json.dumps(CHARACTER, ensure_ascii=False) + ";})()"
        )
        browser.activate()
        browser.ready()
        report["websocket"] = browser.websocket_preflight()
        assert DAILY.post(options.backend_url.rstrip("/") + "/debug/simulation/pause") == 204
        browser.ev("window.xlqy_time('pause');true")
        assert not any(
            task["title"].startswith("每日任务") for task in render(browser).get("tasks") or []
        ), "a fresh character has picked no 每日任务"

        # Act: 今日日常 → 接取 one commission by real pointer.
        evidence["approach"] = AMBASSADOR.click_from_distance(
            browser, options.backend_url, NPC, AMBASSADOR.SECOND_AMBASSADOR, is_menu
        )
        DAILY.choose_option(browser, "今日日常", actions)
        evidence["daily_page"] = AMBASSADOR.wait_node(browser, DAILY_NODE)
        browser.pw("screenshot", "--filename", str(options.out / "01-daily-page.png"))
        row = next(
            (
                option
                for option in evidence["daily_page"]["options"]
                if option.startswith(ACCEPT_PREFIX)
                and option.removeprefix(ACCEPT_PREFIX) in SCROLL_TARGETS
            ),
            None,
        )
        assert row is not None, evidence["daily_page"]
        target = row.removeprefix(ACCEPT_PREFIX)
        title = "每日任务：击败" + target
        evidence["target"] = target
        evidence["title"] = title
        DAILY.choose_option(browser, row, actions)
        wait_progress(browser, title, 0)
        evidence["accepted_task"] = activity_task(render(browser), title)
        close_dialogue(browser, options.backend_url, actions)
        evidence["task_window_accepted"] = task_window_lines(browser, options.backend_url)
        browser.pw("screenshot", "--filename", str(options.out / "02-task-window-0.png"))
        close_windows(browser, options.backend_url)

        # Act: reach the commission map and kill one target for real.
        evidence["map_travel"] = (
            {"from": HOME, "to": HOME}
            if SCROLL_TARGETS[target] == HOME
            else DAILY.travel_with_land_scroll(browser, SCROLL_TARGETS[target], actions)
        )
        close_windows(browser, options.backend_url)
        browser.activate()
        DAILY.prepare_target_showcase(
            options.backend_url,
            target,
            SCROLL_TARGETS[target],
            1,
            render(browser)["player"]["confirmed"],
        )
        baseline = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
        _, _, combat = DAILY.kill_target_once(
            browser, options.backend_url, baseline, target, SCROLL_TARGETS[target], 0
        )
        evidence["combat"] = combat
        wait_progress(browser, title, 1)
        evidence["after_kill_task"] = activity_task(render(browser), title)
        evidence["task_window_after_kill"] = task_window_lines(browser, options.backend_url)
        browser.pw("screenshot", "--filename", str(options.out / "03-task-window-1.png"))

        # Assert
        report.update(status="passed", passed=True, checks=assess(evidence), evidence=evidence)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error), evidence=evidence)
        try:
            view = render(browser)
            report["failure_context"] = {
                "map": view["map"],
                "player": view["player"],
                "dialogue": view.get("dialogue"),
                "tasks": view.get("tasks"),
                "window": view.get("window"),
                "last_action": view.get("last_action"),
            }
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except RuntimeError as diagnostic_error:
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        AMBASSADOR.dump(options.out / "report.json", report)
        try:
            browser.pw("close")
        except RuntimeError as cleanup_error:
            report.update(status="failed", passed=False, cleanup_error=repr(cleanup_error))
            AMBASSADOR.dump(options.out / "report.json", report)


if __name__ == "__main__":
    main()
