"""Real Chrome proof that a late source Assistant callback grants one skill-slot credit.

Run only against a fresh isolated --debug-simulation server after the caller
has reserved the dedicated Chrome CDP profile. No browser is opened on import.
"""

from __future__ import annotations

import os
import argparse
import hashlib
import importlib.util
import ipaddress
import json
import math
import re
import shlex
import subprocess
import time
import uuid
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# The original C++ client source is not part of this repository; point
# XLQY_ORIGINAL_SOURCE at a local checkout to run the source gates.
ORIGINAL_SOURCE_ROOT = Path(
    os.environ.get("XLQY_ORIGINAL_SOURCE", "/path/to/original-source")
)


ROOT = Path(__file__).resolve().parents[2]
SOURCE = ORIGINAL_SOURCE_ROOT / "GameClient/Src/Assistant.cpp"
SOURCE_SHA256 = "5624959b24b3c3356a173c1668b4fa8db0fceae58b5150f779278e7cd10502c5"
R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"
S = R + ".assistant_status_ui"
MAP = "杭州城"
STAGE = (7_200, 5_488)
TARGET_NAME = "八卦极冰阵"
TARGET_ID = f"entity/npc-spawn/debug-combat-showcase/{TARGET_NAME}/000"
SKILL_ID = "道家/符术/001"
INTERVAL_MS = 3_000
STAGES = ("first", "late_5000", "next_1000", "third_callback")
SOURCE_LINES = {
    "living_running_skill_credit": "Assistant.cpp:423-448",
    "unready_skill_chases_target": "Assistant.cpp:578-593",
    "due_attack_slot_consumed": "Assistant.cpp:1285-1304",
    "same_cell_path_rejected": "blade2/src/KmMapPath.cpp:43-50,78-80",
    "run_only_after_path_found": "blade2/src/KmNpc.cpp:255-274",
    "first_projectile_sweep": "blade2/src/KmMagic.cpp:329-355,611-637",
}


def sibling(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.removesuffix(".py").replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


RESOURCES = sibling("assistant-resources-pwright.py")
PROFESSION = sibling("assistant-profession-combat-pwright.py")


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def save(path: Path, report: dict) -> None:
    path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def validate_source_fixture() -> dict:
    """Prove the named target and exact walk endpoint exist in source inputs."""
    monster_path = ROOT / "data/monsters/templates.json"
    monsters = json.loads(monster_path.read_text(encoding="utf-8"))
    matches = [row for row in monsters if row["template_id"] ==
               f"npc-template/npc-list/{TARGET_NAME}"]
    assert len(matches) == 1
    monster = matches[0]
    assert monster["name"] == TARGET_NAME and monster["entity_kind"] == "Enemy"
    assert monster["npc_list_backed"] is True and monster["life_max"] == 999_999
    assert monster["chr_file"] == "/Char/任务/关卡/八卦极冰阵.chr"
    skill_path = ROOT / "data/skills/道家/道家_符术_001.json"
    skill = json.loads(skill_path.read_text(encoding="utf-8"))
    assert skill["id"] == SKILL_ID and skill["move_code"] == 10
    assert skill["levels"][0]["timing"]["projectile_speed"] == 16
    assert skill["levels"][0]["timing"]["aoe_range"] == 16
    catalogue = json.loads((ROOT / "data/maps/obstacles/catalogue.json").read_text(encoding="utf-8"))
    maps = [row for row in catalogue["maps"] if row["name"] == MAP]
    assert len(maps) == 1
    map_row = maps[0]
    assert map_row["client_server_match"] is True
    assert (map_row["cell_width"], map_row["cell_height"]) == (64, 32)
    obstacle = ROOT / "data/maps" / map_row["file"]
    data = obstacle.read_bytes()
    assert len(data) == map_row["cols"] * map_row["rows"] * 2
    col, row = STAGE[0] // 64, STAGE[1] // 32
    assert 0 <= col < map_row["cols"] and 0 <= row < map_row["rows"]
    offset = 2 * (row * map_row["cols"] + col)
    cell = int.from_bytes(data[offset:offset + 2], "little")
    assert cell == 0, f"walk endpoint is not source-passable: {cell}"
    return {
        "template_id": monster["template_id"], "chr_file": monster["chr_file"],
        "life_max": monster["life_max"], "monster_catalogue_sha256": digest(monster_path),
        "skill_catalogue_sha256": digest(skill_path),
        "projectile_first_sweep_start": 2 * 16,
        "projectile_aoe_half_width": 16,
        "same_cell_offset_east": [17, 27],
        "stage": STAGE, "stage_cell": [col, row], "stage_cell_value": cell,
        "obstacle_file": str(obstacle.relative_to(ROOT)),
        "obstacle_cols": map_row["cols"], "obstacle_rows": map_row["rows"],
        "obstacle_sha256": hashlib.sha256(data).hexdigest(),
    }


def validate_isolated_backend(page_url: str, backend_url: str, pid: int, binary: Path,
                              expected_sha256: str) -> dict:
    """Refuse public/ambiguous listeners before changing world state or opening Chrome."""
    page, backend = urlsplit(page_url), urlsplit(backend_url)
    query = parse_qs(page.query)
    origin = f"{backend.scheme}://{backend.netloc}"
    hostname = "dev.example.com"
    assert page.scheme == backend.scheme == "http"
    assert page.hostname == backend.hostname == hostname
    assert page.port is not None and backend.port is not None
    assert page.port != backend.port and backend.port not in (14_623, 14_823)
    assert backend.path in ("", "/") and not backend.query
    assert query.get("server-port") == [str(backend.port)]
    assert query.get("asset-base") == [os.environ.get("XLQY_STATIC_ASSET_BASE", origin).rstrip("/")]
    assert query.get("debug-simulation") == ["1"]
    assert "ws-url" not in query and "server-hostname" not in query
    assert pid > 1 and binary.is_file() and SOURCE.is_file()
    assert digest(SOURCE) == SOURCE_SHA256, "original Assistant.cpp changed"
    assert re.fullmatch(r"[0-9a-f]{64}", expected_sha256)
    assert digest(binary) == expected_sha256, "on-disk server binary is not the requested build"
    command = subprocess.run(
        ["ps", "-p", str(pid), "-o", "command="],
        check=True, capture_output=True, text=True,
    ).stdout.strip()
    tokens = shlex.split(command)
    cwd_rows = subprocess.run(
        ["lsof", "-a", "-p", str(pid), "-d", "cwd", "-Fn"],
        check=True, capture_output=True, text=True,
    ).stdout.splitlines()
    cwd = [row[1:] for row in cwd_rows if row.startswith("n")]
    assert len(cwd) == 1 and Path(cwd[0]).is_dir()
    assert (Path(cwd[0]) / tokens[0]).resolve() == binary.resolve()
    assert "--debug-simulation" in tokens and "--ws-plain-bind" in tokens
    bind = tokens[tokens.index("--ws-plain-bind") + 1]
    bound_ip, separator, bound_port = bind.rpartition(":")
    assert separator and int(bound_port) == backend.port
    assert ipaddress.ip_address(bound_ip) in ipaddress.ip_network("100.64.0.0/10")
    listeners = subprocess.run(
        ["lsof", "-nP", "-t", f"-iTCP:{backend.port}", "-sTCP:LISTEN"],
        check=True, capture_output=True, text=True,
    ).stdout.splitlines()
    assert listeners == [str(pid)], f"backend listener mismatch: {listeners}"
    return {
        "server_pid": pid, "server_command_verified": True,
        "server_binary_sha256": expected_sha256, "source_sha256": digest(SOURCE),
        "backend_origin": origin,
    }


def control(backend: str, route: str, **query: object) -> None:
    url = backend.rstrip("/") + "/debug/simulation/" + route
    if query:
        url += "?" + urlencode(query)
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        body = response.read()
        assert response.status == 204 and not body, (route, response.status, body)


def source_distance(player: list[int], target: list[int]) -> int:
    return math.isqrt((player[0] - target[0]) ** 2 + 4 * (player[1] - target[1]) ** 2)


def source_collision(point: list[int], obstacle: bytes, cols: int, rows: int) -> int:
    x, y = (round(value) for value in point)
    col, row = x // 64, y // 32
    assert 0 <= col < cols and 0 <= row < rows
    offset = 2 * (row * cols + col)
    return int.from_bytes(obstacle[offset:offset + 2], "little")


def source_segment_clear(a: list[int], b: list[int], obstacle: bytes,
                         cols: int, rows: int) -> bool:
    """Check every 16-source-unit point between adjacent confirmed samples."""
    steps = max(1, math.ceil(max(abs(a[0] - b[0]), abs(a[1] - b[1])) / 16))
    return all(source_collision(
        [a[0] + (b[0] - a[0]) * index / steps,
         a[1] + (b[1] - a[1]) * index / steps],
        obstacle, cols, rows,
    ) == 0 for index in range(steps + 1))


def walk_to_stage(browser: GameBrowser, report: dict) -> list[int]:
    """Allow a real long source route without weakening its exact arrival gate."""
    browser.ev(f"window.xlqy_cmd('walk {STAGE[0]} {STAGE[1]}');true")
    started = time.monotonic()
    next_record = started
    next_print = started + 30
    report["walk_samples"] = []
    while time.monotonic() - started < 360:
        observation = browser.ev("(()=>{const p=" + R + ".player;return {"
                                 "confirmed:p.confirmed,moving:p.moving,"
                                 "route_destination:p.route_destination,"
                                 "waypoints_remaining:p.waypoints_remaining,"
                                 "last_navigation_request:p.last_navigation_request,"
                                 "sprite_drawn:p.sprite_drawn};})()")
        now = time.monotonic()
        if now >= next_record:
            report["walk_samples"].append(observation)
            next_record = now + 5
        if now >= next_print:
            print(json.dumps({"stage": "ordinary_walk", "elapsed_s": round(now - started),
                              "confirmed": observation["confirmed"],
                              "waypoints": observation["waypoints_remaining"]}), flush=True)
            next_print = now + 30
        if (not observation["moving"] and observation["route_destination"] is None
                and all(abs(actual - goal) <= 1 for actual, goal in zip(
                    observation["confirmed"], STAGE))):
            assert observation["last_navigation_request"] == list(STAGE)
            assert observation["sprite_drawn"] is True
            report["walk_arrival"] = observation
            return observation["confirmed"]
        time.sleep(0.5)
    raise TimeoutError(f"ordinary walk did not reach exact source cell after 360s: {observation}")


def position_for_same_cell_skill_hit(browser: GameBrowser, report: dict,
                                     centre: list[int]) -> list[int]:
    """Interrupt an ordinary Run inside one source cell; never debug-teleport."""
    # Source pathing rejects a zero-cell DoRun, but this skill's first flight
    # sweep starts 32 units ahead with 16-unit half-width. The actor must be
    # 17..27 units east of a centred enemy to avoid the point-blank blind spot.
    assert centre == list(STAGE)
    interrupted = browser.ev(
        "new Promise((resolve,reject)=>{"
        "const deadline=performance.now()+12000;"
        f"const centreX={centre[0]},centreY={centre[1]};"
        f"window.xlqy_cmd('walk {centre[0] + 64} {centre[1]}');"
        "function sample(){const p=JSON.parse(window.xlqy_render()).player;"
        "const x=p.predicted[0],y=p.predicted[1],dx=x-centreX;"
        "if(dx>=18&&dx<=27&&Math.abs(y-centreY)<=2){"
        "window.xlqy_cmd('walk '+Math.round(x)+' '+Math.round(y));"
        "resolve({interrupted_at:[x,y],requested:[Math.round(x),Math.round(y)]});return;}"
        "if(performance.now()>deadline||dx>27){"
        "reject(Error('ordinary Run missed same-cell offset: '+JSON.stringify(p)));return;}"
        "requestAnimationFrame(sample);}requestAnimationFrame(sample);})"
    )
    browser.pw(
        "wait-until",
        "(()=>{const p=" + R + ".player,c=p.confirmed;return !p.moving&&!p.path_waiting"
        "&&p.server_motion===null&&p.route_destination===null"
        f"&&c[0]>={centre[0] + 17}&&c[0]<={centre[0] + 27}"
        f"&&Math.abs(c[1]-{centre[1]})<=2;}})()",
        "--timeout", "12000",
    )
    player = browser.ev(R + ".player")
    point = [round(value) for value in player["confirmed"]]
    assert player["moving"] is False and player["route_destination"] is None
    assert 17 <= point[0] - centre[0] <= 27 and abs(point[1] - centre[1]) <= 2
    assert point[0] // 64 == centre[0] // 64
    assert point[1] // 32 == centre[1] // 32
    assert 17 <= source_distance(point, centre) <= 27
    report["combat_arrival"] = {"confirmed": point, "moving": False,
                                "route_destination": None,
                                "ordinary_run_interrupt": interrupted}
    return point


def validate_config(config: dict, hud: dict) -> dict:
    """Read the server-confirmed settings, not merely the visible draft."""
    activities = config["saved_activities"]
    combat = [activity for activity in activities if activity["kind"] == "combat"]
    assert len(combat) == 1 and combat[0]["enabled"] is True
    assert combat[0]["name_filter_enabled"] is True
    assert combat[0]["include_exact_names"] == [TARGET_NAME]
    assert all(not row["enabled"] for row in activities if row["kind"] != "combat")
    attack = config["saved_attack_skills"]
    assert attack and attack[0]["quick_slot"] == 0
    assert attack[0]["disabled"] is False and attack[0]["min_interval_ms"] == INTERVAL_MS
    assert hud["quick_skill_ids"][0] == SKILL_ID
    assert all(hud["quick_skill_ids"][slot["quick_slot"]] == ""
               for slot in attack[1:] if not slot["disabled"])
    return {
        "server_revision": config["server_revision"],
        "combat_filter": combat[0]["include_exact_names"],
        "attack_slot_0": attack[0], "f1": hud["quick_skill_ids"][0],
    }


class ActionRecorder:
    def __init__(self, browser: GameBrowser):
        self.browser = browser
        self.cursor = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
        self.events: list[dict] = []
        self.released: set[str] = set()

    def drain(self) -> None:
        history = self.browser.ev(f"JSON.parse(window.xlqy_action_history({self.cursor}))")
        assert history["gap"] is False, "action-history ring rolled over"
        assert history["latest"] >= self.cursor
        self.cursor = history["latest"]
        self.events.extend(history["events"])
        view = self.browser.ev(R)
        self.released.update(
            str(event["cast_id"])
            for event in view["skill_presentation_events"]
            if event["kind"] == "released" and event["skill_id"] == SKILL_ID
        )

    def accepted(self, player_id: str) -> list[dict]:
        return [event for event in self.events if event["actor_id"] == player_id
                and event["target_id"] == TARGET_ID and event["skill_id"] == SKILL_ID
                and event["kind_code"] == 2 and event["result_code"] == 1]

    def resolved(self, player_id: str) -> list[dict]:
        return [event for event in self.events if event["actor_id"] == player_id
                and event["target_id"] == TARGET_ID and event["skill_id"] == SKILL_ID
                and event["kind_code"] == 2 and event["result_code"] in (3, 4, 5)]


def refresh_running_ms(browser: GameBrowser, expected: int | None = None) -> int:
    """A server statistics refresh is a no-clock barrier for each admitted callback."""
    for _ in range(12):
        RESOURCES.window(browser, "Assistant", "hud.assistant-toggle")
        browser.click("assistant.tab.助手统计")
        before = browser.ev(S + ".statistics.sequence")
        browser.click("assistant.statistics.refresh")
        browser.wait(S + f".statistics.sequence>{before}")
        running_ms = browser.ev(S + ".statistics.running_ms")
        RESOURCES.window(browser, "Assistant", "assistant.close", False)
        assert type(running_ms) is int and running_ms >= 0
        if expected is None or running_ms == expected:
            return running_ms
        if running_ms > expected:
            raise AssertionError(f"late callback counted more than once: {running_ms} > {expected}")
        time.sleep(0.05)
    raise AssertionError(f"server never reported exactly {expected} running ms")


def wait_stationary_without_clock_step(browser: GameBrowser) -> None:
    """Wait for source fallback movement; only a separate control() admits ticks."""
    browser.wait(R + ".player.moving===false&&" + R + ".player.route_destination===null")


def sample(browser: GameBrowser, recorder: ActionRecorder, player_id: str,
           run_id: int, label: str, running_ms: int, obstacle: bytes,
           cols: int, rows: int, previous_point: list[int]) -> dict:
    # AutoAttack's source fallback may transiently start DoRun when a skill is
    # unready. The clock stays paused here: wait for the resulting move to
    # settle without admitting another MainLoop callback, then sample the
    # still actor. A permanently moving actor fails the bounded wait.
    wait_stationary_without_clock_step(browser)
    browser.ready(expect_enemy=True)
    recorder.drain()
    view = browser.ev(R)
    entities = view["entities"]
    target = next((row for row in entities if row["id"] == TARGET_ID), None)
    assert target is not None, "source target missing"
    status = view["assistant_status_ui"]
    player = view["player"]
    background, textures, actors = view["map"]["background"], view["map"]["textures"], view["actor_sprites"]
    result = {
        "label": label, "running_ms": running_ms,
        "run_id": status["run_id"], "assistant_running": status["running"],
        "assistant_target_id": status["target_entity_id"],
        "map_name": view["map_name"], "map_ready": view["map"]["ready"],
        "background": background, "textures": textures,
        "actor_sprites": actors, "actor_count": view["actor_count"],
        "unrendered_ids": [row["id"] for row in entities
                           if not row["has_sprite"] or row["rendered_as"] != "sprite"],
        "player": {"id": player_id, "point": player["confirmed"],
                   "sprite_drawn": player["sprite_drawn"], "life": player["life"],
                   "moving": player["moving"], "route_destination": player["route_destination"]},
        "target": {"id": target["id"], "name": target["name"],
                   "kind": target["kind"], "hp_max": target["hp_max"],
                   "point": [target["world_x"], target["world_y"]],
                   "life": target["hp"], "rendered_as": target["rendered_as"],
                   "has_sprite": target["has_sprite"], "frame_url": target["frame_url"]},
        "clock_paused": view["timeline"]["paused"],
        "source_passability": {
            "player_cell_value": source_collision(player["confirmed"], obstacle, cols, rows),
            "target_cell_value": source_collision(
                [target["world_x"], target["world_y"]], obstacle, cols, rows),
            "segment_from_previous_clear": source_segment_clear(
                previous_point, player["confirmed"], obstacle, cols, rows),
            "previous_confirmed": previous_point,
        },
        "accepted_seqs": [event["seq"] for event in recorder.accepted(player_id)],
        "resolved_seqs": [event["seq"] for event in recorder.resolved(player_id)],
        "released_cast_ids": sorted(recorder.released),
    }
    assert result["run_id"] == run_id
    return result


def assess(report: dict) -> dict[str, bool]:
    """Reject a false green if timing, authority, target, or rendering is absent."""
    stages = report["stages"]
    assert list(stages) == list(STAGES), "missing or reordered callback stage"
    first, late, next_one, third = (stages[name] for name in STAGES)
    rows = [first, late, next_one, third]
    player_id = report["player_id"]
    all_actions = report["actions"]
    assert len({event["seq"] for event in all_actions}) == len(all_actions), "duplicate action seq"
    player_offense = [event for event in all_actions
                      if event["actor_id"] == player_id and event["kind_code"] in (1, 2)]
    accepted = [event for event in player_offense if event["kind_code"] == 2
                and event["result_code"] == 1]
    resolved = [event for event in player_offense if event["kind_code"] == 2
                and event["result_code"] in (3, 4, 5)]
    checks = {
        "source_identity": report["source_sha256"] == SOURCE_SHA256,
        "original_fallback_provenance": report["original_source_lines"] == SOURCE_LINES,
        "source_fixture_identity": (
            report["source_fixture"]["template_id"] ==
            f"npc-template/npc-list/{TARGET_NAME}"
            and report["source_fixture"]["life_max"] == 999_999
            and report["source_fixture"]["stage"] == STAGE
            and report["source_fixture"]["stage_cell_value"] == 0
            and report["source_fixture"]["projectile_first_sweep_start"] == 32
            and report["source_fixture"]["projectile_aoe_half_width"] == 16
            and report["source_fixture"]["same_cell_offset_east"] == [17, 27]),
        "isolated_server_attested": (
            report["server_pid"] > 1 and report["server_command_verified"] is True
            and re.fullmatch(r"[0-9a-f]{64}", report["server_binary_sha256"]) is not None
            and report["backend_origin"].startswith(
                "http://dev.example.com:")),
        "saved_three_second_first_attack_slot": (
            report["config"]["attack_slot_0"]["min_interval_ms"] == INTERVAL_MS
            and report["config"]["f1"] == SKILL_ID
            and report["config"]["combat_filter"] == [TARGET_NAME]),
        "one_admitted_callback_per_advance": [row["running_ms"] - first["running_ms"]
                                               for row in rows] == [0, 1_000, 2_000, 3_000],
        "authoritative_cast_on_third_callback_only": (
            [len(row["accepted_seqs"]) for row in rows] == [1, 1, 1, 2]
            and len(accepted) == 2 and len(resolved) >= 1
            and first["accepted_seqs"] == late["accepted_seqs"] == next_one["accepted_seqs"]
            and third["accepted_seqs"][0] == first["accepted_seqs"][0]
            and third["accepted_seqs"][1] > first["accepted_seqs"][0]
            and len(late["resolved_seqs"]) >= 1
            and len(late["released_cast_ids"]) >= 1),
        "only_selected_skill_and_target": (
            len(player_offense) == len(accepted) + len(resolved)
            and all(event["skill_id"] == SKILL_ID and event["target_id"] == TARGET_ID
                    and event["kind_code"] == 2 for event in player_offense)),
        "same_source_cell_projectile_geometry": (
            report["combat_arrival"]["moving"] is False
            and report["combat_arrival"]["route_destination"] is None
            and report["combat_arrival"]["confirmed"] == first["player"]["point"]
            and first["target"]["point"] == list(STAGE)
            and all(row["target"]["point"] == list(STAGE) for row in rows)
            and all(row["player"]["point"][0] // 64 == STAGE[0] // 64
                    and row["player"]["point"][1] // 32 == STAGE[1] // 32
                    and 17 <= row["player"]["point"][0] - STAGE[0] <= 27
                    and abs(row["player"]["point"][1] - STAGE[1]) <= 2
                    for row in rows)),
        "stable_living_rendered_scene": all(
            row["run_id"] == report["run_id"] and row["assistant_running"] is True
            and row["assistant_target_id"] == TARGET_ID
            and row["map_name"] == MAP and row["map_ready"] is True
            and row["background"]["ready"] is True and row["background"]["failed"] == 0
            and row["textures"]["loaded"] > 0
            and row["textures"]["loading"] == row["textures"]["not_loaded"]
            == row["textures"]["failed"] == 0
            and row["actor_sprites"]["loaded"] == row["actor_count"]
            and row["actor_sprites"]["loading"] == row["actor_sprites"]["not_loaded"]
            == row["actor_sprites"]["failed"] == 0
            and not row["unrendered_ids"] and row["player"]["sprite_drawn"] is True
            and row["player"]["life"] > 0 and row["player"]["moving"] is False
            and row["player"]["route_destination"] is None
            and row["target"]["id"] == TARGET_ID and row["target"]["name"] == TARGET_NAME
            and row["target"]["kind"] == "enemy" and row["target"]["hp_max"] == 999_999
            and row["target"]["life"] > 0
            and row["target"]["rendered_as"] == "sprite" and row["target"]["has_sprite"] is True
            and bool(row["target"]["frame_url"])
            and row["clock_paused"] is True
            and row["target"]["point"] == first["target"]["point"]
            and source_distance(row["player"]["point"], row["target"]["point"]) <= 128
            and row["source_passability"]["player_cell_value"] == 0
            and row["source_passability"]["target_cell_value"] == 0
            and row["source_passability"]["segment_from_previous_clear"] is True
            and row["source_passability"]["previous_confirmed"] == (
                report["combat_arrival"]["confirmed"] if index == 0
                else rows[index - 1]["player"]["point"])
            for index, row in enumerate(rows)),
    }
    assert all(checks.values()), checks
    return checks


def run(browser: GameBrowser, args, report: dict) -> None:
    browser.pw("open", args.url)
    report["opened"] = True
    account = "st" + uuid.uuid4().hex[:8]
    name = RESOURCES.create_character(browser, account)
    report["account"] = account
    report["character"] = name
    report["player_id"] = "entity/player/" + name
    browser.ready()
    browser.ev("window.xlqy_cmd(" + json.dumps(f"setupskill {SKILL_ID} 1", ensure_ascii=False) + ");true")
    browser.wait(R + ".hud.quick_skill_ids[0]===" + json.dumps(SKILL_ID, ensure_ascii=False))
    centre = walk_to_stage(browser, report)
    x, y = position_for_same_cell_skill_hit(browser, report, centre)
    assert browser.ev(R + ".map_name") == MAP
    # Showcase's first actor starts 392 source units left of origin.x, then
    # snaps to a source cell centre. Keep it at the original stage centre.
    control(args.backend_url, "combat/showcase", map=MAP, name=TARGET_NAME,
            x=STAGE[0] + 392, y=STAGE[1], count=1, reset="true")
    browser.wait("(()=>{const e=" + R + ".entities.find(e=>e.id==="
                 + json.dumps(TARGET_ID, ensure_ascii=False)
                 + ");return e?.hp>0&&e.has_sprite&&e.rendered_as==='sprite'&&Boolean(e.frame_url);})()")
    browser.ready(expect_enemy=True)
    target = browser.ev(R + ".entities.find(e=>e.id===" + json.dumps(TARGET_ID, ensure_ascii=False) + ")")
    assert [target["world_x"], target["world_y"]] == list(STAGE)
    assert 17 <= source_distance([round(x), round(y)], list(STAGE)) <= 27
    PROFESSION.configure_combat(browser)
    report["config"] = validate_config(browser.ev(C), browser.ev(R + ".hud"))
    RESOURCES.window(browser, "Assistant", "assistant.close", False)
    RESOURCES.clock(browser, args.backend_url, "pause")
    report["clock_paused"] = True
    fixture = report["source_fixture"]
    obstacle = (ROOT / fixture["obstacle_file"]).read_bytes()
    assert hashlib.sha256(obstacle).hexdigest() == fixture["obstacle_sha256"]
    cols, rows = fixture["obstacle_cols"], fixture["obstacle_rows"]
    previous_point = [round(x), round(y)]
    recorder = ActionRecorder(browser)
    RESOURCES.start(browser)
    run_id = browser.ev(S + ".run_id")
    assert type(run_id) is int and run_id > 0
    report["run_id"] = run_id
    # The first accepted command consumes the source slot. Do not continue
    # stepping until its hit; the 5s jump below must be its first new callback.
    for _ in range(100):
        RESOURCES.clock(browser, args.backend_url, "advance", 100)
        recorder.drain()
        if recorder.accepted(report["player_id"]):
            break
    else:
        raise AssertionError("Assistant did not issue its first authoritative skill")
    first_ms = refresh_running_ms(browser)
    report["stages"]["first"] = sample(browser, recorder, report["player_id"], run_id,
                                         "first", first_ms, obstacle, cols, rows, previous_point)
    previous_point = report["stages"]["first"]["player"]["point"]
    assert len(report["stages"]["first"]["accepted_seqs"]) == 1
    browser.pw("screenshot", "--filename", str(args.out / "first-skill.png"))

    for label, duration, delta in (("late_5000", 5_000, 1_000),
                                   ("next_1000", 1_000, 2_000),
                                   ("third_callback", 1_000, 3_000)):
        RESOURCES.clock(browser, args.backend_url, "advance", duration)
        counter = refresh_running_ms(browser, first_ms + delta)
        # The server clock is paused. A bounded transport drain may deliver
        # already-authoritative events, but cannot manufacture another tick.
        for _ in range(20):
            recorder.drain()
            if label == "late_5000" and recorder.resolved(report["player_id"]):
                break
            if label == "third_callback" and len(recorder.accepted(report["player_id"])) == 2:
                break
            if label == "next_1000":
                break
            time.sleep(0.05)
        report["stages"][label] = sample(browser, recorder, report["player_id"], run_id,
                                          label, counter, obstacle, cols, rows, previous_point)
        previous_point = report["stages"][label]["player"]["point"]
        browser.pw("screenshot", "--filename", str(args.out / f"{label}.png"))
    report["actions"] = recorder.events
    report["checks"] = assess(report)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True, help="full Tailscale browser URL with isolated backend query")
    parser.add_argument("--backend-url", required=True, help="isolated Tailscale server HTTP origin")
    parser.add_argument("--server-pid", required=True, type=int, help="PID owning the isolated backend port")
    parser.add_argument("--server-binary", required=True, type=Path)
    parser.add_argument("--expected-server-sha256", required=True,
                        help="release binary SHA-256 supplied after build")
    parser.add_argument("--work-dir", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    args.server_binary = args.server_binary.resolve()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve prior evidence"
    source_fixture = validate_source_fixture()
    attestation = validate_isolated_backend(args.url, args.backend_url,
                                             args.server_pid, args.server_binary,
                                             args.expected_server_sha256)
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    report = {
        "status": "running", "browser_e2e": False,
        "scope": "source-AddSkillTime-one-credit-per-admitted-callback",
        "url": args.url, "backend_url": args.backend_url,
        **attestation, "source_fixture": source_fixture,
        "original_source_lines": SOURCE_LINES,
        "stages": {}, "actions": [], "opened": False,
    }
    browser = GameBrowser(args.work_dir)
    try:
        report["chrome_start"] = subprocess.run(
            [E2E_CHROME, "start"], check=True, capture_output=True, text=True
        ).stdout.strip()
        report["chrome_status"] = subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True
        ).stdout.strip()
        run(browser, args, report)
        report.update(status="passed", browser_e2e=True)
    except Exception as error:
        report.update(status="failed", browser_e2e=False, error=repr(error))
        if report["opened"]:
            try:
                report["failure_render"] = browser.ev(R)
                browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
            except Exception as diagnostic_error:  # noqa: BLE001
                report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if report["opened"]:
            try:
                RESOURCES.stop(browser)
            except Exception as cleanup_error:  # noqa: BLE001
                report["assistant_cleanup_error"] = repr(cleanup_error)
            try:
                browser.pw("close")
            except Exception as cleanup_error:  # noqa: BLE001
                report["browser_cleanup_error"] = repr(cleanup_error)
        if report.get("clock_paused"):
            try:
                control(args.backend_url, "resume")
            except Exception as cleanup_error:  # noqa: BLE001
                report["clock_cleanup_error"] = repr(cleanup_error)
        if any(name in report for name in (
            "assistant_cleanup_error", "browser_cleanup_error", "clock_cleanup_error"
        )):
            report.update(status="failed", browser_e2e=False)
        save(args.out / "report.json", report)
        print(json.dumps({"status": report["status"], "report": str(args.out / "report.json")}))
    if report["status"] != "passed":
        raise RuntimeError("late-callback browser proof cleanup failed")


if __name__ == "__main__":
    main()
