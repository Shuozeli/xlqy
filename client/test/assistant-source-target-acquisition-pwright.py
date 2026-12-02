"""Prove source Assistant NPC acquisition rules in dedicated Chrome/Pwright.

Requires a fresh isolated debug-simulation server. The showcase route creates
real source-template enemies and the relocation route keeps the same actor ID.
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
from urllib.parse import parse_qs, urlsplit

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def load_city_support():
    path = Path(__file__).with_name("assistant-city-target-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_city_target_support", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CITY = load_city_support()
ROOT = Path(__file__).resolve().parents[2]
MAP_NAME = "杭州城"
PLAIN_NAME = "蓝灵兽"
PURPLE_NAME = "守护兽"
SOURCE_VIEW_WIDTH = 1024
SOURCE_VIEW_HEIGHT = 768
SHOWCASE_FIRST_X_OFFSET = 392
R = "JSON.parse(window.xlqy_render())"
C = R + ".assistant_config_ui"


def target_id(name: str) -> str:
    return f"entity/npc-spawn/debug-combat-showcase/{name}/000"


def source_template(name: str, raw_class: int) -> dict:
    catalogue = json.loads((ROOT / "data/monsters/templates.json").read_text())
    matches = [row for row in catalogue if row["name"] == name]
    assert len(matches) == 1, f"source template identity changed: {name}"
    template = matches[0]
    assert template["template_id"] == f"npc-template/npc-list/{name}"
    assert template["entity_kind"] == "Enemy"
    assert template["source_action"] in (1, 2)
    assert template["source_class"] == raw_class
    return {
        field: template[field]
        for field in ("template_id", "name", "entity_kind", "source_action", "source_class")
    }


def source_geometry(player_point: tuple[int, int]) -> dict:
    """Resolve two real source cells from the browser's confirmed starter point."""
    catalogue = json.loads((ROOT / "data/maps/obstacles/catalogue.json").read_text())
    entries = [row for row in catalogue["maps"] if row["name"] == MAP_NAME]
    assert len(entries) == 1 and entries[0]["client_server_match"] is True
    row = entries[0]
    assert row["cell_width"] == 64 and row["cell_height"] == 32
    data = (ROOT / "data/maps" / row["file"]).read_bytes()
    assert len(data) == row["cols"] * row["rows"] * 2
    assert all(type(coordinate) is int and 0 <= coordinate <= 65535 for coordinate in player_point)
    assert CITY.source_city_contains(*player_point), player_point

    def collision(x: int, y: int) -> int:
        col, line = x // 64, y // 32
        assert 0 <= col < row["cols"] and 0 <= line < row["rows"]
        return struct.unpack_from("<H", data, 2 * (line * row["cols"] + col))[0]

    def clear_line(point: tuple[int, int]) -> bool:
        dx, dy = point[0] - player_point[0], point[1] - player_point[1]
        distance = math.isqrt(dx * dx + 4 * dy * dy)
        if distance == 0:
            return False
        cosine_x = math.trunc(dx * 1000 / distance)
        cosine_y = math.trunc(dy * 1000 / distance)
        return all(
            collision(
                player_point[0] + math.trunc(step * cosine_x / 1000),
                player_point[1] + math.trunc(step * cosine_y / 1000),
            ) != 65535
            for step in range(0, distance, 8)
        )

    traps = json.loads((ROOT / "data/maps/client_traps/catalogue.json").read_text())
    city_traps = next(entry["traps"] for entry in traps["maps"] if entry["name"] == MAP_NAME)

    def trap_boxes_disjoint(point: tuple[int, int]) -> bool:
        ray_x_min, ray_x_max = sorted((player_point[0], point[0]))
        ray_y_min, ray_y_max = sorted((player_point[1], point[1]))
        return all(
            max(x for x, _ in trap["quad"]) < ray_x_min
            or min(x for x, _ in trap["quad"]) > ray_x_max
            or max(y for _, y in trap["quad"]) < ray_y_min
            or min(y for _, y in trap["quad"]) > ray_y_max
            for trap in city_traps
        )

    def centres(x_min: int, x_max: int, y_min: int, y_max: int):
        first_col = max(0, math.ceil((x_min - 32) / 64))
        last_col = min(row["cols"] - 1, (x_max - 32) // 64)
        first_row = max(0, math.ceil((y_min - 16) / 32))
        last_row = min(row["rows"] - 1, (y_max - 16) // 32)
        for col in range(first_col, last_col + 1):
            for line in range(first_row, last_row + 1):
                yield (col * 64 + 32, line * 32 + 16)

    def eligible(point: tuple[int, int]) -> bool:
        return (
            collision(*point) == 0
            and CITY.source_city_contains(*point)
            and trap_boxes_disjoint(point)
            and clear_line(point)
        )

    px, py = player_point
    assert collision(px, py) == 0, "starter is not on source-passable ground"
    near = [
        point for point in centres(px - 384, px + 384, py - 192, py + 192)
        if 128 <= math.isqrt((point[0] - px) ** 2 + 4 * (point[1] - py) ** 2) <= 320
        and eligible(point)
    ]
    assert near, f"no clear source-passable in-city target near {player_point}"
    near_point = min(
        near,
        key=lambda point: (
            abs(point[0] - (px + 256)), abs(point[1] - py), point[0], point[1]
        ),
    )
    far = [
        point for point in centres(px - 1600, px + 1600, py - 512, py + 512)
        if abs(point[0] - px) >= SOURCE_VIEW_WIDTH
        and abs(point[1] - py) < SOURCE_VIEW_HEIGHT
        and eligible(point)
    ]
    assert far, f"no clear source-passable introduced-view boundary near {player_point}"
    far_point = min(
        far,
        key=lambda point: (
            abs(point[0] - px) - SOURCE_VIEW_WIDTH,
            abs(point[1] - py),
            point[0] < px,
            point[0], point[1],
        ),
    )
    assert abs(far_point[0] - px) >= SOURCE_VIEW_WIDTH
    assert abs(far_point[1] - py) < SOURCE_VIEW_HEIGHT
    for point in (near_point, far_point):
        assert point[0] % 64 == 32 and point[1] % 32 == 16
        assert eligible(point)
    far_origin_x = far_point[0] + SHOWCASE_FIRST_X_OFFSET
    assert far_origin_x <= 65535
    assert far_origin_x - SHOWCASE_FIRST_X_OFFSET == far_point[0]
    return {
        "player": player_point,
        "near": near_point,
        "far": far_point,
        "source_view_width": SOURCE_VIEW_WIDTH,
        "source_view_height": SOURCE_VIEW_HEIGHT,
        "obstacle_file": row["file"],
        "near_and_far_source_lines_clear": True,
        "near_and_far_ray_boxes_disjoint_from_all_city_traps": True,
        "far_cell_centre": True,
        "far_cell_collision": collision(*far_point),
        "far_x_distance": abs(far_point[0] - px),
        "far_boundary_overshoot": abs(far_point[0] - px) - SOURCE_VIEW_WIDTH,
        "far_showcase_origin_x": far_origin_x,
        "far_first_candidate_x": far_origin_x - SHOWCASE_FIRST_X_OFFSET,
    }


def verify_urls(url: str, backend_url: str) -> None:
    client = urlsplit(url)
    backend = urlsplit(backend_url)
    query = parse_qs(client.query)
    origin = f"{backend.scheme}://{backend.netloc}"
    assert backend.scheme == "http" and backend.path in ("", "/")
    assert backend.port is not None
    assert query.get("server-port") == [str(backend.port)]
    assert query.get("asset-base") == [origin]
    assert query.get("debug-simulation") == ["1"]


def post_control(backend_url: str, route: str, params: dict[str, object]) -> dict:
    result = CITY.post(backend_url.rstrip("/") + route, params)
    assert result["status"] == 204 and result["bytes"] == 0, result
    return result


def spawn(
    browser: GameBrowser, backend_url: str, name: str,
    point: tuple[int, int], *, visible: bool,
) -> dict:
    origin_x = point[0] + SHOWCASE_FIRST_X_OFFSET
    response = post_control(
        backend_url,
        "/debug/simulation/combat/showcase",
        {
            "map": MAP_NAME,
            "name": name,
            "x": origin_x,
            "y": point[1],
            "count": 1,
            "reset": "true",
        },
    )
    identifier = json.dumps(target_id(name), ensure_ascii=False)
    if not visible:
        browser.wait(f"!{R}.entities.some(e=>e.id==={identifier})")
    else:
        browser.wait(f"{R}.entities.some(e=>e.id==={identifier}&&e.rendered_as==='sprite')")
        browser.ready(expect_enemy=True)
        actual = next(entity for entity in browser.ev(R)["entities"] if entity["id"] == target_id(name))
        assert (actual["world_x"], actual["world_y"]) == point, actual
    return {
        "response": response,
        "showcase_origin": [origin_x, point[1]],
        "first_candidate": list(point),
        "first_candidate_x_from_source_formula": origin_x - SHOWCASE_FIRST_X_OFFSET,
    }


def configure_pet_only_with_raw_purple_filter(browser: GameBrowser) -> dict:
    CITY.configure_pet_only(browser)
    CITY.window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.保护助手")
    if not browser.ev(C + ".draft_escape.purple"):
        browser.click("assistant.escape.purple.enabled")
    if browser.ev(C + ".dirty"):
        browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    config = browser.ev(C)
    assert config["saved_escape"]["enabled"] is False
    assert config["saved_escape"]["purple"] is True
    CITY.window(browser, "Assistant", "hud.assistant-toggle", False)
    return config


def disable_raw_purple_filter(browser: GameBrowser) -> dict:
    CITY.window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.保护助手")
    if browser.ev(C + ".draft_escape.purple"):
        browser.click("assistant.escape.purple.enabled")
    browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    config = browser.ev(C)
    assert config["saved_escape"]["enabled"] is False
    assert config["saved_escape"]["purple"] is False
    CITY.window(browser, "Assistant", "hud.assistant-toggle", False)
    return config


CAPTURE_JS = r"""(()=>{
 const t=window.__sourceTargetCapture={rows:[],cursor:__CURSOR__,start:performance.now()};
 const sample=()=>{
  const r=JSON.parse(window.xlqy_render());
  const history=JSON.parse(window.xlqy_action_history(t.cursor));
  t.cursor=history.latest;
  const enemy=r.entities.find(e=>e.id===__TARGET__);
  const pet=r.entities.find(e=>e.id===__PET__);
  t.rows.push({ms:performance.now()-t.start,visible:document.visibilityState==='visible',
   map_name:r.map_name,map_ready:r.map.ready,background_ready:r.map.background.ready,
   player_sprite:r.player.sprite_drawn,player_point:r.player.confirmed,
   player_predicted:r.player.predicted,player_moving:r.player.moving,
   player_server_motion:r.player.server_motion,
   actors:r.actor_sprites,actor_count:r.actor_count,
   unrendered:r.entities.filter(e=>!e.has_sprite||e.rendered_as!=='sprite').map(e=>e.id),
   running:r.assistant_status_ui.running,phase:r.assistant_status_ui.phase,
   assistant_target:r.assistant_status_ui.target_entity_id,
   enemy:enemy?{id:enemy.id,name:enemy.name,interaction:enemy.interaction,
    grade:enemy.monster_grade,state:enemy.state,x:enemy.world_x,y:enemy.world_y,
    hp:enemy.hp,hp_max:enemy.hp_max,rendered_as:enemy.rendered_as}:null,
   pet:pet?{id:pet.id,hp:pet.hp,rendered_as:pet.rendered_as}:null,history});
 };
 sample();t.timer=setInterval(sample,100);return true;
})()"""


def begin_capture(browser: GameBrowser, target: str, pet: str, cursor: int | None = None) -> None:
    if cursor is None:
        cursor = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
    expression = (
        CAPTURE_JS.replace("__CURSOR__", str(cursor))
        .replace("__TARGET__", json.dumps(target, ensure_ascii=False))
        .replace("__PET__", json.dumps(pet))
    )
    assert browser.ev(expression) is True


def end_capture(browser: GameBrowser) -> list[dict]:
    return browser.ev(
        "(()=>{const t=window.__sourceTargetCapture;clearInterval(t.timer);"
        "delete window.__sourceTargetCapture;return t.rows;})()"
    )


def actions(rows: list[dict]) -> list[dict]:
    assert rows and all(row["history"]["gap"] is False for row in rows), "action-history-gap"
    events = {}
    for row in rows:
        for event in row["history"]["events"]:
            events[event["seq"]] = event
    return [events[seq] for seq in sorted(events)]


def confirmed_point(row: dict) -> tuple[int | float, int | float]:
    point = row["player_point"]
    assert isinstance(point, list) and len(point) == 2
    assert all(
        type(coordinate) in (int, float)
        and math.isfinite(coordinate)
        and 0 <= coordinate <= 65535
        for coordinate in point
    )
    assert CITY.source_city_contains(*point), point
    return tuple(point)


def source_protocol_point(point: tuple[int | float, int | float]) -> tuple[int, int]:
    """Match xlqy_core::source_coordinate(f32): round, then clamp to u16."""
    assert all(type(coordinate) in (int, float) and math.isfinite(coordinate) for coordinate in point)
    return tuple(min(65535, max(0, math.floor(coordinate + 0.5))) for coordinate in point)


def sampled_player_point(row: dict) -> tuple[int | float, int | float]:
    """Use the source-authored Plan sample when confirmed is its stale origin."""
    point = row["player_predicted"] if row["player_server_motion"] is not None else row["player_point"]
    assert isinstance(point, list) and len(point) == 2
    assert all(
        type(coordinate) in (int, float)
        and math.isfinite(coordinate)
        and 0 <= coordinate <= 65535
        for coordinate in point
    )
    return tuple(point)


def inside_source_view(
    player: tuple[int | float, int | float], npc: tuple[int, int],
) -> bool:
    return (
        abs(player[0] - npc[0]) < SOURCE_VIEW_WIDTH
        and abs(player[1] - npc[1]) < SOURCE_VIEW_HEIGHT
    )


def assess_render(
    rows: list[dict], *, start_point: tuple[int, int] | None, target_present: bool,
) -> None:
    assert len(rows) >= 2, "missing-render-timeline"
    if start_point is not None:
        assert source_protocol_point(confirmed_point(rows[0])) == start_point
    for row in rows:
        assert row["visible"] is True and row["map_name"] == MAP_NAME
        assert row["map_ready"] is True and row["background_ready"] is True
        assert row["player_sprite"] is True
        confirmed_point(row)
        sampled_player_point(row)
        assert row["actors"]["failed"] == 0
        assert row["actors"]["loaded"] == row["actor_count"]
        assert row["actors"]["loading"] == row["actors"]["not_loaded"] == 0
        assert not row["unrendered"], row["unrendered"]
        assert row["pet"] is not None and row["pet"]["rendered_as"] == "sprite"
        assert (row["enemy"] is not None) is target_present
        if target_present:
            assert row["enemy"]["rendered_as"] == "sprite"


def assess_acquisition(
    rows: list[dict], *, name: str, point: tuple[int, int], pet_id: str, player_id: str,
    player_point: tuple[int, int] | None, start_stopped: bool,
) -> dict:
    assess_render(rows, start_point=player_point, target_present=True)
    identifier = target_id(name)
    if start_stopped:
        assert rows[0]["running"] is False and not rows[0]["assistant_target"]
    assert all(
        row["enemy"]["id"] == identifier
        and row["enemy"]["name"] == name
        and (row["enemy"]["x"], row["enemy"]["y"]) == point
        and row["enemy"]["interaction"] in ("active_attack", "passive_attack")
        for row in rows
    )
    assert any(row["running"] and row["assistant_target"] == identifier for row in rows)
    history = actions(rows)
    assert not any(event["actor_id"] == player_id and event["kind_code"] in (1, 2) for event in history)
    pet_hits = [
        event for event in history
        if event["actor_id"] == pet_id and event["target_id"] == identifier
        and event["kind_code"] == 1 and event["result_code"] in (3, 5)
    ]
    assert pet_hits, "missing-authoritative-pet-hit"
    return {
        "samples": len(rows), "pet_hit_sequence": min(hit["seq"] for hit in pet_hits),
        "player_start": confirmed_point(rows[0]), "player_end": confirmed_point(rows[-1]),
    }


def assess_rejection(
    rows: list[dict], *, name: str, point: tuple[int, int], introduced: bool,
    player_point: tuple[int, int], minimum_ms: int,
) -> dict:
    assess_render(rows, start_point=player_point, target_present=introduced)
    assert rows[0]["running"] is False and not rows[0]["assistant_target"]
    assert rows[-1]["ms"] >= minimum_ms and any(row["running"] for row in rows)
    identifier = target_id(name)
    assert inside_source_view(source_protocol_point(sampled_player_point(rows[0])), point) is introduced
    if introduced:
        assert all(
            inside_source_view(source_protocol_point(sampled_player_point(row)), point)
            for row in rows
        ), ("introduced-target-left-source-view", point)
    if introduced:
        assert all(
            row["enemy"]["id"] == identifier
            and row["enemy"]["name"] == name
            and (row["enemy"]["x"], row["enemy"]["y"]) == point
            and row["enemy"]["grade"] == "purple"
            for row in rows
        )
    assert all(not row["assistant_target"] for row in rows)
    history = actions(rows)
    assert not any(
        event.get("target_id") == identifier and event.get("kind_code") in (1, 2)
        for event in history
    )
    return {
        "samples": len(rows), "elapsed_ms": rows[-1]["ms"], "target_actions": 0,
        "player_start": confirmed_point(rows[0]), "player_end": confirmed_point(rows[-1]),
        "initial_x_separation": abs(source_protocol_point(sampled_player_point(rows[0]))[0] - point[0]),
        "server_motion_samples": sum(row["player_server_motion"] is not None for row in rows),
        "source_view_outside_samples": sum(
            not inside_source_view(source_protocol_point(sampled_player_point(row)), point)
            for row in rows
        ),
    }


def start_assistant(browser: GameBrowser) -> None:
    CITY.window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.start")
    browser.wait(R + ".assistant_status_ui.running")
    CITY.window(browser, "Assistant", "hud.assistant-toggle", False)


def stop_assistant(browser: GameBrowser) -> None:
    if not browser.ev(R + ".assistant_status_ui.running"):
        return
    CITY.window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.stop")
    browser.wait("!" + R + ".assistant_status_ui.running")
    CITY.window(browser, "Assistant", "hud.assistant-toggle", False)


def settled_player_point(browser: GameBrowser) -> tuple[int, int]:
    browser.wait(
        "(()=>{let p=" + R + ".player;return !p.moving&&!p.path_waiting"
        "&&p.route_destination===null&&p.server_motion===null;})()"
    )
    player = browser.ev(R)["player"]
    assert player["sprite_drawn"] is True
    return source_protocol_point(confirmed_point({"player_point": player["confirmed"]}))


def await_pet_hit(browser: GameBrowser, name: str, pet_id: str) -> None:
    browser.wait(
        "(()=>{const rows=window.__sourceTargetCapture.rows,id="
        + json.dumps(target_id(name), ensure_ascii=False)
        + ",pet=" + json.dumps(pet_id)
        + ";return rows.some(r=>r.assistant_target===id)"
        "&&rows.flatMap(r=>r.history.events).some(e=>e.actor_id===pet&&e.target_id===id"
        "&&e.kind_code===1&&(e.result_code===3||e.result_code===5));})()"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    verify_urls(args.url, args.backend_url)
    templates = [source_template(PLAIN_NAME, 0), source_template(PURPLE_NAME, 3)]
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
        "status": "running", "scope": "source-assistant-target-acquisition",
        "source_templates": templates,
        "chrome_start": chrome_start.stdout.strip(), "chrome_status": chrome_status.stdout.strip(),
    }
    fixture_arranged = False
    opened = False
    try:
        account = "ta" + uuid.uuid4().hex[:8]
        report["account"] = account
        CITY.create_character(browser, account)
        opened = True
        starter = browser.ev(R)
        assert starter["map_name"] == MAP_NAME
        starter_confirmed = confirmed_point({"player_point": starter["player"]["confirmed"]})
        player_point = source_protocol_point(starter_confirmed)
        geometry = source_geometry(player_point)
        near_point = tuple(geometry["near"])
        report["geometry"] = geometry
        browser.ready()
        pet = next(entity for entity in starter["entities"] if entity["kind"] == "pet")
        pet_id = pet["id"]
        player_id = "entity/player/" + starter["player"]["name"]
        report["starter"] = {
            "player": starter["player"]["name"], "point": player_point,
            "raw_confirmed": starter_confirmed, "pet": pet_id,
        }
        config = configure_pet_only_with_raw_purple_filter(browser)
        report["saved_escape"] = config["saved_escape"]

        # Class 0 is acquired and the equipped source pet attacks in city ground.
        report["plain_fixture"] = spawn(
            browser, args.backend_url, PLAIN_NAME, near_point, visible=True,
        )
        fixture_arranged = True
        begin_capture(browser, target_id(PLAIN_NAME), pet_id)
        start_assistant(browser)
        await_pet_hit(browser, PLAIN_NAME, pet_id)
        plain_rows = end_capture(browser)
        (args.out / "plain-city-observation.json").write_text(json.dumps(plain_rows, ensure_ascii=False, indent=2) + "\n")
        report["plain_city"] = assess_acquisition(
            plain_rows, name=PLAIN_NAME, point=near_point, pet_id=pet_id,
            player_id=player_id, player_point=player_point, start_stopped=True,
        )
        browser.pw("screenshot", "--filename", str(args.out / "plain-city.png"))
        stop_assistant(browser)
        far_player_point = settled_player_point(browser)
        far_geometry = source_geometry(far_player_point)
        far_point = tuple(far_geometry["far"])
        report["post_plain_geometry"] = far_geometry

        # Same real class-0 actor is outside the strict introduced NPC window.
        report["far_fixture"] = spawn(
            browser, args.backend_url, PLAIN_NAME, far_point, visible=False,
        )
        browser.ready()
        begin_capture(browser, target_id(PLAIN_NAME), pet_id)
        start_assistant(browser)
        time.sleep(4.2)
        far_rows = end_capture(browser)
        (args.out / "unintroduced-observation.json").write_text(json.dumps(far_rows, ensure_ascii=False, indent=2) + "\n")
        report["unintroduced"] = assess_rejection(
            far_rows, name=PLAIN_NAME, point=far_point, introduced=False,
            player_point=far_player_point, minimum_ms=3500,
        )
        far_cursor = far_rows[-1]["history"]["latest"]
        stop_assistant(browser)
        relocation_player_point = settled_player_point(browser)
        relocation_geometry = source_geometry(relocation_player_point)
        relocation_near_point = tuple(relocation_geometry["near"])
        report["relocation_after_stop"] = {
            "assistant_running": browser.ev(R + ".assistant_status_ui.running"),
            "settled_protocol_point": relocation_player_point,
        }
        assert report["relocation_after_stop"]["assistant_running"] is False
        report["relocation_geometry"] = relocation_geometry
        report["relocation"] = post_control(
            args.backend_url, "/debug/simulation/combat/relocate",
            {"map": MAP_NAME, "name": PLAIN_NAME, "index": 0,
             "x": relocation_near_point[0], "y": relocation_near_point[1]},
        )
        browser.wait(
            R + ".entities.some(e=>e.id==="
            + json.dumps(target_id(PLAIN_NAME), ensure_ascii=False)
            + "&&e.rendered_as==='sprite')"
        )
        browser.ready(expect_enemy=True)
        begin_capture(browser, target_id(PLAIN_NAME), pet_id, far_cursor)
        start_assistant(browser)
        await_pet_hit(browser, PLAIN_NAME, pet_id)
        introduced_rows = end_capture(browser)
        (args.out / "introduced-observation.json").write_text(json.dumps(introduced_rows, ensure_ascii=False, indent=2) + "\n")
        report["same_actor_reintroduction_after_restart"] = assess_acquisition(
            introduced_rows, name=PLAIN_NAME, point=relocation_near_point, pet_id=pet_id,
            player_id=player_id, player_point=relocation_player_point, start_stopped=True,
        )
        browser.pw("screenshot", "--filename", str(args.out / "introduced.png"))
        stop_assistant(browser)
        purple_player_point = settled_player_point(browser)
        purple_geometry = source_geometry(purple_player_point)
        purple_near_point = tuple(purple_geometry["near"])
        report["post_introduced_geometry"] = purple_geometry

        # Raw class 3 is rejected while the escape master stays off.
        report["purple_fixture"] = spawn(
            browser, args.backend_url, PURPLE_NAME, purple_near_point, visible=True,
        )
        begin_capture(browser, target_id(PURPLE_NAME), pet_id)
        start_assistant(browser)
        time.sleep(4.2)
        rejected_rows = end_capture(browser)
        (args.out / "raw-class-rejected-observation.json").write_text(json.dumps(rejected_rows, ensure_ascii=False, indent=2) + "\n")
        report["raw_class_rejected"] = assess_rejection(
            rejected_rows, name=PURPLE_NAME, point=purple_near_point, introduced=True,
            player_point=purple_player_point, minimum_ms=3500,
        )
        browser.pw("screenshot", "--filename", str(args.out / "raw-class-rejected.png"))
        stop_assistant(browser)
        control_player_point = settled_player_point(browser)
        assert inside_source_view(control_player_point, purple_near_point)
        report["control_player_point"] = control_player_point

        # Turn off only the purple raw-class checkbox. Same NPC, position, pet,
        # activity, and escape master must now yield a real action-history hit.
        config = disable_raw_purple_filter(browser)
        report["control_saved_escape"] = config["saved_escape"]
        begin_capture(browser, target_id(PURPLE_NAME), pet_id)
        start_assistant(browser)
        await_pet_hit(browser, PURPLE_NAME, pet_id)
        control_rows = end_capture(browser)
        (args.out / "raw-class-control-observation.json").write_text(json.dumps(control_rows, ensure_ascii=False, indent=2) + "\n")
        report["same_actor_control"] = assess_acquisition(
            control_rows, name=PURPLE_NAME, point=purple_near_point, pet_id=pet_id,
            player_id=player_id, player_point=control_player_point, start_stopped=True,
        )
        browser.pw("screenshot", "--filename", str(args.out / "raw-class-control.png"))
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=repr(error))
        try:
            report["failure"] = browser.ev(R)
            browser.pw("screenshot", "--filename", str(args.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001 - best-effort failure evidence
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            if opened:
                stop_assistant(browser)
                report["assistant_stopped"] = not browser.ev(R + ".assistant_status_ui.running")
        except Exception as cleanup_error:  # noqa: BLE001 - preserve original failure
            report.update(status="failed", cleanup_error=repr(cleanup_error))
        if fixture_arranged:
            try:
                report["fixture_restore"] = post_control(
                    args.backend_url, "/debug/simulation/map/restore", {"map": MAP_NAME}
                )
            except Exception as cleanup_error:  # noqa: BLE001
                report.update(status="failed", fixture_cleanup_error=repr(cleanup_error))
        if opened:
            try:
                browser.pw("close")
            except Exception as cleanup_error:  # noqa: BLE001
                report.update(status="failed", browser_cleanup_error=repr(cleanup_error))
        (args.out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
