"""Real Chrome proof that a source-visible NPC blocks an Assistant route live.

The runner requires a fresh, attested, isolated ``--debug-simulation`` server.
It uses production Assistant controls and authoritative FlatBuffers movement;
the debug routes only arrange one real source herb and one real source enemy.
No import-time browser, server, or filesystem mutation occurs.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import ipaddress
import json
import re
import shlex
import struct
import subprocess
import time
import uuid
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


ROOT = Path(__file__).resolve().parents[2]
HOST = "dev.example.com"
MAP = "杭州城"
HERB = "并蒂莲"
HERB_ID = "entity/npc-spawn/debug-resource-showcase/gather/000"
BLOCKER = "蓝灵兽"
BLOCKER_ID = f"entity/npc-spawn/debug-combat-showcase/{BLOCKER}/000"
R = "JSON.parse(window.xlqy_render())"
S = R + ".assistant_status_ui"


def sidecar(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


RESOURCES = sidecar("assistant-resources-pwright.py")


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def source_gate() -> dict:
    gathering = ROOT / "data/gathering/catalogue.json"
    monsters = ROOT / "data/monsters/templates.json"
    catalogue = json.loads(gathering.read_text(encoding="utf-8"))
    category = next(row for row in catalogue["categories"] if row["id"] == "gather")
    assert category["tables"][0]["name"] == HERB
    assert category["skill_id"] == "生活/采集"
    templates = json.loads(monsters.read_text(encoding="utf-8"))
    enemy = [row for row in templates if row["name"] == BLOCKER]
    assert len(enemy) == 1 and enemy[0]["entity_kind"] == "Enemy"
    assert enemy[0]["template_id"] == f"npc-template/npc-list/{BLOCKER}"
    return {"gathering_sha256": sha256(gathering), "monsters_sha256": sha256(monsters),
            "herb": HERB, "blocker": BLOCKER, "blocker_template": enemy[0]["template_id"]}


def checked_url(url: str, backend: str, expected_route: str) -> tuple[str, int]:
    page, service = urlsplit(url), urlsplit(backend)
    assert page.scheme == service.scheme == "http"
    assert page.hostname == service.hostname == HOST
    assert page.port is not None and service.port is not None
    assert page.port != service.port, "static site and game backend must be separate"
    assert expected_route.startswith("/xlqy-") and expected_route.endswith("/")
    assert page.path == expected_route and not page.fragment
    assert service.path in ("", "/") and not service.query and not service.fragment
    query = parse_qs(page.query)
    assert query.get("debug-simulation") == ["1"]
    assert query.get("server-port") == [str(service.port)], "explicit isolated backend required"
    assert query.get("server-hostname", [HOST]) == [HOST]
    assert "ws-url" not in query and "server-http-base" not in query
    return f"{service.scheme}://{service.netloc}", service.port


def validate_isolated_backend(
    url: str, backend: str, expected_route: str, pid: int, binary: Path,
    expected_sha256: str, namespace: str,
) -> dict:
    origin, port = checked_url(url, backend, expected_route)
    assert pid > 1 and binary.is_file()
    assert re.fullmatch(r"[0-9a-f]{64}", expected_sha256)
    assert re.fullmatch(r"[A-Za-z0-9_]+", namespace)
    assert sha256(binary) == expected_sha256, "wrong release binary"
    command = subprocess.run(["ps", "-p", str(pid), "-o", "command="],
                             check=True, capture_output=True, text=True).stdout.strip()
    tokens = shlex.split(command)
    assert tokens and "--debug-simulation" in tokens
    assert "--ws-plain-bind" in tokens and "--storage-url" in tokens
    bound = tokens[tokens.index("--ws-plain-bind") + 1]
    bound_ip, separator, bound_port = bound.rpartition(":")
    assert separator and int(bound_port) == port
    assert ipaddress.ip_address(bound_ip) in ipaddress.ip_network("100.64.0.0/10")
    storage_url = tokens[tokens.index("--storage-url") + 1]
    assert storage_url.startswith("sqlite:") and storage_url.endswith(f"/{namespace}.sqlite3"), \
        "wrong isolated save"
    cwd_lines = subprocess.run(["lsof", "-a", "-p", str(pid), "-d", "cwd", "-Fn"],
                               check=True, capture_output=True, text=True).stdout.splitlines()
    cwd = [line[1:] for line in cwd_lines if line.startswith("n")]
    assert len(cwd) == 1 and (Path(cwd[0]) / tokens[0]).resolve() == binary.resolve()
    listeners = subprocess.run(
        ["lsof", "-nP", "-t", f"-iTCP:{port}", "-sTCP:LISTEN"],
        check=True, capture_output=True, text=True,
    ).stdout.splitlines()
    assert listeners == [str(pid)], "isolated listener owner changed"
    with urlopen(Request(url, method="HEAD"), timeout=10) as response:
        assert response.status == 200
    with urlopen(Request(origin + "/", method="HEAD"), timeout=10) as response:
        assert response.status == 200
    return {"server_pid": pid, "server_binary_sha256": expected_sha256,
            "backend_origin": origin, "backend_port": port,
            "storage_namespace": namespace, "isolated_listener_verified": True}


def _u16(data: bytes, at: int) -> int:
    assert 0 <= at <= len(data) - 2, "truncated FlatBuffers u16"
    return struct.unpack_from("<H", data, at)[0]


def _u32(data: bytes, at: int) -> int:
    assert 0 <= at <= len(data) - 4, "truncated FlatBuffers u32"
    return struct.unpack_from("<I", data, at)[0]


def _i32(data: bytes, at: int) -> int:
    assert 0 <= at <= len(data) - 4, "truncated FlatBuffers i32"
    return struct.unpack_from("<i", data, at)[0]


def _field(data: bytes, table: int, ordinal: int) -> int:
    assert 4 <= table <= len(data) - 4
    vtable = table - _i32(data, table)
    length = _u16(data, vtable)
    assert 4 <= length <= 256 and 0 <= vtable <= len(data) - length
    offset_at = vtable + 4 + ordinal * 2
    assert offset_at + 2 <= vtable + length, "missing required FlatBuffers field"
    offset = _u16(data, offset_at)
    assert offset > 0 and table + offset < len(data), "empty required FlatBuffers field"
    return table + offset


def _optional_field(data: bytes, table: int, ordinal: int) -> int | None:
    assert 4 <= table <= len(data) - 4
    vtable = table - _i32(data, table)
    length = _u16(data, vtable)
    assert 4 <= length <= 256 and 0 <= vtable <= len(data) - length
    offset_at = vtable + 4 + ordinal * 2
    if offset_at + 2 > vtable + length:
        return None
    offset = _u16(data, offset_at)
    if offset == 0:
        return None
    assert table + offset < len(data)
    return table + offset


def _target(data: bytes, at: int) -> int:
    target = at + _u32(data, at)
    assert at < target < len(data), "invalid FlatBuffers offset"
    return target


def _coord(data: bytes, at: int) -> list[int]:
    x, y = _i32(data, at), _i32(data, at + 4)
    assert 0 <= x <= 65535 and 0 <= y <= 65535, "invalid source coordinate"
    return [x, y]


def decode_source_path(frame: bytes) -> dict:
    """Decode only the source S2cPathResponse, never reinterpret JSON or HTML."""
    assert len(frame) >= 32 and _u32(frame, 0) == len(frame) - 4
    wrapper = _target(frame, 4)
    assert frame[_field(frame, wrapper, 0)] == 65, "not S2cPathResponse"
    response = _target(frame, _field(frame, wrapper, 1))
    request_end = _coord(frame, _field(frame, response, 0))
    effective_end = _coord(frame, _field(frame, response, 1))
    blocked_at = _optional_field(frame, response, 2)
    blocked = frame[blocked_at] if blocked_at is not None else 0
    assert blocked in (0, 1)
    vector = _target(frame, _field(frame, response, 3))
    length = _u32(frame, vector)
    assert 0 < length <= 1000 and vector + 4 + 8 * length <= len(frame)
    waypoints = [_coord(frame, vector + 4 + 8 * index) for index in range(length)]
    assert effective_end == waypoints[-1]
    return {"request_end": request_end, "effective_end": effective_end,
            "target_was_blocked": bool(blocked), "waypoints": waypoints}


def path_request(backend: str, start: list[int], end: list[int]) -> dict:
    query = urlencode({"map": MAP, "start_x": start[0], "start_y": start[1],
                       "end_x": end[0], "end_y": end[1], "mounted": "false"})
    with urlopen(backend.rstrip("/") + "/path?" + query, timeout=30) as response:
        assert response.status == 200
        assert response.headers.get("Content-Type", "").split(";", 1)[0] == (
            "application/vnd.google.flatbuffers"
        )
        path = decode_source_path(response.read())
    assert path["request_end"] == end
    return path


def source_map() -> dict:
    catalogue = json.loads((ROOT / "data/maps/obstacles/catalogue.json").read_text())
    maps = [row for row in catalogue["maps"] if row["name"] == MAP]
    assert len(maps) == 1 and maps[0]["client_server_match"] is True
    row = maps[0]
    assert row["cell_width"] == 64 and row["cell_height"] == 32
    raw = (ROOT / "data/maps" / row["file"]).read_bytes()
    assert len(raw) == row["cols"] * row["rows"] * 2
    return {"row": row, "raw": raw}


def passable(grid: dict, point: tuple[int, int] | list[int]) -> bool:
    x, y = point
    row = grid["row"]
    col, line = x // 64, y // 32
    return (0 <= col < row["cols"] and 0 <= line < row["rows"]
            and _u16(grid["raw"], 2 * (line * row["cols"] + col)) == 0)


def cell(point: tuple[int, int] | list[int]) -> tuple[int, int]:
    return point[0] // 64, point[1] // 32


def select_geometry(start: list[int], entities: list[dict], backend: str) -> dict:
    """Select a short source-straight route with an actor-free early waypoint."""
    assert len(start) == 2 and all(type(value) is int for value in start)
    grid = source_map()
    assert passable(grid, start)
    source_col, source_row = cell(start)
    busy = {cell([entity["world_x"], entity["world_y"]]) for entity in entities}
    candidates = []
    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        cells = [(source_col + step * dx, source_row + step * dy) for step in range(1, 9)]
        points = [(col * 64 + 32, line * 32 + 16) for col, line in cells]
        if not all(passable(grid, point) and cell(point) not in busy for point in points):
            continue
        end = list(points[-1])
        path = path_request(backend, start, end)
        # The resource itself will occupy the destination cell. Its source
        # fallback may trim the final waypoint, but these first five cannot
        # change in the required unobstructed straight corridor.
        if path["waypoints"][:5] != [list(point) for point in points[:5]]:
            continue
        candidates.append({"target": end, "blocker": list(points[2]),
                           "static_path": path, "direction": [dx, dy]})
    assert candidates, "no visible, source-straight, actor-free eight-cell route"
    selected = candidates[0]
    blocker_cell = cell(selected["blocker"])
    path_cells = {cell(point) for point in selected["static_path"]["waypoints"]}
    vacate = None
    for radius in range(4, 11):
        for dc in range(-radius, radius + 1):
            for dr in range(-radius, radius + 1):
                if max(abs(dc), abs(dr)) != radius:
                    continue
                candidate = ((blocker_cell[0] + dc) * 64 + 32,
                             (blocker_cell[1] + dr) * 32 + 16)
                if (passable(grid, candidate) and cell(candidate) not in path_cells
                        and cell(candidate) not in busy
                        and abs(candidate[0] - start[0]) < 1024
                        and abs(candidate[1] - start[1]) < 768):
                    vacate = list(candidate)
                    break
            if vacate:
                break
        if vacate:
            break
    assert vacate is not None, "no visible off-route relocation cell"
    selected["vacate"] = vacate
    selected["obstacle_file"] = grid["row"]["file"]
    selected["obstacle_sha256"] = hashlib.sha256(grid["raw"]).hexdigest()
    return selected


def control(backend: str, route: str, **query: object) -> None:
    url = backend.rstrip("/") + "/debug/simulation/" + route + "?" + urlencode(query)
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        body = response.read()
        assert response.status == 204 and not body, (route, response.status, body)


def actor(browser: GameBrowser, identity: str, point: list[int]) -> dict:
    expression = R + ".entities.find(e=>e.id===" + json.dumps(identity, ensure_ascii=False) + ")"
    browser.wait("(()=>{const e=" + expression + ";return e?.has_sprite&&"
                 "e?.rendered_as==='sprite'&&Boolean(e?.frame_url)&&"
                 f"e.world_x==={point[0]}&&e.world_y==={point[1]};}})()")
    found = browser.ev(expression)
    assert found["has_sprite"] is True and found["rendered_as"] == "sprite"
    return found


def render_gate(view: dict) -> dict:
    gate = {"player_drawn": view["player"]["sprite_drawn"],
            "player_frame_url": view["player"]["frame_url"],
            "map_ready": view["map"]["ready"],
            "background": view["map"]["background"],
            "textures": view["map"]["textures"],
            "actor_count": view["actor_count"],
            "sprites": view["actor_sprites"],
            "unrendered": [entity["id"] for entity in view["entities"]
                           if not entity["has_sprite"] or entity["rendered_as"] != "sprite"]}
    assert gate["player_drawn"] is True and gate["player_frame_url"]
    assert gate["map_ready"] is True and gate["background"]["ready"] is True
    assert gate["background"]["failed"] == gate["textures"]["failed"] == 0
    assert gate["sprites"] == {"loaded": gate["actor_count"], "loading": 0,
                               "failed": 0, "not_loaded": 0} and gate["unrendered"] == []
    return gate


def configure_gather_only(browser: GameBrowser) -> dict:
    activity = RESOURCES.configure(browser, RESOURCES.CASES[0], matching=True)
    RESOURCES.window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.技能助手")
    config = R + ".assistant_config_ui"
    for index in range(6):
        if not browser.ev(config + f".draft_attack_skills[{index}].disabled"):
            browser.click(f"assistant.skill.attack.{index}.toggle")
    for index in range(4):
        if not browser.ev(config + f".draft_support_skills[{index}].disabled"):
            browser.click(f"assistant.skill.buff.{index}.toggle")
    if browser.ev(config + ".dirty"):
        browser.click("assistant.save")
    browser.wait("!" + config + ".dirty&&!" + config + ".saving")
    saved = browser.ev(config)
    assert [row["kind"] for row in saved["saved_activities"] if row["enabled"]] == ["gather"]
    assert all(row["disabled"] for row in saved["saved_attack_skills"])
    assert all(row["disabled"] for row in saved["saved_support_skills"])
    RESOURCES.window(browser, "Assistant", "assistant.close", False)
    return {"activity": activity,
            "all_attack_disabled": True, "all_support_disabled": True,
            "revision": saved["base_revision"]}


def history(browser: GameBrowser, cursor: int) -> dict:
    result = browser.ev(f"JSON.parse(window.xlqy_transport_history({cursor}))")
    assert result["gap"] is False and result["latest"] >= cursor
    return result


def movement(events: list[dict], player_id: str, kind: str) -> list[dict]:
    return [event for event in events
            if event.get("event") == kind and event.get("id") == player_id]


def assess(report: dict) -> dict[str, bool]:
    geometry = report["geometry"]
    initial = report["initial_plan"]
    blocked = report["blocked_stop"]
    resumed = report["resumed_plan"]
    blocker = report["blocker"]
    vacated = report["vacated_blocker"]
    herb = report["herb"]
    player_id = report["player_id"]
    events = report["movement_events"]
    blocker_cell = cell(geometry["blocker"])
    vacated_change = report["vacated_npc_change"]
    checks = {
        "source_and_full_render_gate": (
            report["source"]["herb"] == HERB and report["source"]["blocker"] == BLOCKER
            and len(report["render_gates"]) >= 4
            and all(gate["player_drawn"] and gate["player_frame_url"]
                    and gate["map_ready"] and gate["background"]["ready"]
                    and gate["background"]["failed"] == gate["textures"]["failed"] == 0
                    and gate["actor_count"] > 0
                    and gate["sprites"]["loaded"] == gate["actor_count"]
                    and gate["sprites"]["loading"] == gate["sprites"]["failed"]
                    == gate["sprites"]["not_loaded"] == 0 and not gate["unrendered"]
                    for gate in report["render_gates"])
        ),
        "real_source_actors": (
            herb["id"] == HERB_ID and herb["name"] == HERB and herb["has_sprite"]
            and herb["frame_url"] and herb["rendered_as"] == "sprite"
            and herb["kind"] == "task" and herb["actor_class"] == "task"
            and herb["interaction"] == "gather"
            and blocker["id"] == BLOCKER_ID and blocker["name"] == BLOCKER
            and blocker["has_sprite"] and blocker["frame_url"]
            and blocker["rendered_as"] == "sprite" and blocker["kind"] == "enemy"
            and blocker["state"] == 1 and blocker["hp"] > 0
            and [blocker["world_x"], blocker["world_y"]] == geometry["blocker"]
            and vacated["id"] == BLOCKER_ID and vacated["state"] == 1
            and vacated["hp"] == blocker["hp"]
            and [vacated["world_x"], vacated["world_y"]] == geometry["vacate"]
            and cell(geometry["vacate"]) != blocker_cell
        ),
        "initial_assistant_motion": (
            initial["id"] == player_id and initial["event"] == "motion_plan"
            and initial["waypoint_count"] >= 4 and initial["mounted"] is False
            and initial["endpoint"] == geometry["target"]
            and initial["waypoint_count"] == len(geometry["static_path"]["waypoints"])
            and geometry["static_path"]["waypoints"][2] == geometry["blocker"]
            and report["initial_server_motion"] == {
                "movement_id": initial["movement_id"], "source": "assistant",
                "run_id": report["run_id"], "actor_id": player_id, "map_id": MAP,
            }
            and report["run_id"] > 0 and report["target_before_block"] == HERB_ID
        ),
        "standing_npc_blocks_live_waypoint": (
            blocked["event"] == "motion_stopped" and blocked["id"] == player_id
            and blocked["movement_id"] == initial["movement_id"]
            and blocked["reason"] == "blocked" and blocked["seq"] > initial["seq"]
            and cell(blocked["position"]) != blocker_cell
            and [blocker["world_x"], blocker["world_y"]] == geometry["blocker"]
        ),
        "vacated_cell_replans_same_resource": (
            resumed["event"] == "motion_plan" and resumed["id"] == player_id
            and resumed["movement_id"] > blocked["movement_id"]
            and resumed["seq"] > blocked["seq"]
            and resumed["from"] == blocked["position"]
            and report["run_id_after"] == report["run_id"]
            and report["target_after_vacate"] == HERB_ID
            and vacated_change["event"] == "npc_changed"
            and vacated_change["id"] == BLOCKER_ID and vacated_change["state"] == 1
            and blocked["seq"] < vacated_change["seq"] < resumed["seq"]
            and vacated_change in report["npc_events"]
            and report["resumed_server_motion"] == {
                "movement_id": resumed["movement_id"], "source": "assistant",
                "run_id": report["run_id"], "actor_id": player_id, "map_id": MAP,
            }
        ),
        "transport_no_gap_and_no_manual_motion": (
            report["transport_gap"] is False
            and all(event["id"] == player_id for event in events)
            and len(movement(events, player_id, "motion_plan")) >= 2
            and initial in events and blocked in events and resumed in events
            and not any(event.get("reason") == "manual_override" for event in events)
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def run(browser: GameBrowser, args, report: dict) -> None:
    account = "ao" + uuid.uuid4().hex[:12]
    browser.pw("open", args.url)
    report["opened"] = True
    name = RESOURCES.create_character(browser, account)
    report["account"] = account
    report["player_id"] = "entity/player/" + name
    first = browser.ev(R)
    assert first["map_name"] == MAP and first["player"]["sprite_drawn"] is True
    report["render_gates"] = [render_gate(first)]
    start = [round(value) for value in first["player"]["confirmed"]]
    report["start"] = start
    RESOURCES.clock(browser, args.backend_url, "pause")
    report["paused"] = True
    geometry = select_geometry(start, first["entities"], args.backend_url)
    report["geometry"] = geometry
    report["config"] = configure_gather_only(browser)
    control(args.backend_url, "resources/showcase", map=MAP,
            x=geometry["target"][0], y=geometry["target"][1],
            mode="gather", index=0, at_origin="true", full="false")
    report["fixture_arranged"] = True
    report["herb"] = actor(browser, HERB_ID, geometry["target"])
    browser.ready()
    report["render_gates"].append(render_gate(browser.ev(R)))
    cursor = history(browser, 0)["latest"]
    events: list[dict] = []
    report["movement_events"] = events
    report["npc_events"] = []
    RESOURCES.start(browser)
    report["assistant_started"] = True
    report["run_id"] = browser.ev(S + ".run_id")
    assert type(report["run_id"]) is int and report["run_id"] > 0
    for _ in range(30):
        RESOURCES.clock(browser, args.backend_url, "advance", 100)
        time.sleep(0.04)
        batch = history(browser, cursor)
        cursor = batch["latest"]
        events.extend(event for event in batch["events"]
                      if event.get("id") == report["player_id"]
                      and event.get("event") in ("motion_plan", "motion_stopped"))
        plans = movement(events, report["player_id"], "motion_plan")
        if plans:
            report["initial_plan"] = plans[0]
            break
    else:
        raise AssertionError("Assistant never published an initial resource motion plan")
    initial = report["initial_plan"]
    assert initial["waypoint_count"] >= 4 and initial["mounted"] is False, initial
    browser.wait(R + ".player.server_motion?.movement_id===" + str(initial["movement_id"]))
    report["initial_server_motion"] = browser.ev(R + ".player.server_motion")
    assert initial["endpoint"] != geometry["blocker"]
    assert cell(browser.ev(R + ".player.confirmed")) != cell(geometry["blocker"])
    report["target_before_block"] = browser.ev(S + ".target_entity_id")
    assert report["target_before_block"] == HERB_ID
    browser.pw("screenshot", "--filename", str(args.out / "before-blocker.png"))

    control(args.backend_url, "combat/showcase", map=MAP, name=BLOCKER,
            x=geometry["blocker"][0] + 392, y=geometry["blocker"][1],
            count=1, reset="true")
    report["blocker"] = actor(browser, BLOCKER_ID, geometry["blocker"])
    browser.ready(expect_enemy=True)
    report["render_gates"].append(render_gate(browser.ev(R)))
    browser.pw("screenshot", "--filename", str(args.out / "blocker-standing.png"))

    for _ in range(100):
        RESOURCES.clock(browser, args.backend_url, "advance", 100)
        time.sleep(0.04)
        batch = history(browser, cursor)
        cursor = batch["latest"]
        events.extend(event for event in batch["events"]
                      if event.get("id") == report["player_id"]
                      and event.get("event") in ("motion_plan", "motion_stopped"))
        stopped = [event for event in movement(events, report["player_id"], "motion_stopped")
                   if event["movement_id"] == initial["movement_id"]]
        if stopped:
            report["blocked_stop"] = stopped[0]
            break
    else:
        raise AssertionError("live standing NPC never stopped the original route")
    assert report["blocked_stop"]["reason"] == "blocked", report["blocked_stop"]
    assert cell(report["blocked_stop"]["position"]) != cell(geometry["blocker"])
    report["blocked_render"] = browser.ev(R)
    browser.pw("screenshot", "--filename", str(args.out / "source-run-blocked.png"))

    control(args.backend_url, "combat/relocate", map=MAP, name=BLOCKER, index=0,
            x=geometry["vacate"][0], y=geometry["vacate"][1])
    report["vacated_blocker"] = actor(browser, BLOCKER_ID, geometry["vacate"])
    browser.wait("JSON.parse(window.xlqy_transport_history(" + str(cursor)
                 + ")).events.some(e=>e.event==='npc_changed'&&e.id==="
                 + json.dumps(BLOCKER_ID, ensure_ascii=False) + ")")
    batch = history(browser, cursor)
    cursor = batch["latest"]
    report["npc_events"].extend(event for event in batch["events"]
                                if event.get("id") == BLOCKER_ID
                                and event.get("event") == "npc_changed")
    assert len(report["npc_events"]) == 1, report["npc_events"]
    report["vacated_npc_change"] = report["npc_events"][0]
    events.extend(event for event in batch["events"]
                  if event.get("id") == report["player_id"]
                  and event.get("event") in ("motion_plan", "motion_stopped"))
    browser.ready(expect_enemy=True)
    report["render_gates"].append(render_gate(browser.ev(R)))
    for _ in range(45):
        RESOURCES.clock(browser, args.backend_url, "advance", 100)
        time.sleep(0.04)
        batch = history(browser, cursor)
        cursor = batch["latest"]
        events.extend(event for event in batch["events"]
                      if event.get("id") == report["player_id"]
                      and event.get("event") in ("motion_plan", "motion_stopped"))
        plans = [event for event in movement(events, report["player_id"], "motion_plan")
                 if event["movement_id"] > initial["movement_id"]
                 and event["seq"] > report["blocked_stop"]["seq"]]
        if plans:
            report["resumed_plan"] = plans[0]
            break
    else:
        raise AssertionError("vacating the cell did not yield a fresh resource route")
    report["run_id_after"] = browser.ev(S + ".run_id")
    report["target_after_vacate"] = browser.ev(S + ".target_entity_id")
    browser.wait(R + ".player.server_motion?.movement_id==="
                 + str(report["resumed_plan"]["movement_id"]))
    report["resumed_server_motion"] = browser.ev(R + ".player.server_motion")
    report["transport_gap"] = False
    report["render_gates"].append(render_gate(browser.ev(R)))
    browser.pw("screenshot", "--filename", str(args.out / "rerouted-after-vacate.png"))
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
    server = validate_isolated_backend(
        args.url, args.backend_url, args.expected_route, args.server_pid,
        args.server_binary, args.expected_server_sha256, args.storage_namespace,
    )
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    browser = GameBrowser(args.work_dir)
    report: dict = {"status": "running", "browser_e2e": False,
                    "scope": "assistant-source-visible-live-npc-occupancy",
                    "source": source, "server": server}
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
                control(args.backend_url, "map/restore", map=MAP)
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
        (args.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        print(json.dumps({"status": report["status"],
                          "report": str(args.out / "report.json")}, ensure_ascii=False), flush=True)
    if report["status"] != "passed":
        raise RuntimeError("assistant live occupancy proof or cleanup failed")


if __name__ == "__main__":
    main()
