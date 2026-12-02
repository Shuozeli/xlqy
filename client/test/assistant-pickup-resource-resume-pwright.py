"""Chrome/Pwright proof that a floor pickup resumes the cached source herb.

Requires an isolated --debug-simulation server with the late=true
extension to the existing pickup showcase. This script never writes Assistant
runtime state: controls only arrange source actors/items, and gameplay still
uses the normal FlatBuffers UI commands and receipts.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import math
import struct
import subprocess
import uuid
from collections import deque
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlencode, urlsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def sibling(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


RESOURCES = sibling("assistant-resources-pwright.py")
GEOMETRY = sibling("assistant-shared-counter-geometry.py")
R = "JSON.parse(window.xlqy_render())"
S = R + ".assistant_status_ui"
C = R + ".assistant_config_ui"
HERB_INDEX = 4
ALTERNATIVE_INDEX = 6
HERB_ID = f"entity/npc-spawn/debug-resource-showcase/gather/{HERB_INDEX:03}"
ALTERNATIVE_ID = f"entity/npc-spawn/debug-resource-showcase/gather/{ALTERNATIVE_INDEX:03}"
HERB_NAME = "初级药草"
ALTERNATIVE_NAME = "直原木"
ITEM_NAME = "铁矿石"
ITEM_QUANTITY = 2
MAX_STEPS = 15
MAX_STAGE_DEPTH = 80


class FixtureUnavailable(RuntimeError):
    """The isolated server has no running-Assistant floor-item arranger."""


class FixtureGeometryError(RuntimeError):
    """The real source map did not provide the required ordering geometry."""


def source_distance(a: list[int], b: list[int]) -> int:
    return math.isqrt((a[0] - b[0]) ** 2 + 4 * (a[1] - b[1]) ** 2)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def gather_rows() -> list[dict]:
    """Read the authoritative source table order used by the debug showcase."""
    catalogue = json.loads((GEOMETRY.ROOT / "data/gathering/catalogue.json").read_text())
    categories = [row for row in catalogue["categories"] if row["id"] == "gather"]
    assert len(categories) == 1
    rows = categories[0]["tables"]
    if (
        len(rows) != 23
        or (rows[HERB_INDEX]["name"], rows[HERB_INDEX]["required_level"]) != (HERB_NAME, 0)
        or (rows[ALTERNATIVE_INDEX]["name"], rows[ALTERNATIVE_INDEX]["required_level"])
        != (ALTERNATIVE_NAME, 0)
    ):
        raise FixtureGeometryError("source gather row identities or skill gates changed")
    return rows


def showcase_point(origin: list[int], index: int, *, count: int = 23) -> list[int]:
    """Mirror only the real full-catalogue fixture's deterministic 6×4 layout."""
    columns = 6 if count <= 24 else 9
    row_count = (count + columns - 1) // columns
    x = origin[0] - ((columns - 1) * 112) // 2 + (index % columns) * 112
    y = origin[1] - ((row_count - 1) * 96) // 2 + (index // columns) * 96
    if index == HERB_INDEX:
        x, y = origin
    elif abs(x - origin[0]) < 150 and abs(y - origin[1]) < 90:
        y += 224
    return [x, y]


def pickup_shell_stop(stage: tuple[int, int]) -> list[int]:
    """Offline straight-corridor witness for the source distance-200 shell."""
    fraction = 1 - 200 / math.sqrt(200 * 200 + 4 * 100 * 100)
    return [round(stage[0] - 200 * fraction), round(stage[1] - 100 * fraction)]


def candidate_order(
    stage_variants: list[tuple[int, int]], herb: list[int], alternative: list[int], count: int
) -> bool:
    all_points = [showcase_point(herb, index, count=count) for index in range(count)]
    return all(
        source_distance(list(point), herb)
        < min(source_distance(list(point), other)
              for index, other in enumerate(all_points) if index != HERB_INDEX)
        and source_distance(pickup_shell_stop(point), alternative)
        < source_distance(pickup_shell_stop(point), herb)
        for point in stage_variants
    )


def plan_stage(starter: list[int]) -> dict:
    """Find walkable staging with A blocked east and an NW pickup corner."""
    source_rows = gather_rows()
    catalogue = json.loads((GEOMETRY.ROOT / "data/maps/obstacles/catalogue.json").read_text())
    entries = [row for row in catalogue["maps"] if row["name"] == GEOMETRY.CITY]
    assert len(entries) == 1 and entries[0]["client_server_match"] is True
    row = entries[0]
    assert (row["cell_width"], row["cell_height"]) == (64, 32)
    data = (GEOMETRY.ROOT / "data/maps" / row["file"]).read_bytes()
    width, height = row["cols"], row["rows"]
    assert len(data) == width * height * 2

    def collision(col: int, line: int) -> int:
        if not (0 <= col < width and 0 <= line < height):
            return GEOMETRY.MAP_OBST
        return struct.unpack_from("<H", data, 2 * (line * width + col))[0]

    def clear_corridor(start: list[int], end: list[int]) -> bool:
        # Source navigation may use any passable route, but a clear direct
        # corridor keeps its first leg pointed toward the B-closer region.
        return all(
            collision(round(start[0] + (end[0] - start[0]) * step / 40) // 64,
                      round(start[1] + (end[1] - start[1]) * step / 40) // 32) == 0
            for step in range(41)
        )

    origin = (starter[0] // 64, starter[1] // 32)
    assert collision(*origin) == 0
    queue = deque([(origin, 0)])
    seen = {origin}
    candidates = []
    while queue:
        (col, line), depth = queue.popleft()
        if depth > MAX_STAGE_DEPTH:
            continue
        centre = [col * 64 + 32, line * 32 + 16]
        stage = [centre[0] + 22, centre[1]]
        herb = [(col + 2) * 64 + 32, centre[1]]
        alternative = showcase_point(herb, ALTERNATIVE_INDEX, count=len(source_rows))
        corner = [stage[0] - 200, stage[1] - 100]
        # The fixture tries SE, SW, then NW. These passability gates make the
        # desired NW position stable across ordinary walk's 20..27px offset.
        stage_variants = [(centre[0] + dx, centre[1] + dy)
                          for dx in range(20, 28) for dy in (-2, 0, 2)]
        northwest_selected = all(
            collision((point[0] + 200) // 64, (point[1] + 100) // 32) != 0
            and collision((point[0] - 200) // 64, (point[1] + 100) // 32) != 0
            and collision((point[0] - 200) // 64, (point[1] - 100) // 32) == 0
            and clear_corridor(list(point), [point[0] - 200, point[1] - 100])
            for point in stage_variants
        )
        if (
            collision(col, line) == collision(col + 1, line) == 0
            and collision(col + 2, line) == GEOMETRY.MAP_OBST
            and collision(alternative[0] // 64, alternative[1] // 32) == 0
            and northwest_selected
            and candidate_order(stage_variants, herb, alternative, len(source_rows))
            and all(GEOMETRY._inside_city(*point, row["city_quad"])
                    for point in (stage, herb, corner, alternative))
            and 0 <= herb[0] <= 65535
        ):
            candidates.append((depth, abs(stage[0] - starter[0]) + 2 * abs(stage[1] - starter[1]),
                               centre, stage, herb, corner, alternative))
        if depth >= MAX_STAGE_DEPTH:
            continue
        for dx, dy in ((1, 0), (0, 1), (-1, 0), (0, -1)):
            other = (col + dx, line + dy)
            if other not in seen and collision(*other) == 0:
                seen.add(other)
                queue.append((other, depth + 1))
    reachable = [candidate for candidate in candidates
                 if all((point[0] // 64, point[1] // 32) in seen
                        for point in (candidate[5], candidate[6]))]
    if not reachable:
        raise FixtureGeometryError(f"no reachable east-blocked NW pickup stage near {starter}")
    depth, _, centre, stage, herb, corner, alternative = min(reachable)
    return {"starter": starter, "centre": centre, "stage_requested": stage,
            "herb": herb, "alternative": alternative,
            "first_corner": corner, "path_depth": depth,
            "gather_row_count": len(source_rows),
            "obstacle_file": row["file"], "obstacle_sha256": hashlib.sha256(data).hexdigest()}


def walk_to_stage(browser: GameBrowser, placement: dict) -> list[int]:
    """Use ordinary Run/Stand to stop east of a source cell centre."""
    centre = placement["centre"]
    browser.ev(f"window.xlqy_cmd('walk {centre[0]} {centre[1]}');true")
    browser.wait(
        "(()=>{const p=" + R + ".player,c=p.confirmed;return !p.moving&&!p.path_waiting"
        "&&p.server_motion===null&&p.route_destination===null"
        f"&&Math.abs(c[0]-{centre[0]})<=1&&Math.abs(c[1]-{centre[1]})<=1;}})()"
    )
    browser.ev(
        "new Promise((resolve,reject)=>{"
        "const deadline=performance.now()+12000;"
        f"const centreX={centre[0]},centreY={centre[1]};"
        f"window.xlqy_cmd('walk {centre[0] + 64} {centre[1]}');"
        "function sample(){const p=JSON.parse(window.xlqy_render()).player;"
        "const x=p.predicted[0],y=p.predicted[1],dx=x-centreX;"
        "if(dx>=20&&dx<=27&&Math.abs(y-centreY)<=2){"
        "window.xlqy_cmd('walk '+Math.round(x)+' '+Math.round(y));"
        "resolve({interrupted_at:[x,y],requested:[Math.round(x),Math.round(y)]});return;}"
        "if(performance.now()>deadline||dx>27){"
        "reject(Error('ordinary Run missed east offset: '+JSON.stringify(p)));return;}"
        "requestAnimationFrame(sample);}requestAnimationFrame(sample);})"
    )
    browser.pw(
        "wait-until",
        "(()=>{const p=" + R + ".player,c=p.confirmed;return !p.moving&&!p.path_waiting"
        "&&p.server_motion===null&&p.route_destination===null"
        f"&&c[0]>={centre[0] + 20}&&c[0]<={centre[0] + 27}"
        f"&&Math.abs(c[1]-{centre[1]})<=2;}})()",
        "--timeout", "12000",
    )
    confirmed = [round(value) for value in browser.ev(R + ".player.confirmed")]
    if not (20 <= confirmed[0] - centre[0] <= 27 and abs(centre[1] - confirmed[1]) <= 2):
        raise FixtureGeometryError(f"ordinary walk did not stage source offset: {confirmed}")
    assert confirmed[0] // 64 == centre[0] // 64
    assert confirmed[1] // 32 == centre[1] // 32
    browser.ready()
    return confirmed


def validate_urls(url: str, backend_url: str) -> tuple[str, str]:
    url, backend = RESOURCES.validate_urls(url, backend_url)
    page, server = urlsplit(url), urlsplit(backend)
    if (
        page.hostname != server.hostname
        or not server.hostname
        or not server.hostname.endswith(".ts.net")
        or server.port == 14823
    ):
        raise ValueError("requires one isolated Tailscale debug backend, not production")
    return url, backend


def post(backend: str, route: str, **params: object) -> None:
    url = backend.rstrip("/") + "/debug/simulation/" + route + "?" + urlencode(params)
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        body = response.read()
        assert response.status == 204 and not body, (route, response.status, body)


def create_character(browser: GameBrowser, account: str) -> str:
    # The existing pickup fixture accepts only Art-prefixed online characters.
    player = "Art" + account[-7:]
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
    for character in player:
        browser.pw("press", character)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    assert browser.ev(R + ".hud.name") == player
    return player


def login_character(browser: GameBrowser, account: str) -> str:
    """Reuse a prior clean staging character through the ordinary login UI."""
    browser.login(account)
    player = "Art" + account[-7:]
    if browser.ev(R + ".hud.name") != player:
        raise FixtureGeometryError("existing account did not enter its expected Art character")
    return player


def configure(browser: GameBrowser) -> dict:
    RESOURCES.window(browser, "Assistant", "hud.assistant-toggle")
    browser.click("assistant.tab.基本设置")
    browser.wait(C + ".initialized===true")
    for code, kind in enumerate(RESOURCES.ACTIVITIES):
        RESOURCES.set_flag(
            browser,
            f"draft_activities.find(row=>row.kind==='{kind}').enabled",
            f"assistant.activity.{code}.toggle",
            kind in {"pickup", "gather"},
        )
    for expression, control in (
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
        RESOURCES.set_flag(browser, expression, control, False)
    browser.click("assistant.tab.保护助手")
    RESOURCES.set_flag(browser, "draft_efficiency.enabled", "assistant.efficiency.enabled", False)
    browser.click("assistant.tab.过滤助手")
    RESOURCES.replace_memo(browser, "assistant.filters.0.lines", [ITEM_NAME])
    RESOURCES.set_flag(
        browser,
        "draft_activities.find(row=>row.kind==='pickup').name_filter_enabled",
        "assistant.filters.0.enabled",
        True,
    )
    RESOURCES.set_flag(
        browser,
        "draft_activities.find(row=>row.kind==='gather').name_filter_enabled",
        "assistant.filters.2.enabled",
        False,
    )
    browser.click("assistant.tab.技能助手")
    for index in range(6):
        if not browser.ev(C + f".draft_attack_skills[{index}].disabled"):
            browser.click(f"assistant.skill.attack.{index}.toggle")
    for index in range(4):
        if not browser.ev(C + f".draft_support_skills[{index}].disabled"):
            browser.click(f"assistant.skill.buff.{index}.toggle")
    browser.click("assistant.save")
    browser.wait("!" + C + ".dirty&&!" + C + ".saving")
    saved = browser.ev(C + ".saved_activities")
    assert {row["kind"] for row in saved if row["enabled"]} == {"pickup", "gather"}, saved
    pickup = next(row for row in saved if row["kind"] == "pickup")
    gather = next(row for row in saved if row["kind"] == "gather")
    assert pickup["name_filter_enabled"] and pickup["include_exact_names"] == [ITEM_NAME]
    assert gather["name_filter_enabled"] is False
    saved_ui = browser.ev(C)
    assert all(row["disabled"] for row in saved_ui["saved_attack_skills"])
    assert all(row["disabled"] for row in saved_ui["saved_support_skills"])
    RESOURCES.window(browser, "Assistant", "assistant.close", False)
    return {"activities": saved, "pickup_filter": pickup["include_exact_names"],
            "all_skill_slots_disabled": True}


def actor(view: dict, entity_id: str) -> dict:
    row = next((item for item in view["entities"] if item["id"] == entity_id), None)
    assert row is not None, f"missing actor {entity_id}"
    return {
        "id": row["id"],
        "name": row["name"],
        "point": [row["authoritative_world_x"], row["authoritative_world_y"]],
        "hp": row["source_hp"],
        "rendered_as": row["rendered_as"],
        "has_sprite": row["has_sprite"],
    }


def snapshot(browser: GameBrowser, drop_prefix: str) -> dict:
    browser.ready()
    view = browser.ev(R)
    status = view["assistant_status_ui"]
    return {
        "running": status["running"],
        "run_id": status["run_id"],
        "target_id": status.get("target_entity_id", ""),
        "player_point": [round(value) for value in view["player"]["confirmed"]],
        "map_ready": view["map"]["ready"],
        "map_background_ready": view["map"]["background"]["ready"],
        "player_sprite": view["player"]["sprite_drawn"],
        "actors": view["actor_sprites"],
        "actor_count": view["actor_count"],
        "herb": actor(view, HERB_ID),
        "alternative": actor(view, ALTERNATIVE_ID),
        "ground": [
            {"id": row["id"], "name": row["name"],
             "point": [row["authoritative_world_x"], row["authoritative_world_y"]],
             "rendered_as": row["rendered_as"]}
            for row in view["entities"] if row["id"].startswith(drop_prefix)
        ],
        "inventory": RESOURCES.quantities(browser),
    }


def stage_resources(browser: GameBrowser, backend: str, placement: dict) -> dict:
    view = browser.ev(R)
    player = [round(value) for value in view["player"]["confirmed"]]
    origin = placement["herb"]
    if not (100 < source_distance(player, origin) <= 112):
        raise FixtureGeometryError(("herb outside blocked pursuit band", player, origin))
    post(backend, "resources/showcase", map=view["map"]["name"], x=origin[0],
         y=origin[1], mode="gather", index=HERB_INDEX, at_origin="true", full="true")
    browser.wait(R + ".entities.some(e=>e.id===" + json.dumps(HERB_ID) + ")")
    browser.ready()
    staged = browser.ev(R)
    gather = [row for row in staged["entities"]
              if row["id"].startswith("entity/npc-spawn/debug-resource-showcase/gather/")]
    source_rows = gather_rows()
    if len(gather) != len(source_rows):
        raise FixtureGeometryError(
            f"expected {len(source_rows)} source gather rows: {[row['id'] for row in gather]}"
        )
    for index, source in enumerate(source_rows):
        identifier = f"entity/npc-spawn/debug-resource-showcase/gather/{index:03}"
        spawned = next((row for row in gather if row["id"] == identifier), None)
        expected = showcase_point(origin, index, count=len(source_rows))
        if (spawned is None or spawned["name"] != source["name"]
                or [spawned["world_x"], spawned["world_y"]] != expected):
            raise FixtureGeometryError(
                f"source row {index} identity/layout changed: {spawned}, expected {source['name']}@{expected}"
            )
    ranked = sorted(
        gather,
        key=lambda row: source_distance(player, [row["world_x"], row["world_y"]]),
    )
    if ranked[0]["id"] != HERB_ID or ranked[0]["name"] != HERB_NAME:
        raise FixtureGeometryError(
            f"focused herb is not initially nearest: {[(row['id'], row['world_x'], row['world_y']) for row in ranked]}"
        )
    if [ranked[0]["world_x"], ranked[0]["world_y"]] != origin:
        raise FixtureGeometryError(f"focused herb geometry changed: {ranked[0]}, expected {origin}")
    alternative = next(row for row in gather if row["id"] == ALTERNATIVE_ID)
    if alternative["name"] != ALTERNATIVE_NAME:
        raise FixtureGeometryError(f"index {ALTERNATIVE_INDEX} resource changed: {alternative['name']}")
    expected = placement["alternative"]
    if [alternative["world_x"], alternative["world_y"]] != expected:
        raise FixtureGeometryError(
            f"index {ALTERNATIVE_INDEX} geometry changed: {alternative}, expected {expected}"
        )
    return {"origin": origin, "initial_player": player, "candidate_ids": [row["id"] for row in ranked]}


def arrange_late_pickup(backend: str, player: str, batch: int) -> dict:
    route = "pickup/showcase"
    params = {"player": player, "batch": batch, "corner": "true", "late": "true"}
    try:
        post(backend, route, **params)
    except HTTPError as error:
        detail = error.read().decode("utf-8", errors="replace")[:500]
        if error.code in {404, 405} or (error.code == 409 and (
            "stop assistant before arranging items" in detail
            or "late excludes corner" in detail
        )):
            raise FixtureUnavailable(
                f"late=true fixture unavailable (HTTP {error.code}: {detail})"
            ) from error
        if error.code == 409:
            raise FixtureGeometryError(f"late pickup fixture rejected staging: {detail}") from error
        raise RuntimeError(f"late pickup fixture HTTP {error.code}: {detail}") from error
    return {"route": route, "params": params, "status": 204}


def history(browser: GameBrowser, action_start: int, transport_start: int) -> dict:
    action = browser.ev(f"JSON.parse(window.xlqy_action_history({action_start}))")
    transport = browser.ev(f"JSON.parse(window.xlqy_transport_history({transport_start}))")
    assert action["gap"] is False and transport["gap"] is False, (action, transport)
    return {"action": action, "transport": transport}


def assess(report: dict) -> dict[str, bool]:
    pre, interrupted, resumed = (report["snapshots"][key]
                                 for key in ("cached", "pickup", "resumed"))
    drop_id = report["drop_id"]
    actor_id = "entity/player/" + report["player"]
    actions = report["history"]["action"]["events"]
    pickups = [row for row in actions if row.get("kind") == "pickup"
               and row.get("target_id") == drop_id and row.get("result") == "accepted"]
    resources = [pre, interrupted, resumed]
    checks = {
        "one_uninterrupted_run": all(row["running"] is True and row["run_id"] == report["run_id"]
                                     for row in resources),
        "source_actor_identity_survived": all(
            row["herb"] == pre["herb"] and row["alternative"] == pre["alternative"]
            and row["herb"]["hp"] > 0 and row["herb"]["rendered_as"] == "sprite"
            for row in resources
        ),
        "pickup_interrupted_cached_herb": (
            pre["target_id"] == HERB_ID and interrupted["target_id"] == drop_id
            and resumed["target_id"] == HERB_ID
        ),
        "late_drop_was_rendered_before_pickup": (
            not pre["ground"] and any(
                row["id"] == drop_id and row["name"] == ITEM_NAME
                and row["rendered_as"] == "sprite"
                for row in interrupted["ground"]
            )
        ),
        "closer_alternative_was_available_on_resume": (
            source_distance(resumed["player_point"], resumed["alternative"]["point"])
            < source_distance(resumed["player_point"], resumed["herb"]["point"])
        ),
        "one_authoritative_pickup": (
            len(pickups) == 1 and pickups[0]["actor_id"] == actor_id
            and pickups[0]["item_name"] == ITEM_NAME
            and pickups[0]["quantity"] == ITEM_QUANTITY
        ),
        "bag_reconciles_and_drop_disappears": (
            resumed["inventory"].get(ITEM_NAME, 0) - pre["inventory"].get(ITEM_NAME, 0)
            == ITEM_QUANTITY
            and not any(row["id"] == drop_id for row in resumed["ground"])
        ),
        "wire_histories_complete": (
            report["history"]["action"]["gap"] is False
            and report["history"]["transport"]["gap"] is False
        ),
        "rendered_scene_healthy": all(
            row["map_ready"] and row["map_background_ready"] and row["player_sprite"]
            and row["actors"]["failed"] == row["actors"]["loading"] == row["actors"]["not_loaded"] == 0
            and row["actors"]["loaded"] == row["actor_count"]
            for row in resources
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def run(browser: GameBrowser, backend: str, report: dict) -> None:
    player = (login_character(browser, report["account"])
              if report["reuse_existing_account"] else create_character(browser, report["account"]))
    report["player"] = player
    initial = browser.ev(R)
    if initial["map_name"] != GEOMETRY.CITY:
        raise FixtureGeometryError(f"new character did not start in {GEOMETRY.CITY}")
    report["placement"] = plan_stage([round(value) for value in initial["player"]["confirmed"]])
    report["placement"]["stage_actual"] = walk_to_stage(browser, report["placement"])
    RESOURCES.clock(browser, backend, "pause")
    report["clock_paused"] = True
    report["resource_fixture"] = stage_resources(browser, backend, report["placement"])
    report["config"] = configure(browser)
    action_start = browser.ev("JSON.parse(window.xlqy_action_history(0)).latest")
    transport_start = browser.ev("JSON.parse(window.xlqy_transport_history(0)).latest")
    RESOURCES.start(browser)
    report["assistant_started"] = True
    report["run_id"] = browser.ev(S + ".run_id")
    assert type(report["run_id"]) is int and report["run_id"] > 0
    prefix = f"debug-pickup/{player}/"
    for _ in range(2):
        RESOURCES.clock(browser, backend, "advance", 1_000)
        if browser.ev(S + ".target_entity_id") == HERB_ID:
            break
    else:
        raise AssertionError("Assistant never cached the focused source herb")
    report["snapshots"]["cached"] = snapshot(browser, prefix)
    assert not report["snapshots"]["cached"]["ground"]
    if source_distance(report["snapshots"]["cached"]["player_point"],
                       report["snapshots"]["cached"]["herb"]["point"]) <= 100:
        raise FixtureGeometryError("player moved into harvest range before late fixture")
    if max(abs(actual - staged) for actual, staged in zip(
            report["snapshots"]["cached"]["player_point"],
            report["placement"]["stage_actual"], strict=True)) > 2:
        raise FixtureGeometryError("resource pursuit moved player away from planned pickup corner")
    batch = int(uuid.uuid4().hex[:7], 16) + 1
    report["late_fixture"] = arrange_late_pickup(backend, player, batch)
    prefix = f"debug-pickup/{player}/{batch}/"
    drop_id = prefix + "0"
    report["drop_id"] = drop_id
    browser.wait(R + ".entities.some(e=>e.id===" + json.dumps(drop_id) + ")")
    drop = browser.ev(R + ".entities.find(e=>e.id===" + json.dumps(drop_id) + ")")
    expected_drop = [report["snapshots"]["cached"]["player_point"][0] - 200,
                     report["snapshots"]["cached"]["player_point"][1] - 100]
    if [drop["world_x"], drop["world_y"]] != expected_drop:
        raise FixtureGeometryError(
            f"pickup fixture did not select the NW source corner: {drop}, expected {expected_drop}"
        )
    report["late_fixture"]["expected_ore_point"] = expected_drop
    observed_pickup = False
    for _ in range(MAX_STEPS):
        RESOURCES.clock(browser, backend, "advance", 1_000)
        current = snapshot(browser, prefix)
        report["steps"].append({"target_id": current["target_id"],
                                "player_point": current["player_point"],
                                "iron": current["inventory"].get(ITEM_NAME, 0)})
        if current["target_id"] == drop_id and not observed_pickup:
            report["snapshots"]["pickup"] = current
            observed_pickup = True
        if current["inventory"].get(ITEM_NAME, 0) >= (
            report["snapshots"]["cached"]["inventory"].get(ITEM_NAME, 0) + ITEM_QUANTITY
        ):
            break
    else:
        raise AssertionError("late item was not picked up through ordinary gameplay")
    assert observed_pickup, report["steps"]
    for _ in range(MAX_STEPS):
        RESOURCES.clock(browser, backend, "advance", 1_000)
        current = snapshot(browser, prefix)
        report["steps"].append({"target_id": current["target_id"],
                                "player_point": current["player_point"],
                                "iron": current["inventory"].get(ITEM_NAME, 0)})
        if current["target_id"] == HERB_ID:
            report["snapshots"]["resumed"] = current
            break
    else:
        raise AssertionError("Assistant did not resume the original herb")
    if source_distance(current["player_point"], current["alternative"]["point"]) >= (
        source_distance(current["player_point"], current["herb"]["point"])
    ):
        raise FixtureGeometryError("corner pickup did not make alternative resource closer")
    report["history"] = history(browser, action_start, transport_start)
    report["checks"] = assess(report)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--server-binary", type=Path, required=True)
    parser.add_argument("--existing-account", help="reuse a clean Art character from an earlier geometry-only run")
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.existing_account and (
        len(args.existing_account) != 10 or not args.existing_account.startswith("pr")
        or any(character not in "0123456789abcdef" for character in args.existing_account[2:])
    ):
        raise ValueError("existing account must be the runner's pr + eight hex identifier")
    url, backend = validate_urls(args.url, args.backend_url)
    for name in ("server_binary", "work_dir", "out"):
        setattr(args, name, getattr(args, name).resolve())
    assert args.server_binary.is_file()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve prior evidence"
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    report: dict = {
        "status": "running", "browser_e2e": False,
        "account": args.existing_account or "pr" + uuid.uuid4().hex[:8],
        "reuse_existing_account": bool(args.existing_account),
        "server_binary": str(args.server_binary),
        "server_binary_sha256": sha256(args.server_binary),
        "snapshots": {}, "steps": [], "clock_paused": False, "assistant_started": False,
    }
    browser = GameBrowser(args.work_dir)
    opened = False
    try:
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        report["chrome_status"] = subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True
        ).stdout.strip()
        browser.pw("open", url)
        opened = True
        run(browser, backend, report)
        report.update(status="passed", browser_e2e=True)
    except FixtureUnavailable as error:
        report.update(status="fixture_unavailable", browser_e2e=False, error=str(error))
        raise
    except FixtureGeometryError as error:
        report.update(status="fixture_geometry_failed", browser_e2e=False, error=str(error))
        raise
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
        if report["assistant_started"]:
            try:
                RESOURCES.stop(browser)
            except Exception as error:  # noqa: BLE001
                report["cleanup_error"] = repr(error)
        if report["clock_paused"]:
            try:
                RESOURCES.clock(browser, backend, "resume")
            except Exception as error:  # noqa: BLE001
                report["clock_cleanup_error"] = repr(error)
        RESOURCES.dump(args.out / "report.json", report)
        if opened:
            try:
                browser.pw("close")
            except Exception:  # noqa: BLE001
                pass
        print(json.dumps({"status": report["status"], "browser_e2e": report["browser_e2e"]}))


if __name__ == "__main__":
    main()
