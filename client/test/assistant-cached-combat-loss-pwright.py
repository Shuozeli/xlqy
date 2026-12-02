"""Real Chrome proof of the source Assistant's lost cached combat target cadence.

An isolated debug server owns the world. Browser inputs use Pwright/CDP and the
ordinary Assistant UI; debug HTTP only places/moves source NPCs and advances
the ordinary scheduler. No test calls an Assistant reducer or synthetic tick.
"""

from __future__ import annotations

import os
import argparse
import hashlib
import importlib.util
import json
import math
import re
import struct
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode, urlsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser, static_asset_base
from gameplay_browser.wasm import served_wasm_digest
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# The original C++ client source is not part of this repository; point
# XLQY_ORIGINAL_SOURCE at a local checkout to run the source gates.
ORIGINAL_SOURCE_ROOT = Path(
    os.environ.get("XLQY_ORIGINAL_SOURCE", "/path/to/original-source")
)

ROOT = Path(__file__).resolve().parents[2]
ORIGINAL = ORIGINAL_SOURCE_ROOT
WORLD = ROOT / "server/crates/test-world/tests/fixtures/assistant-cached-combat-loss.world.json"
ACCOUNT = "browser-hud-account"
CHARACTER = "助手甲"
MAP = "杭州城"
A_NAME = "八卦极冰阵"
B_NAME = "玄灵兽"
R = "JSON.parse(window.xlqy_render())"
S = R + ".assistant_status_ui"


def sibling(name: str):
    path = Path(__file__).with_name(name)
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


LIFECYCLE = sibling("assistant-control-dismount-pwright.py")
TARGET = sibling("assistant-source-target-acquisition-pwright.py")
PHASE = sibling("assistant-roam-same-cell-vacancy-pwright.py")
RIGHT = sibling("right-click-skill-pwright.py")


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def actor_id(name: str) -> str:
    return TARGET.target_id(name)


def source_gate() -> dict:
    path = ORIGINAL / "GameClient/Src/Assistant.cpp"
    text = path.read_text(encoding="utf-8")
    normal = text.split("void TAutoForm::OnNormal()", 1)[1].split(
        "bool TAutoForm::AutoAttack()", 1
    )[0]
    attack = text.split("bool TAutoForm::AutoAttack()", 1)[1].split(
        "//---------------------------------------------------------------------------", 1
    )[0]
    assert normal.index("if (AutoAttack())") < normal.index("RandomMove();")
    cached = attack.split("if (m_AttNpc[0])", 1)[1].split("// 目标已经死亡", 1)[0]
    assert "GpMap->m_NpcList.FindName(m_AttNpc)" in cached
    assert "Npc = GetNearestNpc();" in cached
    missing = cached.split("// 目标已经消失", 1)[1]
    assert "if (!Npc)" in missing and "m_AttNpc[0] = 0;" in missing
    assert "return false;" in missing and "GetNearestNpc" not in missing
    return {"source_sha256": digest(path), "source_contract": "Assistant.cpp:515-549"}


def fixture_gate(provenance_path: Path) -> dict:
    world = json.loads(WORLD.read_text(encoding="utf-8"))
    provenance = json.loads(provenance_path.read_text(encoding="utf-8"))
    assert world["format"] == "xlqy-test-world"
    assert world["id"] == provenance["world_id"] == "assistant/cached-combat-loss"
    assert provenance["declaration_sha256"] == digest(WORLD)
    assert world["clock"]["kind"] == "controlled"
    assert world["random_seed"] == provenance["random_seed"]
    account = world["accounts"][0]
    character = account["characters"][0]
    assert account["id"] == ACCOUNT and account["password"] == {"kind": "test-default"}
    assert character["name"] == CHARACTER and character["location"]["map"] == MAP
    assert character["equipment"] == [{"slot": "pet", "item": "雪刃虎",
                                       "pet_level": 90, "pet_faith": 220,
                                       "pet_full_life": True}]
    assert provenance["storage_namespace"].startswith("xlqy3_test_world_")
    return {"world_id": world["id"], "declaration_sha256": digest(WORLD),
            "provenance_sha256": digest(provenance_path),
            "storage_namespace": provenance["storage_namespace"]}


def url_gate(url: str, ws_url: str, backend: str) -> None:
    page, ws, api = urlsplit(url), urlsplit(ws_url), urlsplit(backend)
    # The open-source scrub replaced the tailnet host with a placeholder;
    # the Rust entry already requires XLQY_E2E_PUBLIC_HOST to be the full
    # MagicDNS name, so gate on that instead of a literal host.
    expected_host = os.environ.get("XLQY_E2E_PUBLIC_HOST", "dev.example.com")
    assert page.scheme == api.scheme == "http" and ws.scheme == "ws"
    assert page.hostname == ws.hostname == api.hostname == expected_host
    assert page.port is not None and api.port is not None and ws.port == api.port
    assert page.path.endswith("/") and api.path in ("", "/") and ws.path == "/ws"
    assert not page.query and not page.fragment and not api.query and not api.fragment
    for checked in (url, backend.rstrip("/") + "/"):
        with urlopen(Request(checked, method="HEAD"), timeout=10) as response:
            assert response.status == 200, checked


def grid() -> tuple[dict, bytes]:
    catalog = json.loads((ROOT / "data/maps/obstacles/catalogue.json").read_text())
    rows = [row for row in catalog["maps"] if row["name"] == MAP]
    assert len(rows) == 1 and rows[0]["client_server_match"] is True
    row = rows[0]
    raw = (ROOT / "data/maps" / row["file"]).read_bytes()
    assert len(raw) == row["cols"] * row["rows"] * 2
    return row, raw


def passable(row: dict, raw: bytes, point: tuple[int, int]) -> bool:
    x, y = point
    col, line = x // 64, y // 32
    if not (0 <= col < row["cols"] and 0 <= line < row["rows"]):
        return False
    return struct.unpack_from("<H", raw, 2 * (line * row["cols"] + col))[0] == 0


def source_line_clear(row: dict, raw: bytes, origin: tuple[int, int], point: tuple[int, int]) -> bool:
    dx, dy = point[0] - origin[0], point[1] - origin[1]
    distance = math.isqrt(dx * dx + 4 * dy * dy)
    if distance == 0:
        return False
    cosine_x, cosine_y = math.trunc(dx * 1000 / distance), math.trunc(dy * 1000 / distance)
    return all(passable(row, raw, (
        origin[0] + math.trunc(step * cosine_x / 1000),
        origin[1] + math.trunc(step * cosine_y / 1000),
    )) for step in range(0, distance, 8))


def visible_b(player: tuple[int, int], a: tuple[int, int], row: dict, raw: bytes) -> tuple[int, int]:
    a_distance = (a[0] - player[0]) ** 2 + 4 * (a[1] - player[1]) ** 2
    candidates = []
    for x in range(max(32, player[0] - 640) // 64 * 64 + 32, player[0] + 641, 64):
        for y in range(max(16, player[1] - 320) // 32 * 32 + 16, player[1] + 321, 32):
            point = (x, y)
            distance = (x - player[0]) ** 2 + 4 * (y - player[1]) ** 2
            if (point == a or distance <= a_distance + 40_000
                    or abs(x - player[0]) >= 768 or abs(y - player[1]) >= 512
                    or not TARGET.CITY.source_city_contains(x, y)
                    or not passable(row, raw, point)
                    or not source_line_clear(row, raw, player, point)):
                continue
            candidates.append((abs(y - a[1]), abs(x - a[0]), distance, point))
    assert candidates, "no second source-clear visible combat cell"
    return min(candidates)[-1]


def distant_a(positions: list[tuple[int, int]], row: dict, raw: bytes) -> tuple[int, int]:
    px, py = positions[0]
    candidates = []
    for x in range(32, row["cols"] * 64, 64):
        if any(abs(x - point[0]) < 1_536 for point in positions):
            continue
        for y in range(max(16, py - 400) // 32 * 32 + 16, py + 401, 32):
            point = (x, y)
            if (TARGET.CITY.source_city_contains(x, y)
                    and passable(row, raw, point)):
                candidates.append((abs(x - px), abs(y - py), point))
    assert candidates, "no source-passable cell safely beyond the introduction boundary"
    return min(candidates)[-1]


def source_actor_state(backend: str, identity: str) -> dict:
    query = urlencode({"map": MAP, "actor_id": identity})
    endpoint = backend.rstrip("/") + "/debug/simulation/source-npc-ai-state?" + query
    with urlopen(Request(endpoint, method="GET"), timeout=10) as response:
        assert response.status == 204 and response.read() == b""
        return {"position": [int(response.headers["x-xlqy-debug-actor-x"]),
                             int(response.headers["x-xlqy-debug-actor-y"])],
                "state": int(response.headers["x-xlqy-debug-actor-state"]),
                "simulation_time_ms": int(response.headers["x-xlqy-debug-simulation-time-ms"])}


def render_gate(browser: GameBrowser, present: set[str], absent: set[str] = frozenset()) -> dict:
    browser.ready(expect_enemy=True)
    view = browser.ev(R)
    assert view["map_name"] == MAP and view["map"]["ready"] is True
    assert view["map"]["background"]["ready"] is True
    assert view["map"]["background"]["failed"] == 0
    assert view["map"]["textures"]["failed"] == 0
    assert view["map"]["textures"]["loading"] == 0
    assert view["map"]["textures"]["not_loaded"] == 0
    assert view["map"]["textures"]["loaded"] > 0
    assert view["player"]["sprite_drawn"] is True
    assert view["actor_sprites"]["failed"] == 0
    assert view["actor_sprites"]["loaded"] == view["actor_count"]
    assert not [e["id"] for e in view["entities"]
                if not e["has_sprite"] or e["rendered_as"] != "sprite"], view["entities"]
    actors = {e["id"]: e for e in view["entities"]}
    assert all(identity in actors and actors[identity]["hp"] > 0
               and actors[identity]["frame_url"] for identity in present)
    assert all(identity not in actors for identity in absent)
    return {"map_ready": True, "background_ready": True,
            "texture_loaded": view["map"]["textures"]["loaded"],
            "actor_count": view["actor_count"], "actor_loaded": view["actor_sprites"]["loaded"],
            "player_sprite": True, "assistant": view["assistant_status_ui"],
            "actors": {identity: {"id": actors[identity]["id"],
                                   "hp": actors[identity]["hp"],
                                   "point": [actors[identity]["world_x"], actors[identity]["world_y"]],
                                   "frame_url": actors[identity]["frame_url"]}
                       for identity in present}}


def next_callback(browser: GameBrowser, backend: str) -> dict:
    before = PHASE.scheduler_phase(backend, CHARACTER)
    current = before
    client_seconds = browser.ev(R + ".timeline.seconds")
    assert browser.ev(R + ".timeline.paused") is True
    for frames in range(1, 66):
        target = current["sim_ms"] + 40
        with urlopen(Request(backend.rstrip("/") + "/debug/simulation/advance/40", method="POST"),
                     timeout=30) as response:
            assert response.status == 204 and response.read() == b""
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            current = PHASE.scheduler_phase(backend, CHARACTER)
            assert current["sim_ms"] == target, "external clock mutation"
            if (current["world_next_frame_due_ms"] > target
                    and current["next_assistant_poll_due_ms"] > target):
                break
            time.sleep(0.01)
        else:
            raise AssertionError(f"ordinary scheduler frame did not finish: {current}")
        if current["mainloop_counter"] > before["mainloop_counter"]:
            break
    else:
        raise AssertionError(f"no MainLoop callback within 65 ordinary frames: {current}")
    assert current["mainloop_counter"] == before["mainloop_counter"] + 1
    browser.activate()
    browser.ev(f"window.xlqy_time('advance',{frames * 40});true")
    browser.wait(f"Math.abs({R}.timeline.seconds-{client_seconds + frames * 0.04})<0.0005")
    return {"before": before, "after": current, "frames": frames}


def history(browser: GameBrowser, kind: str, cursor: int) -> dict:
    function = "xlqy_transport_history" if kind == "transport" else "xlqy_action_history"
    result = browser.ev(f"JSON.parse(window.{function}({cursor}))")
    assert result["gap"] is False and result["latest"] >= cursor
    return result


def wait_snapshot(browser: GameBrowser, cursor: int, run_id: int) -> dict:
    browser.wait("(()=>{const h=JSON.parse(window.xlqy_transport_history(" + str(cursor)
                 + "));return !h.gap&&h.events.some(e=>e.event==='assistant_state'"
                 + "&&e.source==='snapshot'&&e.run_id===" + str(run_id) + ");})()")
    result = history(browser, "transport", cursor)
    snapshots = [event for event in result["events"] if event["event"] == "assistant_state"
                 and event["source"] == "snapshot" and event["run_id"] == run_id]
    # The ordinary 100 ms session poll publishes intermediate snapshots too;
    # MainLoop itself is counted independently by the read-only phase route.
    assert snapshots, result
    return result


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("url", "ws-url", "backend-url", "expected-wasm-sha256"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--fixture-provenance", required=True, type=Path)
    parser.add_argument("--work-dir", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    args.work_dir, args.out = args.work_dir.resolve(), args.out.resolve()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve prior evidence"
    url_gate(args.url, args.ws_url, args.backend_url)
    assert re.fullmatch(r"[0-9a-f]{64}", args.expected_wasm_sha256)
    source = source_gate()
    fixture = fixture_gate(args.fixture_provenance)
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    chrome = subprocess.run([E2E_CHROME, "status"], check=True,
                            capture_output=True, text=True).stdout.strip()
    browser = GameBrowser(args.work_dir)
    browser.url = RIGHT.scenario_url(
        args.url, account=ACCOUNT, password="dev", character=CHARACTER,
        ws_url=args.ws_url, server_http_base=args.backend_url,
        # The game server serves no art (db643371b); the static origin does.
        asset_base=static_asset_base(args.url))
    report: dict = {"status": "running", "browser_e2e": False,
                    "scenario": "source-assistant-cached-combat-target-lost-next-callback",
                    "source": source, "fixture": fixture, "chrome": chrome,
                    "templates": [TARGET.source_template(A_NAME, 2),
                                  TARGET.source_template(B_NAME, 0)],
                    "page_base": args.url, "checks": {},
                    "limitations": [
                        "NpcView does not expose the pet's owned_target_id. The browser asserts no B pet action before the following callback; the runtime AAA must separately reject a same-callback CoordinateCompanions(B) intent."
                    ]}
    opened = False
    try:
        opened = True
        LIFECYCLE.open_existing_character(browser, ACCOUNT, CHARACTER)
        browser.ev("window.xlqy_time('pause',0);true")
        browser.wait(R + ".timeline.paused===true")
        report["wasm"] = {"sha256": digest_wasm(browser, args.expected_wasm_sha256)}
        initial = browser.ev(R)
        player = TARGET.source_protocol_point(tuple(initial["player"]["confirmed"]))
        geometry = TARGET.source_geometry(player)
        a_point = tuple(geometry["near"])
        grid_row, grid_raw = grid()
        b_point = visible_b(player, a_point, grid_row, grid_raw)
        a_id, b_id = actor_id(A_NAME), actor_id(B_NAME)
        report["geometry"] = {"player": player, "a": a_point, "b": b_point,
                              "obstacle_sha256": hashlib.sha256(grid_raw).hexdigest()}
        TARGET.post_control(args.backend_url, "/debug/simulation/combat/showcase",
                            {"map": MAP, "name": A_NAME, "x": a_point[0] + 392,
                             "y": a_point[1], "count": 1, "reset": "true"})
        TARGET.post_control(args.backend_url, "/debug/simulation/combat/showcase",
                            {"map": MAP, "name": B_NAME, "x": b_point[0] + 392,
                             "y": b_point[1], "count": 1, "reset": "false"})
        browser.wait(R + ".entities.some(e=>e.id===" + json.dumps(a_id, ensure_ascii=False)
                     + ")&&" + R + ".entities.some(e=>e.id==="
                     + json.dumps(b_id, ensure_ascii=False) + ")")
        report["arranged"] = render_gate(browser, {a_id, b_id})
        assert report["arranged"]["actors"][a_id]["point"] == list(a_point)
        assert report["arranged"]["actors"][b_id]["point"] == list(b_point)
        config = LIFECYCLE.set_isolated_config(browser, combat=True, auto_mount=False)
        assert config["activities"] == {"pickup": False, "skin": False,
                                        "gather": False, "mine": False, "combat": True}
        LIFECYCLE.window(browser)
        browser.click("assistant.tab.保护助手")
        if browser.ev(R + ".assistant_config_ui.draft_escape.blue"):
            browser.click("assistant.escape.blue.enabled")
            browser.click("assistant.save")
            browser.wait("!" + R + ".assistant_config_ui.dirty&&!"
                         + R + ".assistant_config_ui.saving")
        assert browser.ev(R + ".assistant_config_ui.saved_escape.blue") is False
        # A successful 应用设置 closes the window (assistant/window/update.rs
        # Applied), so reopen it for the start switch.
        LIFECYCLE.window(browser)
        browser.click("assistant.start")
        browser.wait(S + ".running===true")
        LIFECYCLE.window(browser, False)
        run_id = browser.ev(S + ".run_id")
        assert type(run_id) is int and run_id > 0
        report["run_id"] = run_id
        before_first = history(browser, "transport", 0)["latest"]
        report["acquire_tick"] = next_callback(browser, args.backend_url)
        wait_snapshot(browser, before_first, run_id)
        browser.wait(S + ".target_entity_id===" + json.dumps(a_id, ensure_ascii=False))
        report["cached_a"] = render_gate(browser, {a_id, b_id})
        assert report["cached_a"]["assistant"]["run_id"] == run_id
        assert report["cached_a"]["actors"][a_id]["hp"] > 0
        initial_pet_ids = {e["id"] for e in browser.ev(R)["entities"] if e["kind"] == "pet"}
        assert initial_pet_ids, "starter pet is missing; cannot cover companion cadence"
        assert not [e for e in history(browser, "action", 0)["events"]
                    if e.get("target_id") == b_id
                    and e.get("actor_id") in initial_pet_ids | {"entity/player/" + CHARACTER}]
        b_before = source_actor_state(args.backend_url, b_id)
        report["b_world_before_departure"] = b_before
        view = browser.ev(R)
        positions = [TARGET.source_protocol_point(tuple(view["player"][key]))
                     for key in ("confirmed", "predicted")]
        far_point = distant_a(positions, grid_row, grid_raw)
        report["geometry"]["a_departure"] = far_point
        phase_before_loss = PHASE.scheduler_phase(args.backend_url, CHARACTER)
        despawn_cursor = history(browser, "transport", 0)["latest"]
        TARGET.post_control(args.backend_url, "/debug/simulation/combat/relocate",
                            {"map": MAP, "name": A_NAME, "index": 0,
                             "x": far_point[0], "y": far_point[1]})
        browser.wait("!" + R + ".entities.some(e=>e.id==="
                     + json.dumps(a_id, ensure_ascii=False) + ")")
        departed = history(browser, "transport", despawn_cursor)
        assert any(e["event"] == "npc_despawned" and e["id"] == a_id
                   for e in departed["events"]), departed
        assert source_actor_state(args.backend_url, a_id)["position"] == list(far_point)
        report["b_world_after_departure"] = source_actor_state(args.backend_url, b_id)
        assert report["b_world_after_departure"] == b_before
        assert PHASE.scheduler_phase(args.backend_url, CHARACTER)["mainloop_counter"] == phase_before_loss["mainloop_counter"]
        report["after_departure"] = render_gate(browser, {b_id}, {a_id})
        for field in ("id", "hp", "point"):
            assert (report["after_departure"]["actors"][b_id][field]
                    == report["cached_a"]["actors"][b_id][field])
        action_cursor = history(browser, "action", 0)["latest"]
        first_cursor = history(browser, "transport", 0)["latest"]
        report["lost_tick"] = next_callback(browser, args.backend_url)
        report["lost_transport"] = wait_snapshot(browser, first_cursor, run_id)
        browser.wait(S + ".target_entity_id===''")
        report["after_lost_callback"] = render_gate(browser, {b_id}, {a_id})
        first_actions = history(browser, "action", action_cursor)
        pet_ids = {e["id"] for e in browser.ev(R)["entities"] if e["kind"] == "pet"}
        assert pet_ids == initial_pet_ids, "starter pet changed during one assistant run"
        offender_ids = pet_ids | {"entity/player/" + CHARACTER}
        b_player_pet_actions = [e for e in first_actions["events"]
                                if e.get("target_id") == b_id
                                and e.get("actor_id") in offender_ids]
        report["first_callback_actions"] = first_actions
        assert not b_player_pet_actions, first_actions
        assert report["after_lost_callback"]["assistant"]["run_id"] == run_id
        assert report["lost_tick"]["before"]["mainloop_counter"] == phase_before_loss["mainloop_counter"]
        second_cursor = history(browser, "transport", 0)["latest"]
        report["reacquire_tick"] = next_callback(browser, args.backend_url)
        report["reacquire_transport"] = wait_snapshot(browser, second_cursor, run_id)
        browser.wait(S + ".target_entity_id===" + json.dumps(b_id, ensure_ascii=False))
        report["after_reacquire"] = render_gate(browser, {b_id}, {a_id})
        assert report["after_reacquire"]["assistant"]["run_id"] == run_id
        assert report["reacquire_tick"]["before"]["mainloop_counter"] == report["lost_tick"]["after"]["mainloop_counter"]
        report["checks"] = {
            "source_lost_cache": source["source_contract"] == "Assistant.cpp:515-549",
            "fixture_b_identity_retained": (report["after_departure"]["actors"][b_id]["id"] == b_id
                                           and report["b_world_after_departure"] == b_before),
            "one_callback_without_b": (not report["after_lost_callback"]["assistant"]["target_entity_id"]
                                       and not b_player_pet_actions),
            "following_callback_acquires_b": report["after_reacquire"]["assistant"]["target_entity_id"] == b_id,
            "same_run": all(report[key]["assistant"]["run_id"] == run_id
                            for key in ("cached_a", "after_lost_callback", "after_reacquire")),
            "all_visible_sprites_loaded": all(report[key]["actor_loaded"] == report[key]["actor_count"]
                                              for key in ("arranged", "cached_a", "after_departure",
                                                          "after_lost_callback", "after_reacquire")),
        }
        assert all(report["checks"].values()), report["checks"]
        browser.pw("screenshot", "--filename", str(args.out / "cached-target-b-next-callback.png"))
        report["status"], report["browser_e2e"] = "passed", True
    except Exception as error:
        report.update(status="failed", browser_e2e=False, error=repr(error))
        if opened:
            try:
                report["failure_render"] = browser.ev(R)
                browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
            except Exception as diagnostic_error:  # noqa: BLE001 - retain original failure
                report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if opened:
            try:
                if browser.ev(S + ".running"):
                    LIFECYCLE.window(browser)
                    browser.click("assistant.stop")
                    browser.wait("!" + S + ".running")
                browser.pw("close")
            except Exception as cleanup_error:  # noqa: BLE001 - best-effort tab cleanup
                report.update(status="failed", browser_e2e=False,
                              cleanup_error=repr(cleanup_error))
        (args.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(json.dumps({"status": report["status"], "browser_e2e": report["browser_e2e"]}))


def digest_wasm(browser: GameBrowser, expected: str) -> str:
    # The release build serves the module as ordered parts (gameplay_browser.wasm).
    served = served_wasm_digest(browser)
    actual = served["sha256"]
    assert actual == expected, {
        "expected_wasm": expected, "actual_wasm": actual, "urls": served["urls"],
    }
    return actual


if __name__ == "__main__":
    main()
