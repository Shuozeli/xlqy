"""Chrome proof that adjacent RandomMove callbacks do not restart a live route.

The browser cannot observe an internal repeated DoRun/SendSpcRun call: a
correct no-new-plan continuation and a suppressed call look identical on the
current FlatBuffers stream. Pair this E2E with the reducer's same-ID AAA and
session's deferred-route AAA; never cite this E2E alone as DoRun-call proof.
"""

from __future__ import annotations

import os
import argparse
import hashlib
import importlib.util
import json
import shlex
import subprocess
import time
import uuid
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# The original C++ client source is not part of this repository; point
# XLQY_ORIGINAL_SOURCE at a local checkout to run the source gates.
ORIGINAL_SOURCE_ROOT = Path(
    os.environ.get("XLQY_ORIGINAL_SOURCE", "/path/to/original-source")
)


SOURCE = ORIGINAL_SOURCE_ROOT
R = "JSON.parse(window.xlqy_render())"
S = R + ".assistant_status_ui"
C = R + ".assistant_config_ui"


def sidecar(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CITY = sidecar("assistant-roaming-city-pwright.py")
LIVE = sidecar("assistant-live-occupancy-pwright.py")
RESOURCES = sidecar("assistant-resources-pwright.py")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def source_gate() -> dict:
    assistant = SOURCE / "GameClient/Src/Assistant.cpp"
    npc = SOURCE / "blade2/src/KmNpc.cpp"
    first = assistant.read_text(encoding="latin-1")
    second = npc.read_text(encoding="latin-1")
    assert "GpSpc->DoRun(m_RandomX, m_RandomY);" in first
    assert "m_DestX = X;" in second and "SendSpcRun();" in second
    assert CITY.source_city_contains(CITY.CITY_SAMPLE)
    assert not CITY.source_city_contains(CITY.NON_CITY_SAMPLE)
    return {
        "assistant_cpp_sha256": sha256(assistant),
        "kmnpc_cpp_sha256": sha256(npc),
        "seed": 0,
        "first_raw_city_sample": list(CITY.CITY_SAMPLE),
        "second_raw_non_city_sample": list(CITY.NON_CITY_SAMPLE),
    }


def checked_server(args) -> dict:
    identity = LIVE.validate_isolated_backend(
        args.url, args.backend_url, args.expected_route, args.server_pid,
        args.server_binary, args.expected_server_sha256, args.storage_namespace,
    )
    command = subprocess.run(
        ["ps", "-p", str(args.server_pid), "-o", "command="],
        check=True, capture_output=True, text=True,
    ).stdout.strip()
    tokens = shlex.split(command)
    assert "--debug-random-seed" in tokens, "deterministic roam seed required"
    assert tokens[tokens.index("--debug-random-seed") + 1] == "0"
    return {**identity, "debug_random_seed": 0}


def player_events(history: dict, player_id: str) -> list[dict]:
    assert history["gap"] is False
    return [event for event in history["events"]
            if event.get("id") == player_id
            and event.get("event") in ("motion_plan", "motion_stopped")]


def trace(browser: GameBrowser) -> dict:
    view = browser.ev(R)
    return {
        "map_name": view["map_name"],
        "map_ready": view["map"]["ready"],
        "background_ready": view["map"]["background"]["ready"],
        "background_failed": view["map"]["background"]["failed"],
        "texture_failed": view["map"]["textures"]["failed"],
        "player_drawn": view["player"]["sprite_drawn"],
        "sprite_counts": view["actor_sprites"],
        "actor_count": view["actor_count"],
        "player": {
            "confirmed": view["player"]["confirmed"],
            "moving": view["player"]["moving"],
            "server_motion": view["player"]["server_motion"],
        },
        "assistant": {
            "running": view["assistant_status_ui"]["running"],
            "run_id": view["assistant_status_ui"]["run_id"],
            "revision": view["assistant_status_ui"]["runtime_revision"],
            "phase": view["assistant_status_ui"]["phase"],
            "target_entity_id": view["assistant_status_ui"]["target_entity_id"],
            "running_ms": view["assistant_status_ui"]["statistics"]["running_ms"],
        },
    }


def assess(report: dict) -> dict[str, bool]:
    initial, city, running, continued = (
        report[key] for key in ("initial", "city_rejected", "running", "continued")
    )
    plan = report["first_plan"]
    expected_path = report["source_path"]
    run_id = report["run_id"]
    movement_id = plan["movement_id"]
    gates = (initial, city, running, continued)
    checks = {
        "render_complete_through_both_callbacks": all(
            gate["map_name"] == CITY.MAP_NAME and gate["map_ready"]
            and gate["background_ready"] and gate["player_drawn"]
            and gate["background_failed"] == gate["texture_failed"] == 0
            and gate["sprite_counts"] == {
                "loaded": gate["actor_count"], "loading": 0,
                "failed": 0, "not_loaded": 0,
            }
            for gate in gates
        ),
        "first_seed_sample_rejected_by_source_city_gate": (
            report["source"]["first_raw_city_sample"] == list(CITY.CITY_SAMPLE)
            and not player_events(report["history_after_city"], report["player_id"])
            and city["player"]["confirmed"] == initial["player"]["confirmed"]
            and not city["player"]["moving"]
        ),
        "second_raw_sample_matches_authoritative_route": (
            report["source"]["second_raw_non_city_sample"] == list(CITY.NON_CITY_SAMPLE)
            and expected_path["request_end"] == list(CITY.NON_CITY_SAMPLE)
            and plan["event"] == "motion_plan"
            and plan["id"] == report["player_id"]
            and plan["from"] == initial["player"]["confirmed"]
            and plan["endpoint"] == expected_path["effective_end"]
            and plan["waypoint_count"] == len(expected_path["waypoints"])
            and plan["mounted"] is False
            and len(player_events(report["history_after_plan"], report["player_id"])) == 1
        ),
        "one_assistant_run_spans_adjacent_decisions": (
            type(run_id) is int and run_id > 0
            and all(gate["assistant"]["running"]
                    and gate["assistant"]["run_id"] == run_id
                    and gate["assistant"]["target_entity_id"] == ""
                    for gate in (city, running, continued))
            and running["assistant"]["revision"]
            == continued["assistant"]["revision"]
            and city["assistant"]["running_ms"] >= 1_000
            and running["assistant"]["running_ms"]
            - city["assistant"]["running_ms"] == 1_000
            and continued["assistant"]["running_ms"]
            - running["assistant"]["running_ms"] == 1_000
            and report["city_running_ms"] == city["assistant"]["running_ms"]
            and report["plan_running_ms"] == running["assistant"]["running_ms"]
            and report["repeat_running_ms"] == continued["assistant"]["running_ms"]
        ),
        "live_movement_retained_without_restart_or_stop": (
            type(movement_id) is int and movement_id > 0
            and running["player"]["moving"] and continued["player"]["moving"]
            and running["player"]["server_motion"]["movement_id"] == movement_id
            and continued["player"]["server_motion"]["movement_id"] == movement_id
            and running["player"]["server_motion"]["source"] == "assistant"
            and continued["player"]["server_motion"]["source"] == "assistant"
            and running["player"]["server_motion"]["run_id"] == run_id
            and continued["player"]["server_motion"]["run_id"] == run_id
            and player_events(report["history_after_repeat"], report["player_id"]) == []
        ),
        "transport_no_gap": all(report[key]["gap"] is False for key in (
            "history_after_city", "history_after_plan", "history_after_repeat"
        )),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def configure_roam_only(browser: GameBrowser) -> dict:
    saved = CITY.configure_roam_only(browser)
    CITY.window(browser)
    browser.click("assistant.tab.技能助手")
    for index in range(6):
        if not browser.ev(C + f".draft_attack_skills[{index}].disabled"):
            browser.click(f"assistant.skill.attack.{index}.toggle")
    for index in range(4):
        if not browser.ev(C + f".draft_support_skills[{index}].disabled"):
            browser.click(f"assistant.skill.buff.{index}.toggle")
    if browser.ev(C + ".dirty"):
        browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    config = browser.ev(C)
    CITY.window(browser, False)
    assert not any(row["enabled"] for row in config["saved_activities"])
    assert all(row["disabled"] for row in config["saved_attack_skills"])
    assert all(row["disabled"] for row in config["saved_support_skills"])
    return {"base": saved, "revision": config["base_revision"],
            "attack_disabled": True, "support_disabled": True}


def refresh_running_ms(browser: GameBrowser) -> int:
    """Read the authoritative counter; the HUD intentionally caches it."""
    CITY.window(browser)
    browser.click("assistant.tab.助手统计")
    previous = browser.ev(S + ".statistics.sequence")
    browser.click("assistant.statistics.refresh")
    browser.wait(S + f".statistics.sequence>{previous}")
    value = browser.ev(S + ".statistics.running_ms")
    CITY.window(browser, False)
    assert type(value) is int and value >= 0
    return value


def run(browser: GameBrowser, args, report: dict) -> None:
    browser.pw("open", args.url)
    report["opened"] = True
    account = "aro" + uuid.uuid4().hex[:12]
    name = RESOURCES.create_character(browser, account)
    report["account"] = account
    report["player_id"] = "entity/player/" + name
    RESOURCES.clock(browser, args.backend_url, "pause")
    report["paused"] = True
    browser.ready()
    report["initial"] = trace(browser)
    origin = report["initial"]["player"]["confirmed"]
    assert len(origin) == 2 and all(type(value) is int for value in origin)
    assert report["initial"]["map_name"] == CITY.MAP_NAME
    report["config"] = configure_roam_only(browser)
    report["source_path"] = LIVE.path_request(
        args.backend_url, origin, list(CITY.NON_CITY_SAMPLE)
    )
    cursor = browser.ev("JSON.parse(window.xlqy_transport_history(0)).latest")
    RESOURCES.start(browser)
    report["started"] = True
    report["run_id"] = browser.ev(S + ".run_id")

    # First source sample is inside the city and must not create a route.
    RESOURCES.clock(browser, args.backend_url, "advance", 1_000)
    time.sleep(0.2)
    report["city_running_ms"] = refresh_running_ms(browser)
    report["city_rejected"] = trace(browser)
    report["history_after_city"] = browser.ev(
        f"JSON.parse(window.xlqy_transport_history({cursor}))"
    )
    cursor = report["history_after_city"]["latest"]

    # The second sample lies outside the city. Its raw point is *not* the
    # effective endpoint: compare the latter with the source FlatBuffers path.
    RESOURCES.clock(browser, args.backend_url, "advance", 1_000)
    browser.wait(R + ".player.server_motion?.source==='assistant'")
    report["plan_running_ms"] = refresh_running_ms(browser)
    report["running"] = trace(browser)
    report["history_after_plan"] = browser.ev(
        f"JSON.parse(window.xlqy_transport_history({cursor}))"
    )
    plans = player_events(report["history_after_plan"], report["player_id"])
    assert len(plans) == 1 and plans[0]["event"] == "motion_plan", plans
    report["first_plan"] = plans[0]
    cursor = report["history_after_plan"]["latest"]
    browser.pw("screenshot", "--filename", str(args.out / "first-route.png"))

    # This is the next admitted decision while the same route is still live.
    # Browser transport cannot distinguish an internal repeated DoRun from a
    # suppressed call, so only assert the observable no-restart contract.
    RESOURCES.clock(browser, args.backend_url, "advance", 1_000)
    report["repeat_running_ms"] = refresh_running_ms(browser)
    report["continued"] = trace(browser)
    report["history_after_repeat"] = browser.ev(
        f"JSON.parse(window.xlqy_transport_history({cursor}))"
    )
    report["checks"] = assess(report)
    browser.pw("screenshot", "--filename", str(args.out / "continued-route.png"))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--expected-route", required=True)
    parser.add_argument("--server-pid", required=True, type=int)
    parser.add_argument("--server-binary", required=True, type=Path)
    parser.add_argument("--expected-server-sha256", required=True)
    parser.add_argument("--storage-namespace", required=True)
    parser.add_argument("--work-dir", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    args.server_binary = args.server_binary.resolve()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve old evidence"
    source = source_gate()
    server = checked_server(args)
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    browser = GameBrowser(args.work_dir)
    report: dict = {
        "status": "running", "browser_e2e": False,
        "scope": "RandomMove route continuity across two admitted decisions",
        "source": source, "server": server,
        "limitations": [
            "The current FlatBuffers browser stream does not expose the internal repeated DoRun/SendSpcRun receipt or RandomMove navigation ID.",
            "A green browser trace must be paired with the reducer same-navigation-ID AAA and session deferred-route AAA; it cannot prove the call alone.",
        ],
    }
    try:
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        report["chrome"] = subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True,
        ).stdout.strip()
        run(browser, args, report)
        report.update(status="passed", browser_e2e=True)
    except Exception as error:
        report.update(status="failed", browser_e2e=False, error=repr(error))
        if report.get("opened"):
            try:
                report["failure_render"] = trace(browser)
                report["failure_actors"] = browser.ev(
                    "(()=>{const r=" + R + ";return r.entities.map(e=>({"
                    "id:e.id,name:e.name,rendered_as:e.rendered_as,"
                    "has_sprite:e.has_sprite,world_x:e.world_x,world_y:e.world_y,"
                    "screen_x:e.screen_x,screen_y:e.screen_y,"
                    "frame_url:e.frame_url,texture_url:e.texture_url,"
                    "requested_url:e.render_intent?.requested_url}));})()"
                )
                report["failure_image_resources"] = browser.ev(
                    "performance.getEntriesByType(\"resource\").filter(e=>"
                    "e.name.includes(\"/sprite/\")||e.name.includes(\"/sheet/\"))"
                    ".map(e=>({name:e.name,response_status:e.responseStatus,"
                    "duration_ms:e.duration,transfer_size:e.transferSize}))"
                )
                browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
            except Exception as diagnostic_error:  # noqa: BLE001
                report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if report.get("started"):
            try:
                RESOURCES.stop(browser)
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              assistant_cleanup_error=repr(error))
        if report.get("paused"):
            try:
                RESOURCES.clock(browser, args.backend_url, "resume")
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              clock_cleanup_error=repr(error))
        if report.get("opened"):
            try:
                browser.pw("close")
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              browser_cleanup_error=repr(error))
        path = args.out / "report.json"
        path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n",
                        encoding="utf-8")
        print(json.dumps({"status": report["status"], "report": str(path),
                          "sha256": sha256(path)}, ensure_ascii=False), flush=True)
    if report["status"] != "passed":
        raise RuntimeError("RandomMove browser proof or cleanup failed")


if __name__ == "__main__":
    main()
