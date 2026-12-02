"""Chrome proof that a newly standing NPC blocks an in-flight RandomMove route.

This is deliberately narrower than resource pursuit. After the source player
DoStand's on an occupied waypoint, its next RandomMove samples a *new* random
destination; retaining the old destination would be a false parity claim.
Debug routes arrange only the real source NPC, while ordinary Assistant and
typed FlatBuffers motion remain the behavior under test.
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


ROOT = Path(__file__).resolve().parents[2]
SOURCE = ORIGINAL_SOURCE_ROOT
MAP = "杭州城"
BLOCKER = "蓝灵兽"
BLOCKER_ID = f"entity/npc-spawn/debug-combat-showcase/{BLOCKER}/000"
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


LIVE = sidecar("assistant-live-occupancy-pwright.py")
CITY = sidecar("assistant-roaming-city-pwright.py")
RESOURCES = sidecar("assistant-resources-pwright.py")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def source_gate() -> dict:
    assistant = SOURCE / "GameClient/Src/Assistant.cpp"
    npc = SOURCE / "blade2/src/KmNpc.cpp"
    assistant_text = assistant.read_text(encoding="latin-1")
    npc_text = npc.read_text(encoding="latin-1")
    assert "GpSpc->DoRun(m_RandomX, m_RandomY);" in assistant_text
    assert "m_RandomX = GmRandom(100, GpMap->GetWidth());" in assistant_text
    assert "m_RandomY = GmRandom(100, GpMap->GetHeight());" in assistant_text
    obstacle_branch = npc_text.split(
        "if (Obst == MAP_OBST || (Obst && Mount < 256))", 1
    )[1].split("}", 1)[0]
    assert "DoStand();" in obstacle_branch
    assert CITY.source_city_contains(CITY.CITY_SAMPLE)
    assert not CITY.source_city_contains(CITY.NON_CITY_SAMPLE)
    templates = json.loads((ROOT / "data/monsters/templates.json").read_text())
    enemy = [row for row in templates if row["name"] == BLOCKER]
    assert len(enemy) == 1 and enemy[0]["entity_kind"] == "Enemy"
    return {
        "assistant_cpp_sha256": sha256(assistant),
        "kmnpc_cpp_sha256": sha256(npc),
        "monster_catalogue_sha256": sha256(ROOT / "data/monsters/templates.json"),
        "blocker_template": enemy[0]["template_id"],
        "first_city_sample": list(CITY.CITY_SAMPLE),
        "second_non_city_sample": list(CITY.NON_CITY_SAMPLE),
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
    assert "--debug-random-seed" in tokens, "deterministic source roam seed required"
    assert tokens[tokens.index("--debug-random-seed") + 1] == "0"
    return {**identity, "debug_random_seed": 0}


def choose_geometry(start: list[int], entities: list[dict], path: dict) -> dict:
    """Choose an actor-free nonterminal waypoint near the fresh player."""
    assert path["request_end"] == list(CITY.NON_CITY_SAMPLE)
    assert len(path["waypoints"]) >= 8
    grid = LIVE.source_map()
    assert LIVE.passable(grid, start)
    busy = {LIVE.cell([actor["world_x"], actor["world_y"]])
            for actor in entities}
    path_cells = {LIVE.cell(point) for point in path["waypoints"]}
    for index in range(3, min(9, len(path["waypoints"]) - 1)):
        blocker = path["waypoints"][index]
        prior = path["waypoints"][index - 1]
        if (not LIVE.passable(grid, blocker) or LIVE.cell(blocker) in busy
                or abs(blocker[0] - start[0]) >= 700
                or abs(blocker[1] - start[1]) >= 500):
            continue
        block_cell = LIVE.cell(blocker)
        for radius in range(4, 10):
            for dx in range(-radius, radius + 1):
                for dy in range(-radius, radius + 1):
                    if max(abs(dx), abs(dy)) != radius:
                        continue
                    vacate = [(block_cell[0] + dx) * 64 + 32,
                              (block_cell[1] + dy) * 32 + 16]
                    if (LIVE.passable(grid, vacate)
                            and LIVE.cell(vacate) not in path_cells
                            and LIVE.cell(vacate) not in busy
                            and LIVE.cell(vacate) != LIVE.cell(start)
                            and LIVE.cell(vacate) != LIVE.cell(prior)
                            and abs(vacate[0] - start[0]) < 1024
                            and abs(vacate[1] - start[1]) < 768):
                        return {
                            "blocker": blocker,
                            "preceding_waypoint": prior,
                            "blocker_index": index,
                            "vacate": vacate,
                            "obstacle_file": grid["row"]["file"],
                            "obstacle_sha256": hashlib.sha256(grid["raw"]).hexdigest(),
                        }
    raise AssertionError("no visible actor-free nonterminal RandomMove waypoint")


def configure_roam_only(browser: GameBrowser) -> dict:
    CITY.configure_roam_only(browser)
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
    saved = browser.ev(C)
    CITY.window(browser, False)
    assert not any(row["enabled"] for row in saved["saved_activities"])
    assert all(row["disabled"] for row in saved["saved_attack_skills"])
    assert all(row["disabled"] for row in saved["saved_support_skills"])
    assert saved["saved_auto_mount"] is False
    return {"revision": saved["base_revision"], "roam_only": True}


def player_events(events: list[dict], player_id: str, kind: str) -> list[dict]:
    return [event for event in events
            if event.get("id") == player_id and event.get("event") == kind]


def assess(report: dict) -> dict[str, bool]:
    initial = report["initial_plan"]
    blocked = report["blocked_stop"]
    resumed = report["resumed_plan"]
    geometry = report["geometry"]
    blocker = report["blocker"]
    vacated = report["vacated_blocker"]
    change = report["vacated_npc_change"]
    player_id = report["player_id"]
    events = report["movement_events"]
    run_id = report["run_id"]
    checks = {
        "source_seed_and_render_gate": (
            report["source"]["first_city_sample"] == list(CITY.CITY_SAMPLE)
            and report["source"]["second_non_city_sample"]
            == list(CITY.NON_CITY_SAMPLE)
            and report["server"]["debug_random_seed"] == 0
            and len(report["render_gates"]) >= 4
            and all(gate["player_drawn"] and gate["player_frame_url"]
                    and gate["map_ready"] and gate["background"]["ready"]
                    and gate["background"]["failed"] == gate["textures"]["failed"] == 0
                    and gate["sprites"] == {
                        "loaded": gate["actor_count"], "loading": 0,
                        "failed": 0, "not_loaded": 0,
                    } and not gate["unrendered"]
                    for gate in report["render_gates"])
        ),
        "city_sample_then_source_random_route": (
            not player_events(report["city_events"], player_id, "motion_plan")
            and initial["event"] == "motion_plan" and initial["id"] == player_id
            and initial["from"] == report["start"]
            and initial["endpoint"] == report["source_path"]["effective_end"]
            and initial["waypoint_count"] == len(report["source_path"]["waypoints"])
            and report["source_path"]["request_end"] == list(CITY.NON_CITY_SAMPLE)
            and initial["waypoint_count"] > geometry["blocker_index"] + 1
            and initial["mounted"] is False
            and report["initial_server_motion"] == {
                "movement_id": initial["movement_id"], "source": "assistant",
                "run_id": run_id, "actor_id": player_id, "map_id": MAP,
            }
            and report["target_before_block"] == "" and run_id > 0
        ),
        "real_standing_npc_entered_planned_cell": (
            blocker["id"] == BLOCKER_ID and blocker["name"] == BLOCKER
            and blocker["kind"] == "enemy" and blocker["actor_class"] == "monster"
            and blocker["state"] == 1 and blocker["hp"] > 0
            and blocker["has_sprite"] and bool(blocker["frame_url"])
            and blocker["rendered_as"] == "sprite"
            and [blocker["world_x"], blocker["world_y"]] == geometry["blocker"]
            and report["source_path"]["waypoints"][geometry["blocker_index"]]
            == geometry["blocker"]
        ),
        "live_waypoint_block_stops_original_roam_motion": (
            blocked["event"] == "motion_stopped" and blocked["id"] == player_id
            and blocked["movement_id"] == initial["movement_id"]
            and blocked["reason"] == "blocked" and blocked["seq"] > initial["seq"]
            and blocked["position"] == geometry["preceding_waypoint"]
            and LIVE.cell(blocked["position"]) != LIVE.cell(geometry["blocker"])
            and not [event for event in player_events(events, player_id, "motion_plan")
                     if initial["seq"] < event["seq"] < blocked["seq"]]
        ),
        "relocation_then_new_roam_plan_in_same_run": (
            vacated["id"] == BLOCKER_ID and vacated["state"] == 1
            and vacated["hp"] == blocker["hp"]
            and [vacated["world_x"], vacated["world_y"]] == geometry["vacate"]
            and LIVE.cell(geometry["vacate"]) != LIVE.cell(geometry["blocker"])
            and change["event"] == "npc_changed" and change["id"] == BLOCKER_ID
            and change["state"] == 1
            and blocked["seq"] < change["seq"] < resumed["seq"]
            and resumed["event"] == "motion_plan" and resumed["id"] == player_id
            and resumed["movement_id"] > initial["movement_id"]
            and resumed["from"] == blocked["position"]
            and report["run_id_after"] == run_id
            and report["target_after_vacate"] == ""
            and report["resumed_server_motion"] == {
                "movement_id": resumed["movement_id"], "source": "assistant",
                "run_id": run_id, "actor_id": player_id, "map_id": MAP,
            }
        ),
        "typed_transport_without_gap_or_manual_override": (
            report["transport_gap"] is False
            and initial in events and blocked in events and resumed in events
            and len(player_events(events, player_id, "motion_plan")) >= 2
            and not any(event.get("reason") == "manual_override" for event in events)
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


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
    first = browser.ev(R)
    assert first["map_name"] == MAP
    report["start"] = [round(value) for value in first["player"]["confirmed"]]
    assert all(type(value) is int for value in report["start"])
    report["render_gates"] = [LIVE.render_gate(first)]
    report["source_path"] = LIVE.path_request(
        args.backend_url, report["start"], list(CITY.NON_CITY_SAMPLE)
    )
    report["geometry"] = choose_geometry(
        report["start"], first["entities"], report["source_path"]
    )
    report["config"] = configure_roam_only(browser)
    cursor = LIVE.history(browser, 0)["latest"]
    events: list[dict] = []
    report["movement_events"] = events
    RESOURCES.start(browser)
    report["assistant_started"] = True
    report["run_id"] = browser.ev(S + ".run_id")

    # Seed 0: source city sample is remembered but not executed.
    RESOURCES.clock(browser, args.backend_url, "advance", 1_000)
    time.sleep(0.15)
    batch = LIVE.history(browser, cursor)
    cursor = batch["latest"]
    report["city_events"] = batch["events"]
    assert not player_events(batch["events"], report["player_id"], "motion_plan")
    report["render_gates"].append(LIVE.render_gate(browser.ev(R)))

    # Seed 1: source non-city point produces the in-flight RandomMove route.
    RESOURCES.clock(browser, args.backend_url, "advance", 1_000)
    browser.wait(R + ".player.server_motion?.source==='assistant'")
    batch = LIVE.history(browser, cursor)
    cursor = batch["latest"]
    events.extend(event for event in batch["events"]
                  if event.get("id") == report["player_id"]
                  and event.get("event") in ("motion_plan", "motion_stopped"))
    plans = player_events(events, report["player_id"], "motion_plan")
    assert len(plans) == 1, plans
    report["initial_plan"] = plans[0]
    report["initial_server_motion"] = browser.ev(R + ".player.server_motion")
    report["target_before_block"] = browser.ev(S + ".target_entity_id")
    assert report["initial_plan"]["waypoint_count"] == len(
        report["source_path"]["waypoints"]
    )
    assert report["initial_plan"]["endpoint"] == report["source_path"]["effective_end"]
    assert LIVE.cell(browser.ev(R + ".player.confirmed")) != LIVE.cell(
        report["geometry"]["blocker"]
    )
    browser.pw("screenshot", "--filename", str(args.out / "roam-route-before-blocker.png"))

    # Spawn AFTER motion_plan so occupancy is genuinely dynamic.
    point = report["geometry"]["blocker"]
    LIVE.control(args.backend_url, "combat/showcase", map=MAP, name=BLOCKER,
                 x=point[0] + 392, y=point[1], count=1, reset="true")
    report["fixture_arranged"] = True
    report["blocker"] = LIVE.actor(browser, BLOCKER_ID, point)
    browser.ready(expect_enemy=True)
    report["render_gates"].append(LIVE.render_gate(browser.ev(R)))
    browser.pw("screenshot", "--filename", str(args.out / "standing-blocker.png"))

    for _ in range(80):
        RESOURCES.clock(browser, args.backend_url, "advance", 100)
        time.sleep(0.04)
        batch = LIVE.history(browser, cursor)
        cursor = batch["latest"]
        events.extend(event for event in batch["events"]
                      if event.get("id") == report["player_id"]
                      and event.get("event") in ("motion_plan", "motion_stopped"))
        stops = [event for event in player_events(events, report["player_id"],
                                                 "motion_stopped")
                 if event["movement_id"] == report["initial_plan"]["movement_id"]]
        if stops:
            report["blocked_stop"] = stops[0]
            break
    else:
        raise AssertionError("standing NPC never blocked source RandomMove route")
    assert report["blocked_stop"]["reason"] == "blocked", report["blocked_stop"]
    report["render_gates"].append(LIVE.render_gate(browser.ev(R)))
    browser.pw("screenshot", "--filename", str(args.out / "roam-route-blocked.png"))

    vacate = report["geometry"]["vacate"]
    LIVE.control(args.backend_url, "combat/relocate", map=MAP, name=BLOCKER,
                 index=0, x=vacate[0], y=vacate[1])
    report["vacated_blocker"] = LIVE.actor(browser, BLOCKER_ID, vacate)
    browser.wait("JSON.parse(window.xlqy_transport_history(" + str(cursor)
                 + ")).events.some(e=>e.event==='npc_changed'&&e.id==="
                 + json.dumps(BLOCKER_ID, ensure_ascii=False) + ")")
    batch = LIVE.history(browser, cursor)
    cursor = batch["latest"]
    changes = [event for event in batch["events"]
               if event.get("event") == "npc_changed"
               and event.get("id") == BLOCKER_ID]
    assert len(changes) == 1, changes
    report["vacated_npc_change"] = changes[0]
    events.extend(event for event in batch["events"]
                  if event.get("id") == report["player_id"]
                  and event.get("event") in ("motion_plan", "motion_stopped"))

    # After DoStand, the source samples a fresh RandomMove destination. Seed 2
    # may also hit the city; permit those legitimate no-route callbacks.
    for _ in range(14):
        RESOURCES.clock(browser, args.backend_url, "advance", 1_000)
        time.sleep(0.05)
        batch = LIVE.history(browser, cursor)
        cursor = batch["latest"]
        events.extend(event for event in batch["events"]
                      if event.get("id") == report["player_id"]
                      and event.get("event") in ("motion_plan", "motion_stopped"))
        new = [event for event in player_events(events, report["player_id"], "motion_plan")
               if event["seq"] > report["vacated_npc_change"]["seq"]]
        if new:
            report["resumed_plan"] = new[0]
            break
    else:
        raise AssertionError("no new RandomMove route after source DoStand/vacancy")
    report["run_id_after"] = browser.ev(S + ".run_id")
    report["target_after_vacate"] = browser.ev(S + ".target_entity_id")
    browser.wait(R + ".player.server_motion?.movement_id==="
                 + str(report["resumed_plan"]["movement_id"]))
    report["resumed_server_motion"] = browser.ev(R + ".player.server_motion")
    report["transport_gap"] = False  # LIVE.history fails closed on every batch.
    browser.ready(expect_enemy=True)
    report["render_gates"].append(LIVE.render_gate(browser.ev(R)))
    browser.pw("screenshot", "--filename", str(args.out / "roam-after-vacancy.png"))
    report["checks"] = assess(report)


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
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    args.server_binary = args.server_binary.resolve()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve prior evidence"
    source = source_gate()
    server = checked_server(args)
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    browser = GameBrowser(args.work_dir)
    report: dict = {
        "status": "running", "browser_e2e": False,
        "scope": "source RandomMove live standing-NPC waypoint occupancy",
        "source": source, "server": server,
        "limitations": [
            "A fresh RandomMove sample after blocked DoStand is source behavior; this does not claim the old destination is retained.",
            "The browser transport exposes the new motion plan but not the raw post-block random sample.",
            "The debug relocation route forces Stand, so same-cell Stand-to-Run vacancy is not tested.",
        ],
    }
    try:
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        report["chrome_status"] = subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True,
        ).stdout.strip()
        run(browser, args, report)
        report.update(status="passed", browser_e2e=True)
    except Exception as error:
        report.update(status="failed", browser_e2e=False, error=repr(error))
        if report.get("opened"):
            try:
                report["failure_render"] = browser.ev(R)
                browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
            except Exception as diagnostic_error:  # noqa: BLE001
                report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if report.get("assistant_started"):
            try:
                RESOURCES.stop(browser)
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              assistant_cleanup_error=repr(error))
        if report.get("fixture_arranged"):
            try:
                LIVE.control(args.backend_url, "map/restore", map=MAP)
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              fixture_cleanup_error=repr(error))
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
        raise RuntimeError("RandomMove live occupancy proof or cleanup failed")


if __name__ == "__main__":
    main()
