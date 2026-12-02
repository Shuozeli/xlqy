"""Source Assistant Gather/Mine/Skin lost-target cancellation in real Chrome.

Run only against the attested isolated debug server. Importing this module never
opens Chrome or changes server state; ``main`` does that after all preflight gates.
"""

from __future__ import annotations

import os
import argparse
import hashlib
import ipaddress
import json
import re
import shlex
import subprocess
import uuid
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


ROOT = Path(__file__).resolve().parents[2]
HOST = "dev.example.com"
BACKEND_PORT = 14827
R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"
S = R + ".assistant_status_ui"
ACTIVITIES = ("pickup", "skin", "gather", "mine", "combat")
CASES = (
    {"kind": "gather", "code": 2, "mode": "gather", "name": "并蒂莲",
     "interaction": "gather", "skill": "生活/采集", "action": "采集"},
    {"kind": "mine", "code": 3, "mode": "dig", "name": "初级矿藏",
     "interaction": "dig", "skill": "生活/挖矿", "action": "采矿"},
    {"kind": "skin", "code": 1, "mode": "peel", "name": "野兔",
     "interaction": "passive_attack", "skill": "生活/剥取", "action": "采集"},
)


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def save(path: Path, report: dict) -> None:
    path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def validate_source_cases() -> dict:
    """Pin the fixture's index zero to the actual source-backed catalogues."""
    gathering_path = ROOT / "data/gathering/catalogue.json"
    peeling_path = ROOT / "data/gathering/peeling.json"
    gathering = json.loads(gathering_path.read_text(encoding="utf-8"))
    peeling = json.loads(peeling_path.read_text(encoding="utf-8"))
    assert gathering["schema_version"] == peeling["schema_version"] == 1
    categories = {row["id"]: row for row in gathering["categories"]}
    categories["peel"] = peeling["category"]
    for case in CASES:
        category = categories[case["mode"]]
        assert category["skill_id"] == case["skill"], case
        assert category["ready_seconds"] == 5, case
        assert category["tables"][0]["name"] == case["name"], case
        assert category["tables"][0]["required_level"] == 0, case
    return {
        "gathering_sha256": digest(gathering_path),
        "peeling_sha256": digest(peeling_path),
        "ready_seconds": 5,
        "index": 0,
        "cases": [dict(case) for case in CASES],
    }


def validate_isolated_backend(
    url: str, backend_url: str, pid: int, binary: Path,
    expected_sha256: str, storage_namespace: str,
) -> dict:
    """Fail before Chrome or HTTP mutation if the target is not our debug server."""
    page, backend = urlsplit(url), urlsplit(backend_url)
    query = parse_qs(page.query)
    origin = f"{backend.scheme}://{backend.netloc}"
    assert page.scheme == backend.scheme == "http"
    assert page.hostname == backend.hostname == HOST
    assert page.port == 9391 and backend.port == BACKEND_PORT
    assert page.path == "/xlqy-assistant-exchange-20261010a/"
    assert backend.path in ("", "/") and not backend.query and not backend.fragment
    assert query.get("server-port") == [str(BACKEND_PORT)]
    assert query.get("asset-base") == [os.environ.get("XLQY_STATIC_ASSET_BASE", origin).rstrip("/")]
    assert query.get("debug-simulation") == ["1"]
    assert "ws-url" not in query and "server-hostname" not in query
    assert pid > 1 and binary.is_file()
    assert re.fullmatch(r"[0-9a-f]{64}", expected_sha256)
    assert digest(binary) == expected_sha256, "wrong release binary"
    assert re.fullmatch(r"[a-zA-Z0-9_]+", storage_namespace)

    command = subprocess.run(
        ["ps", "-p", str(pid), "-o", "command="], check=True,
        capture_output=True, text=True,
    ).stdout.strip()
    tokens = shlex.split(command)
    assert tokens and "--debug-simulation" in tokens
    assert "--ws-plain-bind" in tokens and "--storage-url" in tokens
    bound = tokens[tokens.index("--ws-plain-bind") + 1]
    bound_ip, separator, bound_port = bound.rpartition(":")
    assert separator and int(bound_port) == BACKEND_PORT
    assert ipaddress.ip_address(bound_ip) in ipaddress.ip_network("100.64.0.0/10")
    storage_url = tokens[tokens.index("--storage-url") + 1]
    assert storage_url.startswith("sqlite:") and storage_url.endswith(f"/{storage_namespace}.sqlite3"), \
        "wrong isolated save"
    cwd_lines = subprocess.run(
        ["lsof", "-a", "-p", str(pid), "-d", "cwd", "-Fn"],
        check=True, capture_output=True, text=True,
    ).stdout.splitlines()
    cwd = [line[1:] for line in cwd_lines if line.startswith("n")]
    assert len(cwd) == 1
    assert (Path(cwd[0]) / tokens[0]).resolve() == binary.resolve()
    listeners = subprocess.run(
        ["lsof", "-nP", "-t", f"-iTCP:{BACKEND_PORT}", "-sTCP:LISTEN"],
        check=True, capture_output=True, text=True,
    ).stdout.splitlines()
    assert listeners == [str(pid)], "isolated listener owner changed"
    for checked_url in (url, origin + "/"):
        with urlopen(Request(checked_url, method="HEAD"), timeout=10) as response:
            assert response.status == 200
    return {"server_pid": pid, "server_binary_sha256": expected_sha256,
            "backend_origin": origin, "backend_port": BACKEND_PORT,
            "storage_namespace": storage_namespace, "isolated_listener_verified": True}


def control(backend: str, route: str, **query: object) -> None:
    url = backend.rstrip("/") + "/debug/simulation/" + route
    if query:
        url += "?" + urlencode(query)
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        body = response.read()
        assert response.status == 204 and not body, (route, response.status, body)


def clock(browser: GameBrowser, backend: str, command: str, milliseconds: int = 0) -> None:
    before = browser.ev(R + ".timeline.seconds") if command == "advance" else None
    browser.ev("window.xlqy_time('advance',0);true")
    route = f"advance/{milliseconds}" if command == "advance" else command
    control(backend, route)
    browser.ev("window.xlqy_time(" + json.dumps(command) + f",{milliseconds});true")
    if command in ("pause", "resume"):
        browser.wait(R + ".timeline.paused===" + str(command == "pause").lower())
    else:
        browser.wait(f"Math.abs({R}.timeline.seconds-{before + milliseconds / 1000})<0.0005")


def window(browser: GameBrowser, name: str, control_id: str, opened: bool = True) -> None:
    if (name in browser.ev("JSON.parse(window.xlqy_ui_state()).open")) != opened:
        browser.click(control_id)
    browser.wait("JSON.parse(window.xlqy_ui_state()).open.includes("
                 + json.dumps(name) + ")===" + str(opened).lower())


def create_character(browser: GameBrowser, account: str) -> str:
    name = "Al" + account[-8:]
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


def set_flag(browser: GameBrowser, expression: str, control_id: str, enabled: bool) -> None:
    if bool(browser.ev(C + "." + expression)) != enabled:
        browser.click(control_id)


def configure(browser: GameBrowser, case: dict) -> dict:
    window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.基本设置")
    activities = {row["kind"]: row for row in browser.ev(C + ".draft_activities")}
    for code, kind in enumerate(ACTIVITIES):
        if bool(activities[kind]["enabled"]) != (kind == case["kind"]):
            browser.click(f"assistant.activity.{code}.toggle")
    for expression, control_id in (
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
        set_flag(browser, expression, control_id, False)
    browser.click("assistant.tab.保护助手")
    set_flag(browser, "draft_efficiency.enabled", "assistant.efficiency.enabled", False)
    if case["kind"] != "skin":
        browser.click("assistant.tab.过滤助手")
        browser.click(f"assistant.filters.{case['code']}.lines")
        browser.pw("press", "Meta+a")
        browser.pw("press", "Backspace")
        browser.pw("type", case["name"])
        activity = next(row for row in browser.ev(C + ".draft_activities")
                        if row["kind"] == case["kind"])
        if activity["name_filter_enabled"] is not True:
            browser.click(f"assistant.filters.{case['code']}.enabled")
    browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    saved = browser.ev(C + ".saved_activities")
    assert {row["kind"] for row in saved if row["enabled"]} == {case["kind"]}, saved
    selected = next(row for row in saved if row["kind"] == case["kind"])
    if case["kind"] != "skin":
        assert selected["name_filter_enabled"] is True, selected
        assert selected["include_exact_names"] == [case["name"]], selected
    window(browser, "Assistant", "assistant.close", False)
    return selected


def start(browser: GameBrowser) -> None:
    window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.start")
    browser.wait(S + ".running===true")
    window(browser, "Assistant", "assistant.close", False)


def stop(browser: GameBrowser) -> None:
    if browser.ev(S + ".running"):
        window(browser, "Assistant", "hud.assistant-toggle")
        browser.click("assistant.stop")
        browser.wait(S + ".running===false")
        window(browser, "Assistant", "assistant.close", False)


def target_id(case: dict) -> str:
    return f"entity/npc-spawn/debug-resource-showcase/{case['mode']}/000"


def inventory(view: dict) -> dict[str, int]:
    counts: dict[str, int] = {}
    for item in view["inventory_state"]["bag"]:
        counts[item["name"]] = counts.get(item["name"], 0) + item["quantity"]
    return counts


def asset_gate(view: dict, case: dict) -> dict:
    target = next((row for row in view["entities"] if row["id"] == target_id(case)), None)
    sprites = view["actor_sprites"]
    gate = {
        "player_drawn": view["player"]["sprite_drawn"],
        "player_frame_url": view["player"]["frame_url"],
        "map_ready": view["map"]["ready"],
        "map_background": view["map"]["background"],
        "map_textures": view["map"]["textures"],
        "actor_count": view["actor_count"],
        "actor_sprites": sprites,
        "unavailable": [row["id"] for row in view["entities"]
                        if not row["has_sprite"] or row["rendered_as"] != "sprite"],
        "target": target,
    }
    assert gate["player_drawn"] is True and gate["player_frame_url"], gate
    assert gate["map_ready"] is True, gate
    assert gate["map_background"]["ready"] is True, gate
    assert gate["map_background"]["failed"] == 0, gate
    assert gate["map_textures"]["failed"] == 0, gate
    assert sprites == {"loaded": view["actor_count"], "loading": 0,
                       "failed": 0, "not_loaded": 0}, gate
    assert gate["unavailable"] == [], gate
    assert target is not None and target["name"] == case["name"], gate
    assert target["interaction"] == case["interaction"], gate
    assert target["has_sprite"] is True and target["rendered_as"] == "sprite", gate
    assert target["frame_url"], gate
    if case["kind"] == "skin":
        assert target["kind"] == "corpse" and target["hp"] == 0, gate
        assert target["state"] == 8, gate
    return gate


def history(browser: GameBrowser, cursor: int) -> dict:
    result = browser.ev(f"JSON.parse(window.xlqy_action_history({cursor}))")
    assert result["gap"] is False and result["latest"] >= cursor, result
    return result


def snapshot(browser: GameBrowser) -> dict:
    view = browser.ev(R)
    return {
        "timeline": view["timeline"], "player": view["player"],
        "cast": view["cast_preparation"], "last_action": view["last_action"],
        "last_action_seq": view["last_action_seq"],
        "assistant": view["assistant_status_ui"],
        "target_ids": [row["id"] for row in view["entities"]],
        "inventory": inventory(view),
    }


def arrange(browser: GameBrowser, backend: str, case: dict) -> dict:
    before = browser.ev(R)
    x, y = before["player"]["confirmed"]
    assert before["player"]["moving"] is False
    control(backend, "resources/showcase", map=before["map"]["name"],
            x=round(x), y=round(y), mode=case["mode"], index=0,
            direction=6, full="false")
    identifier = target_id(case)
    browser.wait(R + ".entities.some(e=>e.id===" + json.dumps(identifier) + ")")
    browser.ready()
    return asset_gate(browser.ev(R), case)


def assess(report: dict) -> dict[str, bool]:
    cases = report["cases"]
    checks = {"all_source_modes": set(cases) == {case["kind"] for case in CASES}}
    if not checks["all_source_modes"]:
        raise AssertionError(checks)
    for case in CASES:
        row = cases.get(case["kind"], {})
        gate = row.get("source_gate", {})
        gate_target = gate.get("target") or {}
        identifier = target_id(case)
        preparing = row.get("preparing", {})
        cleared = row.get("cleared", {})
        cancelled = row.get("cancelled", {})
        deadline = row.get("after_deadline", {})
        accepted = row.get("accepted_events", [])
        events = row.get("events", [])
        cancellations = [event for event in events if event.get("target_id") == identifier
                         and event.get("reason") == "interrupted-by-action"]
        prefix = events[:events.index(cancellations[0])] if cancellations else events
        common = case["kind"] + "_"
        checks[common + "source_and_images"] = bool(
            gate_target.get("id") == identifier
            and gate_target["name"] == case["name"]
            and gate_target["interaction"] == case["interaction"]
            and (case["kind"] != "skin" or
                 (gate_target["kind"] == "corpse" and gate_target["hp"] == 0
                  and gate_target["state"] == 8))
            and gate["player_drawn"] is True and gate["player_frame_url"]
            and gate["map_ready"] is True
            and gate["map_background"]["ready"] is True
            and gate["map_background"]["failed"] == 0
            and gate["map_textures"]["failed"] == 0
            and gate["actor_sprites"]["loaded"] == gate["actor_count"]
            and gate["actor_sprites"]["loading"] == 0
            and gate["actor_sprites"]["failed"] == 0
            and gate["actor_sprites"]["not_loaded"] == 0
            and gate["unavailable"] == []
            and gate_target["has_sprite"] is True
            and gate_target["rendered_as"] == "sprite"
            and gate_target["frame_url"]
        )
        checks[common + "assistant_started_source_bar"] = bool(
            preparing.get("assistant", {}).get("running") is True
            and preparing["assistant"]["target_entity_id"] == identifier
            and preparing.get("cast", {}).get("skill_id") == case["skill"]
            and preparing["cast"]["actor_action"] == case["action"]
            and preparing["cast"]["duration_ms"] == 5_000
            and preparing["cast"]["elapsed_ms"] < 4_000
            and preparing["player"]["action_phase"] == "resource-loop"
            and len(accepted) == 1
            and accepted[0]["target_id"] == identifier
            and accepted[0]["skill_id"] == case["skill"]
            and accepted[0]["kind_code"] == 3
            and accepted[0]["result_code"] == 1
            and accepted[0]["reason"] == "preparing"
        )
        checks[common + "clear_only_removes_target"] = bool(
            identifier not in cleared.get("target_ids", [])
            and cleared.get("cast") is not None
            and cleared.get("cast", {}).get("cast_id") == preparing.get("cast", {}).get("cast_id")
            and cleared["cast"]["elapsed_ms"] < 4_000
            and cleared["last_action_seq"] == preparing["last_action_seq"]
            and cleared["inventory"] == preparing["inventory"]
        )
        checks[common + "next_callback_cancels_and_stands"] = bool(
            abs(cancelled.get("timeline", {}).get("seconds", -10)
                - cleared.get("timeline", {}).get("seconds", 10) - 1) < 0.001
            and cancelled.get("cast") is None
            and cancelled.get("player", {}).get("action") == "站立"
            and cancelled["player"]["action_phase"] != "resource-loop"
            and cancelled.get("assistant", {}).get("target_entity_id") == ""
            and len(cancellations) == 1
            and len(accepted) == 1
            and cancellations[0]["skill_id"] == case["skill"]
            and cancellations[0]["kind_code"] == 3
            and cancellations[0]["result_code"] == 2
            and cancellations[0]["item_name"] == ""
            and cancellations[0]["quantity"] == 0
            and cancellations[0]["seq"] > accepted[0]["seq"]
        )
        checks[common + "no_prior_counterattack"] = bool(
            cancellations and not any(event.get("kind_code") in (1, 2) for event in prefix)
        )
        checks[common + "no_reward_even_after_deadline"] = bool(
            preparing.get("inventory") == cancelled.get("inventory") == deadline.get("inventory")
            and deadline.get("cast") is None
            and deadline.get("timeline", {}).get("seconds", 0)
            >= preparing.get("timeline", {}).get("seconds", 0) + 5
            and not any(event.get("target_id") == identifier
                        and event.get("result_code") in (3, 4, 5) for event in row.get("all_events", []))
        )
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def run_case(browser: GameBrowser, backend: str, out: Path, case: dict) -> dict:
    saved = configure(browser, case)
    gate = arrange(browser, backend, case)
    before = snapshot(browser)
    cursor = history(browser, 0)["latest"]
    start(browser)
    selected = False
    for _ in range(30):
        clock(browser, backend, "advance", 100)
        status = browser.ev(S)
        selected |= status.get("target_entity_id") == target_id(case)
        if browser.ev(R + ".cast_preparation!==null"):
            break
    preparing = snapshot(browser)
    assert selected and preparing["cast"] is not None, preparing
    assert preparing["cast"]["skill_id"] == case["skill"], preparing
    assert preparing["cast"]["duration_ms"] == 5_000, preparing
    assert preparing["cast"]["elapsed_ms"] < 4_000, preparing
    accepted_history = history(browser, cursor)
    accepted = [event for event in accepted_history["events"]
                if event["target_id"] == target_id(case) and event["reason"] == "preparing"]
    assert len(accepted) == 1, accepted_history
    screenshot = out / f"{case['kind']}-before-clear.png"
    browser.pw("screenshot", "--filename", str(screenshot))

    # The only target mutation in this scenario is the debug-only clear route.
    control(backend, "resources/clear", map=browser.ev(R + ".map.name"))
    browser.wait("!" + R + ".entities.some(e=>e.id===" + json.dumps(target_id(case)) + ")")
    cleared = snapshot(browser)
    assert cleared["cast"] is not None, cleared
    assert cleared["last_action_seq"] == preparing["last_action_seq"], cleared
    assert cleared["cast"]["elapsed_ms"] < 4_000, cleared

    clock(browser, backend, "advance", 1_000)
    browser.wait("(()=>{const r=" + R + ";return r.last_action_seq>"
                 + str(cleared["last_action_seq"])
                 + "&&r.last_action?.target_id===" + json.dumps(target_id(case))
                 + "&&r.last_action?.reason==='interrupted-by-action'"
                   "&&r.cast_preparation===null;})()")
    browser.wait(S + ".target_entity_id===''&&" + R + ".player.action==='站立'")
    cancelled = snapshot(browser)
    after_cancel_history = history(browser, cursor)
    assert cancelled["player"]["action"] == "站立", cancelled
    assert cancelled["assistant"]["target_entity_id"] == "", cancelled
    assert cancelled["inventory"] == before["inventory"], cancelled

    # Leave the Assistant running through the old five-second effect deadline.
    clock(browser, backend, "advance", 5_000)
    after_deadline = snapshot(browser)
    all_history = history(browser, cursor)
    row = {
        "mode": case["kind"], "source_gate": gate, "saved_activity": saved,
        "before": before, "preparing": preparing, "cleared": cleared,
        "cancelled": cancelled, "after_deadline": after_deadline,
        "accepted_events": accepted, "events": after_cancel_history["events"],
        "all_events": all_history["events"],
        "screenshot": {"file": screenshot.name, "sha256": digest(screenshot)},
    }
    stop(browser)
    return row


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--server-pid", type=int, required=True)
    parser.add_argument("--server-binary", type=Path, required=True)
    parser.add_argument("--expected-server-sha256", required=True)
    parser.add_argument("--storage-namespace", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    args.server_binary = args.server_binary.resolve()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve prior evidence"
    source = validate_source_cases()
    attestation = validate_isolated_backend(
        args.url, args.backend_url, args.server_pid, args.server_binary,
        args.expected_server_sha256, args.storage_namespace,
    )
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    browser = GameBrowser(args.work_dir)
    report: dict = {"status": "running", "browser_e2e": False,
                    "scope": "source-assistant-resource-lost-target",
                    "source": source, "server": attestation, "cases": {}}
    paused = False
    opened = False
    try:
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        report["chrome_status"] = subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True,
        ).stdout.strip()
        browser.pw("open", args.url)
        opened = True
        account = "al" + uuid.uuid4().hex[:12]
        report["account"] = account
        report["character"] = create_character(browser, account)
        clock(browser, args.backend_url, "pause")
        paused = True
        for case in CASES:
            report["cases"][case["kind"]] = run_case(browser, args.backend_url, args.out, case)
            print(f"{case['kind']}: lost-target cancellation passed", flush=True)
        report["checks"] = assess(report)
        report.update(status="passed", browser_e2e=True)
    except Exception as error:
        report.update(status="failed", browser_e2e=False, error=repr(error))
        if opened:
            try:
                report["failure_render"] = browser.ev(R)
                browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
            except Exception as diagnostic_error:  # noqa: BLE001
                report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if opened:
            try:
                stop(browser)
            except Exception as cleanup_error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              assistant_cleanup_error=repr(cleanup_error))
        if paused:
            try:
                clock(browser, args.backend_url, "resume")
            except Exception as cleanup_error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              clock_cleanup_error=repr(cleanup_error))
        if opened:
            try:
                browser.pw("close")
            except Exception as cleanup_error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              browser_cleanup_error=repr(cleanup_error))
        save(args.out / "report.json", report)
        print(json.dumps({"status": report["status"],
                          "report": str(args.out / "report.json")}))
    if report["status"] != "passed":
        raise RuntimeError("lost-target proof cleanup failed")


if __name__ == "__main__":
    main()
