"""What the browser scripts about assistant movement share.

Isolated-server checks, the source path request, the paused natural clock and
a pair of nearby players. It runs nothing on import.
"""

from __future__ import annotations

import hashlib
import importlib.util
import ipaddress
import json
import re
import shlex
import struct
import subprocess
import time
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser


def load(filename: str):
    """Import a sibling script; their names are no Python names."""
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


ROOT = Path(__file__).resolve().parents[2]
HOST = "dev.example.com"
MAP = "杭州城"
R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"


CITY = load("assistant-roaming-city-pwright.py")


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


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


def checked_server(args) -> dict:
    identity = validate_isolated_backend(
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


def scheduler_phase(backend: str, runner_name: str = "") -> dict:
    """Read natural-loop acknowledgements; this endpoint cannot advance time."""
    suffix = "?" + urlencode({"runner": runner_name}) if runner_name else ""
    url = backend.rstrip("/") + "/debug/simulation/phase" + suffix
    deadline = time.monotonic() + 10
    while True:
        try:
            with urlopen(Request(url, method="GET"), timeout=10) as response:
                assert response.status == 204 and response.read() == b""
                prefix = "x-xlqy-debug-phase-"
                result = {
                    name.replace("-", "_"): int(response.headers[prefix + name])
                    for name in ("sim-ms", "paused", "world-frame-count",
                                 "natural-ai-pass-count", "next-ai-due-ms",
                                 "world-next-frame-due-ms")
                }
                for name in ("mainloop-initialized", "mainloop-last-ms",
                             "mainloop-counter", "mainloop-next-due-ms",
                             "last-assistant-poll-ms", "next-assistant-poll-due-ms"):
                    value = response.headers.get(prefix + name)
                    if value is not None:
                        result[name.replace("-", "_")] = int(value)
                assert result["paused"] == 1, "phase fixture must never resume its clock"
                return result
        except HTTPError as error:
            if error.code != 409 or time.monotonic() >= deadline:
                raise
            time.sleep(0.025)  # Await initial world/session acknowledgement only.


def advance_natural_frames(backend: str, frames: int, runner_name: str = "",
                           browsers: tuple[GameBrowser, ...] = ()) -> dict:
    """Advance the real 25-frame loop without overdue world/session work.

    Browsers remain paused while HTTP acknowledges each 40 ms source frame.
    At the checkpoint they consume exactly the same accumulated delta; CDP
    latency can therefore neither alter server phase nor add browser wall time.
    """
    assert frames > 0
    before = scheduler_phase(backend, runner_name)
    current = before
    for _ in range(frames):
        target = current["sim_ms"] + 40
        expected_frame = current["world_frame_count"] + 1
        with urlopen(Request(backend.rstrip("/") + "/debug/simulation/advance/40",
                             method="POST"), timeout=30) as response:
            assert response.status == 204 and response.read() == b""
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            current = scheduler_phase(backend, runner_name)
            assert current["sim_ms"] == target, "unexpected external clock mutation"
            if (current["world_frame_count"] == expected_frame
                    and current["world_next_frame_due_ms"] > target
                    and (not runner_name or current.get(
                        "next_assistant_poll_due_ms", 0) > target)):
                break
            assert current["world_frame_count"] <= expected_frame, "duplicate source frame"
            time.sleep(0.01)
        else:
            raise AssertionError(f"natural scheduler did not acknowledge frame: {current}")
    for browser in browsers:
        browser.activate()
        seconds = browser.ev(R + ".timeline.seconds")
        assert browser.ev(R + ".timeline.paused") is True
        browser.ev(f"window.xlqy_time('advance',{frames * 40});true")
        browser.wait(f"Math.abs({R}.timeline.seconds-{seconds + frames * 0.04})<0.0005"
                     + f"&&{R}.timeline.paused===true")
    if browsers:
        browsers[0].activate()
    return {"before": before, "after": current, "frames": frames,
            "server_delta_ms": current["sim_ms"] - before["sim_ms"],
            "browser_delta_ms": frames * 40 if browsers else 0}


def checked_fixture(declaration: Path, provenance: Path, namespace: str) -> dict:
    world = json.loads(declaration.read_text(encoding="utf-8"))
    seeded = json.loads(provenance.read_text(encoding="utf-8"))
    assert world["format"] == "xlqy-test-world"
    assert world["id"] == seeded["world_id"] == "assistant/peer-motion-replication"
    assert seeded["declaration_sha256"] == sha256(declaration)
    assert seeded["storage_namespace"] == namespace
    assert seeded["random_seed"] == world["random_seed"] == 0
    assert seeded["clock"] == world["clock"] == {
        "kind": "controlled", "unix_ms": 1787788800000,
    }
    accounts = world["accounts"]
    assert len(accounts) == seeded["resolved"]["character_count"] == 2
    assert len(seeded["initial_player_revisions"]) == 2
    players = {}
    for role, account in zip(("owner", "peer"), accounts, strict=True):
        assert account["password"] == {"kind": "test-default"}
        assert len(account["characters"]) == 1
        character = account["characters"][0]
        assert character["archetype"] == "fresh-character"
        assert character["profession"] == "taoist" and character["gender"] == "female"
        assert character["location"]["map"] == CITY.MAP_NAME
        players[role] = {
            "account": account["id"], "name": character["name"],
            "point": [character["location"]["x"], character["location"]["y"]],
        }
    assert players["owner"]["account"] != players["peer"]["account"]
    assert players["owner"]["name"] != players["peer"]["name"]
    assert sum(abs(a - b) for a, b in zip(
        players["owner"]["point"], players["peer"]["point"], strict=True)) == 64
    grid = source_map()
    assert all(passable(grid, player["point"]) for player in players.values())
    return {"declaration_sha256": seeded["declaration_sha256"],
            "provenance_sha256": sha256(provenance),
            "namespace": namespace, "players": players,
            "both_source_cells_passable": True,
            "obstacle_sha256": hashlib.sha256(grid["raw"]).hexdigest()}


def history(browser: GameBrowser, cursor: int) -> dict:
    batch = browser.ev(f"JSON.parse(window.xlqy_transport_history({cursor}))")
    assert batch["schema_version"] == 1 and batch["gap"] is False
    assert batch["latest"] >= cursor
    return batch


def clock_pair(owner: GameBrowser, peer: GameBrowser, backend: str,
               command: str, milliseconds: int = 0) -> None:
    """Advance the one authoritative simulation and both presentation clocks."""
    assert command in ("pause", "advance", "resume")
    before = {}
    for label, browser in (("owner", owner), ("peer", peer)):
        select(browser)
        browser.ev("window.xlqy_time('advance',0);true")
        before[label] = browser.ev(R + ".timeline.seconds")
    suffix = f"/{command}" + (f"/{milliseconds}" if command == "advance" else "")
    with urlopen(Request(backend.rstrip("/") + "/debug/simulation" + suffix,
                         method="POST"), timeout=30) as response:
        assert response.status == 204 and not response.read()
    for label, browser in (("owner", owner), ("peer", peer)):
        select(browser)
        browser.ev("window.xlqy_time(" + json.dumps(command) + ","
                   + str(milliseconds) + ");true")
        if command == "advance":
            expected = before[label] + milliseconds / 1000
            browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")
        else:
            browser.wait(R + ".timeline.paused==="
                         + str(command == "pause").lower())


def actor_view(browser: GameBrowser, actor_id: str) -> dict:
    view = browser.ev(R)
    actor = next((row for row in view["entities"] if row["id"] == actor_id), None)
    return {
        "map_name": view["map_name"],
        "map_ready": view["map"]["ready"],
        "background_ready": view["map"]["background"]["ready"],
        "background_failed": view["map"]["background"]["failed"],
        "texture_failed": view["map"]["textures"]["failed"],
        "local_player_drawn": view["player"]["sprite_drawn"],
        "local_player_frame_url": view["player"]["frame_url"],
        "remote_player_sprites_visible": view["system_effects"]["remote_player_sprites_visible"],
        "remote_sprite_key_visible": f"actor.{actor_id}.sprite" in view["world_visual_keys"],
        "remote": actor,
    }


def peer_sprite_gate(view: dict, actor_id: str) -> bool:
    remote = view.get("remote") or {}
    intent = remote.get("render_intent") or {}
    screen_x, screen_y = remote.get("screen_x"), remote.get("screen_y")
    return (
        view["map_name"] == CITY.MAP_NAME
        and view["map_ready"] is True and view["background_ready"] is True
        and view["background_failed"] == view["texture_failed"] == 0
        and view["local_player_drawn"] is True
        and bool(view["local_player_frame_url"])
        and view["remote_player_sprites_visible"] >= 1
        and view["remote_sprite_key_visible"] is True
        and remote.get("id") == actor_id and remote.get("kind") == "player"
        and remote.get("has_sprite") is True
        and remote.get("rendered_as") == "sprite"
        and bool(remote.get("frame_url")) and bool(remote.get("texture_url"))
        and intent.get("requested_url") and intent.get("state") in (1, 2)
        and isinstance(screen_x, (int, float)) and abs(screen_x) <= 400
        and isinstance(screen_y, (int, float)) and abs(screen_y) <= 300
    )


def select(browser: GameBrowser) -> None:
    browser.activate()


def login_seeded(browser: GameBrowser, url: str, account: str, name: str) -> dict:
    browser.pw("open", url)
    browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
    websocket = browser.websocket_preflight()
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "play")):
        browser.click("session.login." + field)
        for character in value:
            browser.pw("press", character)
    browser.click("session.login.submit")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.enter")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    observed = browser.ev(R + ".player.name")
    assert observed == name, (observed, name)
    return websocket
