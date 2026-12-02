"""Current-source Assistant gather, mine, and skin browser proof."""

from __future__ import annotations

import os
import argparse
import hashlib
import json
import subprocess
import uuid
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"
S = R + ".assistant_status_ui"
ACTIVITIES = ("pickup", "skin", "gather", "mine", "combat")
CASES = (
    {
        "kind": "gather",
        "code": 2,
        "mode": "gather",
        "index": 0,
        "name": "并蒂莲",
        "skill": "生活/采集",
        "action": "采集",
        "stat": "gather_attempts",
        "filter": True,
    },
    {
        "kind": "mine",
        "code": 3,
        "mode": "dig",
        "index": 0,
        "name": "初级矿藏",
        "skill": "生活/挖矿",
        "action": "采矿",
        "stat": "mining_attempts",
        "filter": True,
    },
    {
        "kind": "skin",
        "code": 1,
        "mode": "peel",
        "index": 0,
        "name": "野兔",
        "skill": "生活/剥取",
        "action": "采集",
        "stat": "skinning_attempts",
        "filter": False,
    },
)


def dump(path: Path, value: object) -> None:
    path.write_text(
        json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def post(url: str) -> int:
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        response.read()
        return response.status


def window(browser: GameBrowser, name: str, control: str, opened: bool = True) -> None:
    current = name in browser.ev("JSON.parse(window.xlqy_ui_state()).open")
    if current != opened:
        browser.click(control)
    browser.wait(
        "JSON.parse(window.xlqy_ui_state()).open.includes("
        + json.dumps(name)
        + ")==="
        + str(opened).lower()
    )


def create_character(browser: GameBrowser, account: str) -> str:
    name = "Ar" + account[-8:]
    # Use Pwright's navigation-aware reload. Calling location.reload() through
    # eval returns before Chrome destroys the old execution context, so the
    # following real key event can otherwise race that teardown.
    browser.pw("reload")
    browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
    browser.pw("press", "Shift")
    browser.websocket_preflight()
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "play")):
        browser.click("session.login." + field)
        for character in value:
            browser.pw("press", character)
    browser.click("session.login.register")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.create")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    browser.click("session.character-create.choice.taoist-female")
    browser.click("session.character-create.name")
    for character in name:
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    return name


def clock(browser: GameBrowser, backend: str, command: str, milliseconds: int = 0) -> None:
    before = None
    browser.ev("window.xlqy_time('advance',0);true")
    if command == "advance":
        before = browser.ev(R + ".timeline.seconds")
        suffix = f"/advance/{milliseconds}"
    else:
        suffix = f"/{command}"
    assert post(backend + "/debug/simulation" + suffix) == 204
    browser.ev(
        "window.xlqy_time("
        + json.dumps(command)
        + ","
        + str(milliseconds)
        + ");true"
    )
    if command in {"pause", "resume"}:
        browser.wait(R + ".timeline.paused===" + str(command == "pause").lower())
    elif before is not None:
        expected = before + milliseconds / 1000
        browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")


def set_flag(browser: GameBrowser, expression: str, control: str, enabled: bool) -> None:
    if bool(browser.ev(C + "." + expression)) != enabled:
        browser.click(control)


def replace_memo(browser: GameBrowser, identifier: str, lines: list[str]) -> None:
    browser.click(identifier)
    browser.pw("press", "Meta+a")
    browser.pw("press", "Backspace")
    for index, line in enumerate(lines):
        if index:
            browser.pw("press", "Enter")
        browser.pw("type", line)


def configure(browser: GameBrowser, case: dict, *, matching: bool) -> dict:
    window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.基本设置")
    activities = {row["kind"]: row for row in browser.ev(C + ".draft_activities")}
    for code, kind in enumerate(ACTIVITIES):
        if bool(activities[kind]["enabled"]) != (kind == case["kind"]):
            browser.click(f"assistant.activity.{code}.toggle")
    for expression, control in (
        ("draft_medicine.enabled", "assistant.medicine.master"),
        ("draft_meditation.enabled", "assistant.meditation.master"),
        ("draft_escape.enabled", "assistant.escape.master"),
        ("draft_auto_mount", "assistant.auto-mount.master"),
        ("draft_chat.enabled", "assistant.chat.master"),
        ("draft_auto_team", "assistant.auto-team.master"),
        ("draft_auto_open_package", "assistant.auto-open-package.master"),
        ("draft_auto_repair", "assistant.auto-repair.master"),
        ("draft_auto_identify", "assistant.auto-identify.master"),
    ):
        set_flag(browser, expression, control, False)
    browser.click("assistant.tab.保护助手")
    set_flag(browser, "draft_efficiency.enabled", "assistant.efficiency.enabled", False)
    if case["filter"]:
        browser.click("assistant.tab.过滤助手")
        lines = [case["name"] if matching else "不存在的来源资源"]
        replace_memo(browser, f"assistant.filters.{case['code']}.lines", lines)
        activity = next(
            row
            for row in browser.ev(C + ".draft_activities")
            if row["kind"] == case["kind"]
        )
        if activity["name_filter_enabled"] is not True:
            browser.click(f"assistant.filters.{case['code']}.enabled")
    browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    saved = next(
        row
        for row in browser.ev(C + ".saved_activities")
        if row["kind"] == case["kind"]
    )
    assert saved["enabled"] is True, saved
    if case["filter"]:
        assert saved["name_filter_enabled"] is True, saved
        assert saved["include_exact_names"] == [
            case["name"] if matching else "不存在的来源资源"
        ], saved
    window(browser, "Assistant", "assistant.close", False)
    return saved


def arrange(browser: GameBrowser, backend: str, case: dict) -> dict:
    player = browser.ev(R + ".player")
    map_name = browser.ev(R + ".map.name")
    x, y = player["confirmed"]
    query = urlencode(
        {
            "map": map_name,
            "x": round(x),
            "y": round(y),
            "mode": case["mode"],
            "index": case["index"],
            "direction": 6,
            "full": "false",
        }
    )
    assert post(backend + "/debug/simulation/resources/showcase?" + query) == 204
    identifier = (
        f"entity/npc-spawn/debug-resource-showcase/{case['mode']}/{case['index']:03}"
    )
    browser.wait(
        "(()=>{const e="
        + R
        + ".entities.find(e=>e.id==="
        + json.dumps(identifier)
        + ");return e?.name==="
        + json.dumps(case["name"], ensure_ascii=False)
        + "&&e?.has_sprite&&e?.rendered_as==='sprite'&&Boolean(e?.frame_url);})()"
    )
    return browser.ev(
        R + ".entities.find(e=>e.id===" + json.dumps(identifier) + ")"
    )


def quantities(browser: GameBrowser) -> dict[str, int]:
    return browser.ev(
        "(()=>{const out={};for(const i of "
        + R
        + ".inventory_state.bag)out[i.name]=(out[i.name]||0)+i.quantity;return out;})()"
    )


def start(browser: GameBrowser) -> None:
    window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.start")
    browser.wait(S + ".running")
    window(browser, "Assistant", "assistant.close", False)


def stop(browser: GameBrowser) -> None:
    if not browser.ev(S + ".running"):
        return
    window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.stop")
    browser.wait("!" + S + ".running")
    window(browser, "Assistant", "assistant.close", False)


def mismatch_case(browser: GameBrowser, backend: str, case: dict) -> dict:
    saved = configure(browser, case, matching=False)
    target = arrange(browser, backend, case)
    before = quantities(browser)
    sequence = browser.ev(R + ".last_action_seq")
    start(browser)
    for _ in range(3):
        clock(browser, backend, "advance", 1_000)
    status = browser.ev(S)
    after = quantities(browser)
    actions = browser.ev(
        "JSON.parse(window.xlqy_action_history("
        + str(sequence)
        + ")).events.filter(e=>e.target_id==="
        + json.dumps(target["id"])
        + ")"
    )
    stop(browser)
    assert status.get("target_entity_id") != target["id"], status
    assert before == after, (before, after)
    assert actions == [], actions
    return {
        "saved": saved,
        "target": target,
        "inventory_unchanged": before == after,
        "target_rejected": status.get("target_entity_id") != target["id"],
        "actions": actions,
    }


def successful_case(
    browser: GameBrowser, backend: str, output: Path, case: dict
) -> dict:
    saved = configure(browser, case, matching=True)
    target = arrange(browser, backend, case)
    before = quantities(browser)
    sequence = browser.ev(R + ".last_action_seq")
    statistics_before = browser.ev(S + ".statistics")
    start(browser)
    target_seen = False
    for _ in range(30):
        clock(browser, backend, "advance", 100)
        status = browser.ev(S)
        target_seen |= status.get("target_entity_id") == target["id"]
        if browser.ev(R + ".cast_preparation!==null"):
            break
    preparing = browser.ev(R + ".cast_preparation")
    assert preparing is not None, browser.ev(S)
    assert preparing["skill_id"] == case["skill"], preparing
    assert preparing["actor_action"] == case["action"], preparing
    assert preparing["duration_ms"] == 5_000, preparing
    assert target_seen, browser.ev(S)
    preparing_sequence = browser.ev(R + ".last_action_seq")
    clock(browser, backend, "advance", 1_800)
    mid = browser.ev(
        "(()=>{const r="
        + R
        + ";return {preparation:r.cast_preparation,frame:r.player.action_frame};})()"
    )
    assert 0 < mid["preparation"]["fraction"] < 1, mid
    screenshot = output / f"{case['kind']}-mid-action.png"
    browser.pw("screenshot", "--filename", str(screenshot))
    clock(browser, backend, "advance", 3_200)
    browser.wait(
        "(()=>{const r="
        + R
        + ";return r.last_action_seq>"
        + str(preparing_sequence)
        + "&&r.last_action?.target_id==="
        + json.dumps(target["id"])
        + "&&[3,4].includes(r.last_action?.result_code)&&r.cast_preparation===null;})()"
    )
    terminal = browser.ev(R + ".last_action")
    clock(browser, backend, "advance", 100)
    # The original Assistant publishes its accumulated counters only when the
    # statistics page asks for a refresh; the live runtime intentionally does
    # not rewrite that UI projection after every action.
    window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.助手统计")
    browser.click("assistant.statistics.refresh")
    browser.wait(
        S
        + f".statistics.{case['stat']}>"
        + str(statistics_before[case["stat"]])
    )
    statistics_after = browser.ev(S + ".statistics")
    window(browser, "Assistant", "assistant.close", False)
    after = quantities(browser)
    stop(browser)
    assert terminal["skill_id"] == case["skill"], terminal
    assert terminal["result_code"] in {3, 4}, terminal
    assert statistics_after[case["stat"]] > statistics_before[case["stat"]], (
        statistics_before,
        statistics_after,
    )
    if terminal["result_code"] == 3:
        item = terminal["item_name"]
        assert item, terminal
        assert after.get(item, 0) - before.get(item, 0) == terminal["quantity"], (
            before,
            after,
            terminal,
        )
    else:
        assert before == after, (before, after, terminal)
    history = browser.ev(
        "JSON.parse(window.xlqy_action_history("
        + str(sequence)
        + ")).events.filter(e=>e.target_id==="
        + json.dumps(target["id"])
        + ")"
    )
    return {
        "saved": saved,
        "target": target,
        "target_seen": target_seen,
        "preparing": preparing,
        "mid": mid,
        "terminal": terminal,
        "inventory_before": before,
        "inventory_after": after,
        "statistics_before": statistics_before,
        "statistics_after": statistics_after,
        "history": history,
        "screenshot": {"file": screenshot.name, "sha256": sha256(screenshot)},
    }


def assess(report: dict) -> dict[str, bool]:
    cases = report["cases"]
    checks = {
        "gather_mine_skin_completed": set(cases) == {"gather", "mine", "skin"}
        and all(row["terminal"]["result_code"] in {3, 4} for row in cases.values()),
        "all_targets_selected_by_assistant": all(
            row["target_seen"] for row in cases.values()
        ),
        "all_source_five_second_actions": all(
            row["preparing"]["duration_ms"] == 5_000
            and row["preparing"]["skill_id"]
            == next(case["skill"] for case in CASES if case["kind"] == kind)
            for kind, row in cases.items()
        ),
        "all_authoritative_rewards_reconcile": all(
            row["inventory_before"] == row["inventory_after"]
            if row["terminal"]["result_code"] == 4
            else row["inventory_after"].get(row["terminal"]["item_name"], 0)
            - row["inventory_before"].get(row["terminal"]["item_name"], 0)
            == row["terminal"]["quantity"]
            for row in cases.values()
        ),
        "all_activity_statistics_incremented": all(
            row["statistics_after"][case["stat"]]
            > row["statistics_before"][case["stat"]]
            for case in CASES
            for row in [cases[case["kind"]]]
        ),
        "exact_filters_reject_mismatches": set(report["mismatches"])
        == {"gather", "mine"}
        and all(
            row["inventory_unchanged"]
            and row["target_rejected"]
            and not row["actions"]
            for row in report["mismatches"].values()
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def validate_urls(url: str, backend_url: str) -> tuple[str, str]:
    page = urlsplit(url)
    backend = urlsplit(backend_url)
    query = parse_qs(page.query)
    origin = f"{backend.scheme}://{backend.netloc}"
    if (
        backend.scheme != "http"
        or backend.path not in ("", "/")
        or query.get("server-port") != [str(backend.port)]
        or query.get("asset-base") != [os.environ.get("XLQY_STATIC_ASSET_BASE", origin).rstrip("/")]
        or query.get("debug-simulation") != ["1"]
    ):
        raise ValueError("client URL is not bound to the isolated debug backend")
    return url, origin


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    assert not args.work_dir.exists(), "preserve task-specific browser state"
    assert not args.out.exists(), "preserve prior evidence"
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    url, backend = validate_urls(args.url, args.backend_url)

    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(args.work_dir)
    account = "ar" + uuid.uuid4().hex[:8]
    report: dict[str, object] = {
        "status": "running",
        "scope": "current-source-original-assistant-resource-activities",
        "account": account,
        "chrome": chrome,
        "mismatches": {},
        "cases": {},
    }
    paused = False
    opened = False
    try:
        browser.pw("open", url)
        opened = True
        report["player"] = create_character(browser, account)
        report["starter"] = {
            "level": browser.ev(R + ".hud.level"),
            "map": browser.ev(R + ".map.name"),
        }
        clock(browser, backend, "pause")
        paused = True
        for case in CASES:
            if case["filter"]:
                report["mismatches"][case["kind"]] = mismatch_case(
                    browser, backend, case
                )
            report["cases"][case["kind"]] = successful_case(
                browser, backend, args.out, case
            )
            print(f"{case['kind']}: passed", flush=True)
        report["checks"] = assess(report)
        report.update(status="passed", passed=True)
    except Exception as error:
        report.update(status="failed", passed=False, error=repr(error))
        try:
            report["failure"] = {
                "session": browser.ev("JSON.parse(window.xlqy_session_state())"),
                "render": browser.ev(R),
                "ui": browser.ev("JSON.parse(window.xlqy_ui_state())"),
            }
            browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            stop(browser)
        except Exception as cleanup_error:  # noqa: BLE001
            report.update(status="failed", passed=False, cleanup_error=repr(cleanup_error))
        if paused:
            try:
                clock(browser, backend, "resume")
            except Exception as resume_error:  # noqa: BLE001
                report.update(status="failed", passed=False, resume_error=repr(resume_error))
        dump(args.out / "report.json", report)
        if opened:
            try:
                browser.pw("close")
            except subprocess.CalledProcessError:
                pass
        print(json.dumps({"status": report["status"], "account": account}))


if __name__ == "__main__":
    main()
