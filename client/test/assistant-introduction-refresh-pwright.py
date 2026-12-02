"""Prove a source NPC enters an uninterrupted Assistant run after near-list refresh.

Run only against a fresh isolated debug-simulation server in dedicated Chrome.
The actor is placed at a source-clear boundary cell on the observed heading of
a real Assistant roaming Plan while both debug clocks are paused; no assistant
action, direction, or frame is set.
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import math
import struct
import subprocess
import time
import uuid
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def load_support(filename: str, module_name: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(module_name, path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


TARGET = load_support("assistant-source-target-acquisition-pwright.py", "source_target_support")
ROAM = load_support("assistant-roaming-city-pwright.py", "source_roaming_support")
ROOT = Path(__file__).resolve().parents[2]
MAP_NAME = TARGET.MAP_NAME
NPC_NAME = TARGET.PLAIN_NAME
VIEW_X = TARGET.SOURCE_VIEW_WIDTH
VIEW_Y = TARGET.SOURCE_VIEW_HEIGHT
REFRESH_X = VIEW_X // 2
REFRESH_Y = VIEW_Y // 2
R = TARGET.R


def displacement_crossed(origin: tuple[int, int], point: tuple[int, int]) -> bool:
    return abs(point[0] - origin[0]) > REFRESH_X or abs(point[1] - origin[1]) > REFRESH_Y


def source_boundary_fixture(origin: tuple[int, int], current: tuple[int, int]) -> dict:
    """Choose a clear source cell just outside the initial view, along the Plan."""
    catalogue = json.loads((ROOT / "data/maps/obstacles/catalogue.json").read_text())
    rows = [row for row in catalogue["maps"] if row["name"] == MAP_NAME]
    assert len(rows) == 1 and rows[0]["client_server_match"] is True
    row = rows[0]
    assert row["cell_width"] == 64 and row["cell_height"] == 32
    data = (ROOT / "data/maps" / row["file"]).read_bytes()
    assert len(data) == row["cols"] * row["rows"] * 2
    dx, dy = current[0] - origin[0], current[1] - origin[1]
    assert (dx, dy) != (0, 0) and not displacement_crossed(origin, current)
    axis = "x" if abs(dx) >= 2 * abs(dy) else "y"
    component = dx if axis == "x" else dy
    assert component != 0, "no measured movement on selected Plan axis"
    threshold = REFRESH_X if axis == "x" else REFRESH_Y
    view = VIEW_X if axis == "x" else VIEW_Y
    sign = 1 if component > 0 else -1
    crossing = (
        origin[0] + round(dx * (threshold + 64) / abs(component)),
        origin[1] + round(dy * (threshold + 64) / abs(component)),
    )
    desired = (
        origin[0] + round(dx * (view + 64) / abs(component)),
        origin[1] + round(dy * (view + 64) / abs(component)),
    )
    traps = json.loads((ROOT / "data/maps/client_traps/catalogue.json").read_text())
    city_traps = next(entry["traps"] for entry in traps["maps"] if entry["name"] == MAP_NAME)

    def collision(point: tuple[int, int]) -> int:
        col, line = point[0] // 64, point[1] // 32
        if not (0 <= col < row["cols"] and 0 <= line < row["rows"]):
            return 65535
        return struct.unpack_from("<H", data, 2 * (line * row["cols"] + col))[0]

    def clear_source_ray(point: tuple[int, int]) -> bool:
        vx, vy = point[0] - origin[0], point[1] - origin[1]
        distance = math.isqrt(vx * vx + 4 * vy * vy)
        if distance == 0:
            return False
        cosine_x = math.trunc(vx * 1000 / distance)
        cosine_y = math.trunc(vy * 1000 / distance)
        if any(collision((origin[0] + math.trunc(step * cosine_x / 1000),
                          origin[1] + math.trunc(step * cosine_y / 1000))) == 65535
               for step in range(0, distance, 8)):
            return False
        x_min, x_max = sorted((origin[0], point[0]))
        y_min, y_max = sorted((origin[1], point[1]))
        return all(max(x for x, _ in trap["quad"]) < x_min
                   or min(x for x, _ in trap["quad"]) > x_max
                   or max(y for _, y in trap["quad"]) < y_min
                   or min(y for _, y in trap["quad"]) > y_max
                   for trap in city_traps)

    candidates = []
    for x in range(max(32, desired[0] - 256), min(row["cols"] * 64, desired[0] + 257)):
        if x % 64 != 32:
            continue
        for y in range(max(16, desired[1] - 160), min(row["rows"] * 32, desired[1] + 161)):
            if y % 32 != 16:
                continue
            point = (x, y)
            offset = point[0] - origin[0] if axis == "x" else point[1] - origin[1]
            if not (view <= sign * offset <= view + 256):
                continue
            if TARGET.inside_source_view(current, point):
                continue
            if not (abs(point[0] - crossing[0]) < VIEW_X
                    and abs(point[1] - crossing[1]) < VIEW_Y):
                continue
            if collision(point) != 0 or not clear_source_ray(point):
                continue
            candidates.append(point)
    assert candidates, "no clear source-passable boundary cell on initial Plan heading"
    actor = min(candidates, key=lambda point: (
        abs(point[0] - desired[0]) + 2 * abs(point[1] - desired[1]), point
    ))
    showcase_origin_x = actor[0] + TARGET.SHOWCASE_FIRST_X_OFFSET
    assert showcase_origin_x <= 65535
    return {
        "origin": origin, "current_before_spawn": current, "actor": actor,
        "axis": axis, "observed_heading": [dx, dy], "projected_crossing": crossing,
        "obstacle_file": row["file"], "collision": collision(actor),
        "exact_cell_centre": True, "clear_source_ray": True,
        "outside_initial_view": True, "outside_current_view": True,
        "inside_projected_crossing_view": True,
        "showcase_origin_x": showcase_origin_x,
        "first_candidate_x": showcase_origin_x - TARGET.SHOWCASE_FIRST_X_OFFSET,
        "refresh_threshold": [REFRESH_X, REFRESH_Y],
    }


def transport_events(rows: list[dict]) -> list[dict]:
    assert rows and all(row["transport"]["gap"] is False for row in rows)
    events: dict[int, dict] = {}
    for row in rows:
        for event in row["transport"]["events"]:
            events[event["seq"]] = event
    return [events[seq] for seq in sorted(events)]


def sampled_point(row: dict) -> tuple[int, int]:
    point = TARGET.sampled_player_point(row)
    return TARGET.source_protocol_point(point)


def confirmed_world_point(row: dict) -> tuple[int | float, int | float]:
    point = row["player_point"]
    assert isinstance(point, list) and len(point) == 2
    assert all(type(value) in (int, float) and math.isfinite(value)
               and 0 <= value <= 65535 for value in point)
    return tuple(point)


def setup_motion_sample(render: dict, origin: tuple[int, int], run_id: int) -> dict:
    """Require a server-admitted callback plus sampled pre-refresh Plan motion."""
    status = render["assistant_status_ui"]
    motion = render["player"]["server_motion"]
    assert status["running"] is True and status["run_id"] == run_id
    running_ms = status["statistics"]["running_ms"]
    assert type(running_ms) is int and running_ms >= 0
    point = TARGET.source_protocol_point(tuple(
        render["player"]["predicted"] if motion is not None
        else render["player"]["confirmed"]
    ))
    assert not displacement_crossed(origin, point), (
        "fixture setup crossed visibility refresh before actor placement", point
    )
    assistant_motion = (motion is not None and motion["source"] == "assistant"
                        and motion["run_id"] == run_id)
    return {
        "point": point, "running_ms": running_ms, "server_motion": motion,
        "ready": assistant_motion and point != origin and running_ms >= 1_000,
    }


def refresh_server_statistics(browser: GameBrowser) -> dict:
    """Use the source UI's read-only request to publish admitted callbacks."""
    ROAM.window(browser, True)
    browser.click("assistant.tab.助手统计")
    before = browser.ev(R + ".assistant_status_ui.statistics.sequence")
    browser.click("assistant.statistics.refresh")
    browser.wait(R + f".assistant_status_ui.statistics.sequence>{before}")
    statistics = browser.ev(R + ".assistant_status_ui.statistics")
    ROAM.window(browser, False)
    return statistics


def assess_uninterrupted(
    rows: list[dict], *, origin: tuple[int, int], endpoint: tuple[int, int],
    run_id: int, player_id: str, pet_id: str,
) -> dict:
    assert len(rows) >= 3
    identifier = TARGET.target_id(NPC_NAME)
    assert type(run_id) is int and run_id > 0
    for row in rows:
        assert row["visible"] is True and row["map_name"] == MAP_NAME
        assert row["map_ready"] is True and row["background_ready"] is True
        assert row["player_sprite"] is True
        confirmed_world_point(row)
        sampled_point(row)
        assert row["actors"]["failed"] == 0
        assert row["actors"]["loaded"] == row["actor_count"]
        assert row["actors"]["loading"] == row["actors"]["not_loaded"] == 0
        assert not row["unrendered"], row["unrendered"]
        assert row["pet"] is not None and row["pet"]["id"] == pet_id
        assert row["pet"]["rendered_as"] == "sprite"
        assert row["running"] is True and row["run_id"] == run_id
        assert row["history"]["gap"] is False and row["transport"]["gap"] is False
        assert row["assistant_target"] in ("", identifier)
        if row["enemy"] is not None:
            assert row["enemy"]["id"] == identifier
            assert row["enemy"]["name"] == NPC_NAME
            assert (row["enemy"]["x"], row["enemy"]["y"]) == endpoint
            assert row["enemy"]["rendered_as"] == "sprite"

    assert rows[0]["enemy"] is None and rows[0]["assistant_target"] == ""
    assert not displacement_crossed(origin, sampled_point(rows[0]))
    introduced = next((index for index, row in enumerate(rows) if row["enemy"] is not None), None)
    assert introduced is not None and introduced > 0, "source actor never introduced"
    assert all(row["enemy"] is None for row in rows[:introduced])
    crossings = [
        index for index, row in enumerate(rows[:introduced + 1])
        if displacement_crossed(origin, sampled_point(row))
        and row["player_server_motion"] is not None
        and row["player_server_motion"]["source"] == "assistant"
        and row["player_server_motion"]["run_id"] == run_id
    ]
    assert crossings, "no assistant-owned crossing of the strict half-window threshold"
    refresh_rows = [
        index for index, row in enumerate(rows[:introduced + 1])
        if any(event["event"] == "resync" and event["reason"] == "npc_visibility"
               for event in row["transport"]["events"])
    ]
    assert refresh_rows, "missing source near-list refresh before introduction"
    assert any(index >= min(crossings) for index in refresh_rows), (
        "near-list refresh preceded observed threshold crossing", crossings, refresh_rows
    )
    assert any(row["assistant_target"] == identifier for row in rows[introduced:])
    events = TARGET.actions(rows)
    assert not any(event["actor_id"] == player_id and event["kind_code"] in (1, 2)
                   for event in events)
    hits = [
        event for event in events
        if event["actor_id"] == pet_id and event["target_id"] == identifier
        and event["kind_code"] == 1 and event["result_code"] in (3, 5)
    ]
    assert hits, "missing authoritative pet hit after natural target selection"
    wire = transport_events(rows)
    assert any(event["event"] == "resync" and event["reason"] == "npc_visibility"
               for event in wire)
    return {
        "samples": len(rows), "run_id": run_id,
        "first_crossing_sample": min(crossings), "first_refresh_sample": min(refresh_rows),
        "first_introduced_sample": introduced,
        "first_pet_hit_seq": min(event["seq"] for event in hits),
        "endpoint": endpoint,
    }


def capture(browser: GameBrowser, target: str, pet_id: str,
            action_cursor: int, transport_cursor: int) -> dict:
    expression = """(()=>{const r=JSON.parse(window.xlqy_render());
      const a=JSON.parse(window.xlqy_action_history(__ACTION__));
      const t=JSON.parse(window.xlqy_transport_history(__TRANSPORT__));
      const enemy=r.entities.find(e=>e.id===__TARGET__);
      const pet=r.entities.find(e=>e.id===__PET__);
      return {visible:document.visibilityState==='visible',
       map_name:r.map_name,map_ready:r.map.ready,background_ready:r.map.background.ready,
       player_sprite:r.player.sprite_drawn,player_point:r.player.confirmed,
       player_predicted:r.player.predicted,player_server_motion:r.player.server_motion,
       player_moving:r.player.moving,actors:r.actor_sprites,actor_count:r.actor_count,
       unrendered:r.entities.filter(e=>!e.has_sprite||e.rendered_as!=='sprite').map(e=>e.id),
       running:r.assistant_status_ui.running,run_id:r.assistant_status_ui.run_id,
       phase:r.assistant_status_ui.phase,
       assistant_target:r.assistant_status_ui.target_entity_id,
       enemy:enemy?{id:enemy.id,name:enemy.name,x:enemy.world_x,y:enemy.world_y,
        hp:enemy.hp,rendered_as:enemy.rendered_as}:null,
       pet:pet?{id:pet.id,hp:pet.hp,rendered_as:pet.rendered_as}:null,
       timeline_seconds:r.timeline.seconds,history:a,transport:t};})()"""
    expression = (expression.replace("__ACTION__", str(action_cursor))
                  .replace("__TRANSPORT__", str(transport_cursor))
                  .replace("__TARGET__", json.dumps(target, ensure_ascii=False))
                  .replace("__PET__", json.dumps(pet_id)))
    return browser.ev(expression)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    TARGET.verify_urls(args.url, args.backend_url)
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve prior browser evidence"
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    chrome_start = subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome_status = subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    browser = GameBrowser(args.work_dir)
    browser.url = args.url
    report: dict[str, object] = {
        "status": "running", "scope": "source-assistant-uninterrupted-npc-introduction",
        "source_template": TARGET.source_template(NPC_NAME, 0),
        "chrome_start": chrome_start.stdout.strip(), "chrome_status": chrome_status.stdout.strip(),
    }
    opened = paused = fixture_arranged = False
    rows: list[dict] = []
    try:
        account = "ir" + uuid.uuid4().hex[:8]
        report["account"] = account
        TARGET.CITY.create_character(browser, account)
        opened = True
        starter = browser.ev(R)
        assert starter["map_name"] == MAP_NAME
        origin = TARGET.source_protocol_point(tuple(starter["player"]["confirmed"]))
        player_id = "entity/player/" + starter["player"]["name"]
        pet = next(entity for entity in starter["entities"] if entity["kind"] == "pet")
        pet_id = pet["id"]
        report["starter"] = {"player": starter["player"]["name"], "point": origin, "pet": pet_id}
        ROAM.clock(browser, args.backend_url, "pause")
        paused = True
        TARGET.CITY.configure_pet_only(browser)
        config = browser.ev(TARGET.C)
        assert config["saved_escape"]["enabled"] is False
        TARGET.CITY.window(browser, "Assistant", "hud.assistant-toggle", False)
        browser.ready()
        seed_geometry = TARGET.source_geometry(origin)
        seed_far = tuple(seed_geometry["far"])
        report["seed_geometry"] = seed_geometry
        report["seed_fixture"] = TARGET.spawn(
            browser, args.backend_url, NPC_NAME, seed_far, visible=False,
        )
        fixture_arranged = True
        transport_cursor = browser.ev("JSON.parse(window.xlqy_transport_history(0)).latest")
        TARGET.start_assistant(browser)
        run_id = browser.ev(R + ".assistant_status_ui.run_id")
        assert type(run_id) is int and run_id > 0
        report["run_id"] = run_id

        plan = None
        current = None
        setup_samples = []
        last_statistics_refresh = -10
        for attempt in range(24):
            # A clock write acknowledges client time, not the server's next
            # Assistant callback. Stay below the source refresh displacement
            # while waiting for both measured Plan movement and server stats.
            ROAM.clock(browser, args.backend_url, "advance", 100)
            time.sleep(0.12)
            history = browser.ev(f"JSON.parse(window.xlqy_transport_history({transport_cursor}))")
            assert history["gap"] is False
            transport_cursor = history["latest"]
            plans = [event for event in history["events"]
                     if event["event"] == "motion_plan" and event["id"] == player_id]
            if plans:
                plan = plans[-1]
            sample = setup_motion_sample(browser.ev(R), origin, run_id)
            if (plan is not None and sample["point"] != origin
                    and not sample["ready"]
                    and attempt - last_statistics_refresh >= 3):
                report.setdefault("setup_statistics_refreshes", []).append(
                    refresh_server_statistics(browser)
                )
                last_statistics_refresh = attempt
                sample = setup_motion_sample(browser.ev(R), origin, run_id)
            setup_samples.append({"step": attempt + 1, **sample})
            if plan is not None and sample["ready"]:
                current = sample["point"]
                break
        report["setup_samples"] = setup_samples
        assert plan is not None, "Assistant did not naturally issue a roaming Plan"
        assert current is not None, "no measured pre-threshold Plan motion after server callback"
        report["observed_plan"] = plan
        assert plan["map_id"] == MAP_NAME and plan["waypoint_count"] > 0
        assert plan["mounted"] is False and plan["speed"] <= 4
        assert tuple(plan["from"]) == origin
        assert browser.ev(R + ".assistant_status_ui.run_id") == run_id
        assert isinstance(plan["endpoint"], list) and len(plan["endpoint"]) == 2
        plan_endpoint = tuple(plan["endpoint"])
        assert all(type(value) is int and 0 <= value <= 65535 for value in plan_endpoint)
        report["fixture_geometry"] = source_boundary_fixture(origin, current)
        endpoint = tuple(report["fixture_geometry"]["actor"])
        report["relocation"] = TARGET.post_control(
            args.backend_url, "/debug/simulation/combat/relocate",
            {"map": MAP_NAME, "name": NPC_NAME, "index": 0,
             "x": endpoint[0], "y": endpoint[1]},
        )
        time.sleep(0.2)
        assert not browser.ev(R + ".entities.some(e=>e.id==="
                              + json.dumps(TARGET.target_id(NPC_NAME), ensure_ascii=False) + ")")
        browser.ready()
        action_cursor = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
        transport_cursor = browser.ev("JSON.parse(window.xlqy_transport_history(0)).latest")
        rows.append(capture(browser, TARGET.target_id(NPC_NAME), pet_id,
                            action_cursor, transport_cursor))
        assert rows[0]["run_id"] == run_id and rows[0]["enemy"] is None
        action_cursor = rows[0]["history"]["latest"]
        transport_cursor = rows[0]["transport"]["latest"]

        for step in range(180):
            # Match the source server's 100 ms Assistant tick. Large clock
            # jumps advance client prediction ahead of authoritative movement.
            ROAM.clock(browser, args.backend_url, "advance", 100)
            time.sleep(0.12)
            before_gate = browser.ev(
                "(()=>{let r=" + R + ";return {actors:r.actor_sprites,"
                "unrendered:r.entities.filter(e=>!e.has_sprite||e.rendered_as!=='sprite')"
                ".map(e=>e.id)};})()"
            )
            if before_gate["actors"]["loading"] or before_gate["unrendered"]:
                report.setdefault("render_loading_transients", []).append(
                    {"step": step + 1, **before_gate}
                )
            browser.ready()
            observation = capture(browser, TARGET.target_id(NPC_NAME), pet_id,
                                  action_cursor, transport_cursor)
            observation["step"] = step + 1
            rows.append(observation)
            action_cursor = observation["history"]["latest"]
            transport_cursor = observation["transport"]["latest"]
            hits = [event for row in rows for event in row["history"]["events"]
                    if event["actor_id"] == pet_id
                    and event["target_id"] == TARGET.target_id(NPC_NAME)
                    and event["kind_code"] == 1 and event["result_code"] in (3, 5)]
            if hits:
                break
        (args.out / "observation.json").write_text(json.dumps(rows, ensure_ascii=False, indent=2) + "\n")
        report["proof"] = assess_uninterrupted(
            rows, origin=origin, endpoint=endpoint, run_id=run_id,
            player_id=player_id, pet_id=pet_id,
        )
        browser.pw("screenshot", "--filename", str(args.out / "introduced-and-hit.png"))
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=repr(error))
        if rows:
            (args.out / "observation.json").write_text(json.dumps(rows, ensure_ascii=False, indent=2) + "\n")
        try:
            report["failure"] = browser.ev(R)
            browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001 - preserve primary failure
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            if opened:
                TARGET.stop_assistant(browser)
                report["assistant_stopped"] = not browser.ev(R + ".assistant_status_ui.running")
        except Exception as cleanup_error:  # noqa: BLE001
            report.update(status="failed", cleanup_error=repr(cleanup_error))
        if fixture_arranged:
            try:
                report["fixture_restore"] = TARGET.post_control(
                    args.backend_url, "/debug/simulation/map/restore", {"map": MAP_NAME}
                )
            except Exception as cleanup_error:  # noqa: BLE001
                report.update(status="failed", fixture_cleanup_error=repr(cleanup_error))
        if paused:
            try:
                ROAM.clock(browser, args.backend_url, "resume")
            except Exception as cleanup_error:  # noqa: BLE001
                report.update(status="failed", clock_cleanup_error=repr(cleanup_error))
        if opened:
            try:
                browser.pw("close")
            except Exception as cleanup_error:  # noqa: BLE001
                report.update(status="failed", browser_cleanup_error=repr(cleanup_error))
        (args.out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
