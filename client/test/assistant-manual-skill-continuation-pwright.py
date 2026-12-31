"""Real Chrome/Pwright proof that a manual skill does not stop source Assistant.

The paired ignored Rust integration test seeds the existing right-click skill
world, pauses its production server clock, and supplies its provenance. This
probe sends a real right click and a real F1 press, observes typed action/transport receipts, and
advances only the ordinary 40 ms scheduler frames to the next MainLoop. It
never invokes a synthetic Assistant tick or sends a wire packet from JS.
"""

from __future__ import annotations

import os
import argparse
import hashlib
import importlib.util
import json
import subprocess
import time
from pathlib import Path
from urllib.request import Request, urlopen

import assistant_motion_tools as MOTION
from gameplay_browser import GameBrowser, static_asset_base
from gameplay_browser.wasm import served_wasm_digest
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# The original C++ client source is not part of this repository; point
# XLQY_ORIGINAL_SOURCE at a local checkout to run the source gates.
ORIGINAL_SOURCE_ROOT = Path(
    os.environ.get("XLQY_ORIGINAL_SOURCE", "/path/to/original-source")
)


ROOT = Path(__file__).resolve().parents[2]
SOURCE = ORIGINAL_SOURCE_ROOT
SKILL_ID = "道家/剑术/003"
ACCOUNT = "right-click-account"
CHARACTER = "右键法术甲"
R = "JSON.parse(window.xlqy_render())"
S = R + ".assistant_status_ui"


def sibling(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


LIFECYCLE = sibling("assistant-control-dismount-pwright.py")
RIGHT = sibling("right-click-skill-pwright.py")


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def wasm_gate(browser: GameBrowser, expected_sha256: str) -> dict:
    # The release build serves the module as ordered parts (gameplay_browser.wasm).
    served = served_wasm_digest(browser)
    observed = served["sha256"]
    assert observed == expected_sha256, {
        "wasm_urls": served["urls"], "expected": expected_sha256, "observed": observed,
    }
    return {"url": served["urls"][0], "urls": served["urls"], "sha256": observed}


def source_gate() -> dict:
    skill_path = ROOT / "data/skills/道家/道家_剑术_003.json"
    skill = json.loads(skill_path.read_text(encoding="utf-8"))
    assert skill["id"] == SKILL_ID and skill["name"] == "青龙气"
    assert skill["target"] == "SELF_OR_CASTER_AREA"
    assert skill["levels"][0]["timing"]["cooldown"] == 30
    game = SOURCE / "GameClient/Src/GameMain.cpp"
    assistant = SOURCE / "GameClient/Src/Assistant.cpp"
    game_text = game.read_text(encoding="latin-1")
    assistant_text = assistant.read_text(encoding="latin-1")
    right_click = game_text.split("if (Button == mbRight)", 1)[1].split(
        "void __fastcall KmGame::OnMouseMove", 1
    )[0]
    mainloop = assistant_text.split("void TAutoForm::MainLoop", 1)[1].split(
        "void TAutoForm::OnNormal", 1
    )[0]
    assert "UseQuickSkill(m_UseSkill);" in right_click
    assert "RunCheck" not in right_click and "m_Running" not in right_click
    assert "m_Spc.DoCommand(NPC_ATTACK" in game_text
    assert "m_Running = true;" in assistant_text
    assert "if (!m_Running)" in mainloop and "m_Stat.RunTime++;" in mainloop
    return {
        "skill_id": SKILL_ID,
        "skill_sha256": sha256(skill_path),
        "source_game_sha256": sha256(game),
        "source_assistant_sha256": sha256(assistant),
        "source_mainloop": "Assistant.cpp:420-476",
        "source_manual_skill": "GameMain.cpp:758-787",
    }


def fixture_gate(declaration: Path, provenance: Path) -> dict:
    world = json.loads(declaration.read_text(encoding="utf-8"))
    seeded = json.loads(provenance.read_text(encoding="utf-8"))
    assert world["format"] == "xlqy-test-world"
    assert world["id"] == seeded["world_id"] == "skills/right-click-targetless"
    assert seeded["declaration_sha256"] == sha256(declaration)
    assert seeded["random_seed"] == world["random_seed"] == 260928
    assert seeded["clock"] == world["clock"] == {
        "kind": "controlled", "unix_ms": 1790553600000,
    }
    assert seeded["resolved"]["character_count"] == 1
    assert len(seeded["initial_player_revisions"]) == 1
    assert seeded["storage_namespace"].startswith("xlqy3_test_world_")
    account = world["accounts"][0]
    character = account["characters"][0]
    assert account["id"] == ACCOUNT and account["password"] == {"kind": "test-default"}
    assert character["name"] == CHARACTER and character["profession"] == "taoist"
    assert character["location"]["map"] == "杭州城"
    assert {"slot": 0, "skill": SKILL_ID} in character["quick_skills"]
    assert {"skill": SKILL_ID, "level": 1} in character["skills"]
    return {
        "declaration_sha256": seeded["declaration_sha256"],
        "provenance_sha256": sha256(provenance),
        "world_id": seeded["world_id"],
        "storage_namespace": seeded["storage_namespace"],
        "random_seed": seeded["random_seed"],
        "clock": seeded["clock"],
    }


def action_since(browser: GameBrowser, after: int, result: str) -> dict:
    query = (
        "(()=>{const h=JSON.parse(window.xlqy_action_history("
        + str(after)
        + "));return !h.gap&&h.events.some(e=>e.kind==='skill'"
        + "&&e.skill_id==="
        + json.dumps(SKILL_ID)
        + "&&e.result==="
        + json.dumps(result)
        + ");})()"
    )
    browser.wait(query)
    history = browser.ev(f"JSON.parse(window.xlqy_action_history({after}))")
    assert history["gap"] is False, history
    matches = [
        row for row in history["events"]
        if row["kind"] == "skill"
        and row["skill_id"] == SKILL_ID
        and row["result"] == result
    ]
    assert len(matches) == 1, history
    return matches[0]


def right_click_skill(browser: GameBrowser) -> dict:
    point = RIGHT.blank_world_point(browser)
    browser.pw("hover-at", str(point["x"]), str(point["y"]))
    browser.settle_paint()
    browser.pw("click-at", str(point["x"]), str(point["y"]), "--button", "right")
    return {"driver": "real-pointer", "button": "right", "point": point}


def press_skill_key(browser: GameBrowser) -> dict:
    browser.activate()
    browser.pw("press", "F1")
    browser.settle_paint()
    return {"driver": "real-keyboard", "key": "F1"}


def refresh_statistics(browser: GameBrowser) -> dict:
    """Publish the source statistics snapshot; it is not pushed each second."""
    before = browser.ev(S + ".statistics.sequence")
    LIFECYCLE.window(browser)
    browser.click("assistant.tab.助手统计")
    browser.click("assistant.statistics.refresh")
    browser.wait(S + f".statistics.sequence>{before}")
    observed = browser.ev(S + ".statistics")
    LIFECYCLE.window(browser, False)
    return observed


def next_natural_mainloop(browser: GameBrowser, backend: str) -> dict:
    before = MOTION.scheduler_phase(backend, CHARACTER)
    current = before
    client_seconds = browser.ev(R + ".timeline.seconds")
    assert browser.ev(R + ".timeline.paused") is True
    # The Rust support process pauses immediately after startup, rather than
    # booting paused at a 40 ms boundary. A frame may therefore process one
    # or two overdue world deadlines; require their ordinary acknowledgment
    # without assuming a fixed world-frame-count delta.
    for frames in range(1, 31):
        target = current["sim_ms"] + 40
        with urlopen(
            Request(backend.rstrip("/") + "/debug/simulation/advance/40", method="POST"),
            timeout=30,
        ) as response:
            assert response.status == 204 and not response.read()
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            current = MOTION.scheduler_phase(backend, CHARACTER)
            assert current["sim_ms"] == target, "external clock mutation"
            if (
                current["world_next_frame_due_ms"] > target
                and current["next_assistant_poll_due_ms"] > target
            ):
                break
            time.sleep(0.01)
        else:
            raise AssertionError(f"natural source scheduler missed frame: {current}")
        if current["mainloop_counter"] > before["mainloop_counter"]:
            break
    else:
        raise AssertionError(f"no natural Assistant MainLoop within 30 frames: {current}")
    assert current["mainloop_counter"] == before["mainloop_counter"] + 1
    browser.activate()
    browser.ev(f"window.xlqy_time('advance',{frames * 40});true")
    expected = client_seconds + frames * 0.04
    browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")
    return {
        "before": before, "after": current, "frames": frames,
        "server_delta_ms": current["sim_ms"] - before["sim_ms"],
        "browser_delta_ms": frames * 40,
        "scheduler": "ordinary 40 ms world frames and one 1 Hz MainLoop callback",
    }


def finish_source_release_tail(browser: GameBrowser, backend: str) -> dict:
    """Advance ordinary frames past the 240 ms Magic tail, not another tick."""
    before = MOTION.scheduler_phase(backend, CHARACTER)
    current = before
    client_seconds = browser.ev(R + ".timeline.seconds")
    for _ in range(10):
        target = current["sim_ms"] + 40
        with urlopen(
            Request(backend.rstrip("/") + "/debug/simulation/advance/40", method="POST"),
            timeout=30,
        ) as response:
            assert response.status == 204 and not response.read()
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            current = MOTION.scheduler_phase(backend, CHARACTER)
            assert current["sim_ms"] == target, "external clock mutation"
            if (
                current["world_next_frame_due_ms"] > target
                and current["next_assistant_poll_due_ms"] > target
            ):
                break
            time.sleep(0.01)
        else:
            raise AssertionError(f"source release tail missed natural frame: {current}")
    assert current["mainloop_counter"] == before["mainloop_counter"]
    browser.activate()
    browser.ev("window.xlqy_time('advance',400);true")
    browser.wait(f"Math.abs({R}.timeline.seconds-{client_seconds + 0.4})<0.0005")
    return {"before": before, "after": current, "frames": 10,
            "server_delta_ms": 400, "browser_delta_ms": 400}


def running_same_run(before: dict, after: dict) -> bool:
    return (
        before["running"] is True
        and after["running"] is True
        and type(before["run_id"]) is int
        and before["run_id"] > 0
        and after["run_id"] == before["run_id"]
        and after["stop_reason"] != "manual_override"
    )


def assess(report: dict) -> dict[str, bool]:
    start = report["started"]["assistant"]
    accepted = report["after_accepted"]["assistant"]
    first_tick = report["after_first_tick"]["assistant"]
    rejected = report["after_rejected"]["assistant"]
    second_tick = report["after_second_tick"]["assistant"]
    transport = report["transport"]
    checks = {
        "real_manual_skill": [
            (action["driver"], action.get("button") or action.get("key"))
            for action in report["pointer_actions"]
        ] == [("real-pointer", "right"), ("real-keyboard", "F1")],
        "accepted_typed_skill": report["accepted"]["result"] == "accepted"
        and report["accepted"]["skill_id"] == SKILL_ID,
        "accepted_keeps_run": running_same_run(start, accepted)
        and accepted["runtime_revision"] == start["runtime_revision"],
        "first_natural_mainloop": (
            report["first_tick"]["after"]["mainloop_counter"]
            == report["first_tick"]["before"]["mainloop_counter"] + 1
            and report["first_statistics_refresh"]["sequence"]
            > accepted["statistics"]["sequence"]
            and first_tick["statistics"]["running_ms"]
            > accepted["statistics"]["running_ms"]
            and running_same_run(start, first_tick)
        ),
        "source_release_tail": (
            report["release_tail"]["frames"] == 10
            and report["release_tail"]["server_delta_ms"] == 400
            and report["release_tail"]["after"]["mainloop_counter"]
            == report["release_tail"]["before"]["mainloop_counter"]
        ),
        "rejected_typed_skill": report["rejected"]["result"] == "rejected"
        and report["rejected"]["skill_id"] == SKILL_ID
        and report["rejected"]["reason"] == "cooldown",
        "rejection_keeps_run": running_same_run(start, rejected)
        and rejected["runtime_revision"] == first_tick["runtime_revision"],
        "second_natural_mainloop": (
            report["second_tick"]["after"]["mainloop_counter"]
            == report["second_tick"]["before"]["mainloop_counter"] + 1
            and report["second_statistics_refresh"]["sequence"]
            > rejected["statistics"]["sequence"]
            and second_tick["statistics"]["running_ms"]
            > rejected["statistics"]["running_ms"]
            and running_same_run(start, second_tick)
        ),
        "no_manual_override_transport": transport["gap"] is False
        and not any(
            event.get("event") == "motion_stopped"
            and event.get("reason") == "manual_override"
            for event in transport["events"]
        ),
        "sprite_gate": all(
            phase["player"]["sprite_drawn"] is True
            and phase["actors"]["failed"] == 0
            for phase in (
                report["started"], report["after_accepted"],
                report["after_first_tick"], report["after_rejected"],
                report["after_second_tick"],
            )
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--expected-wasm-sha256", required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--fixture-provenance", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve prior evidence"
    source = source_gate()
    fixture = fixture_gate(args.fixture, args.fixture_provenance)
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run(
        [E2E_CHROME, "status"], check=True, capture_output=True, text=True
    ).stdout.strip()
    browser = GameBrowser(args.work_dir)
    browser.url = RIGHT.scenario_url(
        args.url, account=ACCOUNT, password="dev", character=CHARACTER,
        ws_url=args.ws_url, server_http_base=args.backend_url,
        # The game server serves no art (db643371b); the static origin does.
        asset_base=static_asset_base(args.url),
    )
    report: dict = {
        "status": "running",
        "scenario": "source-assistant-manual-skill-preserves-next-natural-mainloop",
        "source": source, "fixture": fixture, "chrome": chrome,
        "url": browser.url, "pointer_actions": [],
        "limitations": [
            "The fixed source-backed skill world contains no scripted screen fade, so this probe does not exercise the automatic ScreenFadeComplete ACK.",
            "This controlled-clock browser proof covers source right-click skill and its rejection, not every Web-only command or wall-clock load cadence.",
        ],
    }
    opened = False
    assistant_started = False
    try:
        # Arrange: the Rust harness has already paused an isolated production
        # server seeded from the declared world before any browser is opened.
        opened = True
        LIFECYCLE.open_existing_character(browser, ACCOUNT, CHARACTER)
        report["frontend_wasm"] = wasm_gate(browser, args.expected_wasm_sha256)
        browser.ev("window.xlqy_time('pause',0);true")
        browser.wait(R + ".timeline.paused===true")
        report["config"] = LIFECYCLE.set_isolated_config(
            browser, combat=False, auto_mount=False
        )
        LIFECYCLE.window(browser)
        browser.click("assistant.start")
        browser.wait(S + ".running===true")
        assistant_started = True
        LIFECYCLE.window(browser, False)
        report["started"] = LIFECYCLE.observation(browser)
        assert report["started"]["player"]["name"] == CHARACTER
        report["current_quick_skill"] = browser.ev(
            "JSON.parse(window.xlqy_ui_state()).current_quick_skill"
        )
        assert report["current_quick_skill"] == 0, "fixture must select source quick slot F1"
        action_seq = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
        transport_cursor = browser.ev("JSON.parse(window.xlqy_transport_history(0)).latest")

        # Act 1: the original right-click quick skill on actual blank map.
        report["pointer_actions"].append(right_click_skill(browser))
        report["accepted"] = action_since(browser, action_seq, "accepted")
        report["after_accepted"] = LIFECYCLE.observation(browser)
        assert running_same_run(
            report["started"]["assistant"],
            report["after_accepted"]["assistant"],
        ), report["after_accepted"]

        # Assert that the next decision came from the ordinary MainLoop
        # scheduler, not an explicit debug tick or an immediate UI projection.
        report["first_tick"] = next_natural_mainloop(browser, args.backend_url)
        report["first_statistics_refresh"] = refresh_statistics(browser)
        report["after_first_tick"] = LIFECYCLE.observation(browser)
        assert running_same_run(
            report["started"]["assistant"],
            report["after_first_tick"]["assistant"],
        ), report["after_first_tick"]
        report["release_tail"] = finish_source_release_tail(browser, args.backend_url)

        # Act 2: after the source Magic release tail, repeat before its
        # 30-second cooldown expires. The ordinary handler must reject it.
        # A 3.0 right click skips a cooling skill without asking the server;
        # an F key still sends exactly its own.
        action_seq = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
        report["pointer_actions"].append(press_skill_key(browser))
        report["rejected"] = action_since(browser, action_seq, "rejected")
        report["after_rejected"] = LIFECYCLE.observation(browser)
        report["second_tick"] = next_natural_mainloop(browser, args.backend_url)
        report["second_statistics_refresh"] = refresh_statistics(browser)
        report["after_second_tick"] = LIFECYCLE.observation(browser)
        report["transport"] = browser.ev(
            f"JSON.parse(window.xlqy_transport_history({transport_cursor}))"
        )
        report["checks"] = assess(report)
        screenshot = args.out / "manual-skill-assistant-continues.png"
        browser.pw("screenshot", "--filename", str(screenshot))
        report["screenshot"] = {"path": screenshot.name, "sha256": sha256(screenshot)}
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=repr(error))
        if opened:
            try:
                report["failure_render"] = browser.ev(R)
                browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
            except Exception as diagnostic_error:  # noqa: BLE001
                report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if opened and assistant_started:
            try:
                LIFECYCLE.window(browser)
                browser.click("assistant.stop")
                browser.wait(S + ".running===false")
            except Exception as cleanup_error:  # noqa: BLE001
                report.update(status="failed", cleanup_error=repr(cleanup_error))
        (args.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        if opened:
            try:
                browser.pw("close")
            except Exception as close_error:  # noqa: BLE001
                report["close_error"] = repr(close_error)
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
