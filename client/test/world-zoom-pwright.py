#!/usr/bin/env python3
"""画面缩放 (world zoom) and the redesigned 系统设置 in a real browser.

Driven by ``server/crates/server/tests/world_zoom_pwright_e2e.rs`` against a
local test-world server (the movement-interrupts fixture in 杭州城):

1. a fresh non-debug page with no stored options opens at the 70% default and
   stores no ``world_zoom`` line; an unversioned (v1) ``world_zoom=80`` file
   follows the 70% default while a v1 ``world_zoom=90`` choice is kept;
2. a ``debug-simulation=1`` page starts at the source 100% view; walk 移动甲
   so the observer player stands ~500 px to the side, beyond the 100% edge;
3. open 系统设置 (Alt+O), check the sheet lists every option inside it, click
   画面 -> 70% with the real pointer: zoom 0.7, stored ``world_zoom=70``;
4. at 70%, then at 60% and 50%: every actor in the new view ring (beyond the
   previous step's edge) is drawn as a sprite, the map textures in view load,
   a ground click walks to the world point under the cursor and a talk-NPC
   click opens its dialogue; at 70% and 50% a long 寻路 route (the
   NavigateNpc / minimap entry, ``request_walk_path``) is sampled every
   animation frame: the hero stays within 4 source px of the view centre and
   the view never re-centres in a jump (design decision 39);
5. frame time and drawn map objects at 80% against 50%;
6. reload without ``debug-simulation``: the stored 50% is applied;
7. map edge at 50%: 边缘甲 stands 160 px from the west edge of 杭州城, so the
   camera is clamped and the view reaches 1 440 px east of her; 边缘远 (a
   second browser) stands in that far strip, beyond the player-centred
   1024 x 768 introduction box. Every actor in the strip, 边缘远 included,
   is drawn as a sprite (the server centres the box on the clamped camera).
"""

from __future__ import annotations

import argparse
import json
import math
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

PASSWORD = "dev"
ACCOUNT = "movement-account"
MAIN = "移动甲"
OBSERVER_ACCOUNT = "movement-observer"
OBSERVER = "移动观察"
OBSERVER_AT = (10144, 10420)
AMBASSADOR_AT = (10139, 10201)
CITY = "杭州城"
EDGE_ACCOUNT = "zoom-edge-account"
EDGE_MAIN = "边缘甲"
EDGE_AT = (160, 400)
EDGE_FAR_ACCOUNT = "zoom-edge-far"
EDGE_FAR = "边缘远"
EDGE_FAR_AT = (1440, 400)
# Source SendMapNpc half extents (strict) around the player.
SOURCE_BOX = (1024, 768)
# The observer is 500 px to the east of this stand point: outside the 100%
# view (half width 400), inside the 70% view (half width 571).
STAND_AT = (OBSERVER_AT[0] - 500, OBSERVER_AT[1])
R = "JSON.parse(window.xlqy_render())"
ARRIVAL_BUDGET_S = 40.0
POINTER_ARRIVAL_TOLERANCE = 48.0
SAFE_PLANE = (40.0, 60.0, 620.0, 470.0)


def dump(path: Path, value: object) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def page_url(options, account: str, character: str, debug: bool = True) -> str:
    query = {
        "locale": "zh",
        "asset-base": options.asset_base.rstrip("/"),
        "ws-url": options.ws_url,
        "server-http-base": options.backend_url.rstrip("/"),
        "account": account,
        "password": PASSWORD,
        "char": character,
    }
    query.update({"debug-simulation": "1"} if debug else {"render-report": "1"})
    return options.base_url.rstrip("/") + "/?" + urlencode(query)


def render(browser: GameBrowser) -> dict:
    return browser.ev(R)


def distance(a, b) -> float:
    return math.hypot(a[0] - b[0], a[1] - b[1])


def wait_game(browser: GameBrowser, name: str) -> None:
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R
        + ";return s.screen==='Game'&&r.hud?.name===" + json.dumps(name, ensure_ascii=False)
        + "&&r.map.name===" + json.dumps(CITY, ensure_ascii=False) + "&&r.map.ready;})()"
    )
    browser.activate()
    browser.ready()


def camera(view: dict) -> tuple[float, float, float]:
    cam = view["camera"]
    return cam["x"], cam["y"], cam["world_zoom"]


def world_to_plane(view: dict, at) -> tuple[float, float]:
    cx, cy, zoom = camera(view)
    return 400 + (at[0] - cx) * zoom, 300 + (at[1] - cy) * zoom


def plane_to_page(browser: GameBrowser, x: float, y: float) -> tuple[int, int]:
    return tuple(browser.ev(
        "(()=>{const c=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(c.width/800,c.height/600);"
        f"return [Math.round(c.left+(c.width-800*s)/2+{x}*s),"
        f"Math.round(c.top+(c.height-600*s)/2+{y}*s)];}})()"
    ))


def in_safe_plane(point) -> bool:
    return SAFE_PLANE[0] <= point[0] <= SAFE_PLANE[2] and SAFE_PLANE[1] <= point[1] <= SAFE_PLANE[3]


def screenshot(browser: GameBrowser, out: Path, name: str) -> str:
    path = out / f"{name}.png"
    browser.pw("screenshot", "--filename", str(path))
    return str(path)


def settle(browser: GameBrowser, target, tolerance: float) -> dict:
    started = time.monotonic()
    player = render(browser)["player"]
    while time.monotonic() - started < ARRIVAL_BUDGET_S:
        time.sleep(0.25)
        player = render(browser)["player"]
        idle = not (player["moving"] or player["run_active"] or player["path_waiting"]
                    or player["waypoints_remaining"])
        if idle and distance(player["confirmed"], target) <= tolerance:
            break
    return {
        "target": list(target),
        "confirmed": player["confirmed"],
        "distance": round(distance(player["confirmed"], target), 1),
        "arrived": distance(player["confirmed"], target) <= tolerance,
        "elapsed_s": round(time.monotonic() - started, 2),
    }


def entity_ring(view: dict, inner_zoom: float) -> dict:
    """Actors the current view shows that lie beyond the `inner_zoom` edge."""
    cx, cy, zoom = camera(view)
    half = (400 / zoom, 300 / zoom)
    inner = (400 / inner_zoom, 300 / inner_zoom)
    ring = [
        {"id": e["id"], "name": e["name"], "kind": e["kind"], "dx": e["world_x"] - cx,
         "dy": e["world_y"] - cy, "rendered_as": e["rendered_as"]}
        for e in view["entities"]
        if abs(e["world_x"] - cx) <= half[0] and abs(e["world_y"] - cy) <= half[1]
        and (abs(e["world_x"] - cx) > inner[0] or abs(e["world_y"] - cy) > inner[1])
    ]
    return {"half_extents": half, "inner_half_extents": inner, "count": len(ring), "actors": ring}


def wait_ring_sprites(browser: GameBrowser, inner_zoom: float, budget_s: float = 20.0) -> dict:
    """The ring once every actor in it is drawn as a sprite (or the budget ends)."""
    started = time.monotonic()
    ring = entity_ring(render(browser), inner_zoom)
    while time.monotonic() - started < budget_s:
        if ring["count"] and all(a["rendered_as"] == "sprite" for a in ring["actors"]):
            break
        time.sleep(0.5)
        ring = entity_ring(render(browser), inner_zoom)
    ring["elapsed_s"] = round(time.monotonic() - started, 2)
    return ring


def wait_map_textures(browser: GameBrowser, budget_s: float = 30.0) -> dict:
    """Map textures in the zoomed view finish loading (none failed/missing)."""
    started = time.monotonic()
    while True:
        textures = render(browser)["map"]["textures"]
        done = textures["loading"] == 0 and textures["not_loaded"] == 0
        if done or time.monotonic() - started > budget_s:
            return {**textures, "settled": done and textures["failed"] == 0,
                    "elapsed_s": round(time.monotonic() - started, 2)}
        time.sleep(0.5)


def far_strip(view: dict, player) -> dict:
    """Actors inside the view but outside the player-centred source box."""
    cx, cy, zoom = camera(view)
    half = (400 / zoom, 300 / zoom)
    strip = [
        {"id": e["id"], "name": e["name"], "kind": e["kind"], "x": e["world_x"],
         "y": e["world_y"], "rendered_as": e["rendered_as"]}
        for e in view["entities"]
        if abs(e["world_x"] - cx) <= half[0] and abs(e["world_y"] - cy) <= half[1]
        and (abs(e["world_x"] - player[0]) >= SOURCE_BOX[0]
             or abs(e["world_y"] - player[1]) >= SOURCE_BOX[1])
    ]
    return {"camera": [cx, cy, zoom], "player": list(player), "count": len(strip), "actors": strip}


def wait_far_strip(browser: GameBrowser, player, budget_s: float = 20.0) -> dict:
    """The far strip once 边缘远 is in it and every actor there is a sprite."""
    started = time.monotonic()
    strip = far_strip(render(browser), player)
    while time.monotonic() - started < budget_s:
        if any(a["name"] == EDGE_FAR for a in strip["actors"]) and all(
                a["rendered_as"] == "sprite" for a in strip["actors"]):
            break
        time.sleep(0.5)
        strip = far_strip(render(browser), player)
    strip["elapsed_s"] = round(time.monotonic() - started, 2)
    return strip


def map_edge_strip(options, main: GameBrowser, observer: GameBrowser, evidence: dict,
                   checks: dict) -> None:
    """At 50% next to the west edge, actors in the clamped view's far strip."""
    # A hidden tab does not run its frame loop: bring each one forward
    # before waiting for it to enter the game.
    observer.pw("goto", page_url(options, EDGE_FAR_ACCOUNT, EDGE_FAR, debug=False))
    observer.activate()
    wait_game(observer, EDGE_FAR)
    main.pw("goto", page_url(options, EDGE_ACCOUNT, EDGE_MAIN, debug=False))
    main.activate()
    wait_game(main, EDGE_MAIN)
    view = render(main)
    player = view["player"]["confirmed"]
    cx, cy, zoom = camera(view)
    evidence["edge_camera"] = view["camera"]
    evidence["edge_player"] = player
    checks["edge_page_opens_at_50"] = abs(zoom - 0.5) < 1e-3
    # Clamped: the view's west edge is the map edge, 640 px west of centring.
    checks["edge_camera_is_clamped"] = (abs(cx - 800) <= 1 and abs(cy - 600) <= 1
                                        and distance(player, EDGE_AT) <= 24)
    strip = wait_far_strip(main, player)
    evidence["edge_far_strip"] = strip
    far = next((a for a in strip["actors"] if a["name"] == EDGE_FAR), None)
    checks["edge_far_player_is_beyond_the_source_box"] = bool(far) and (
        abs(far["x"] - player[0]) >= SOURCE_BOX[0])
    checks["edge_far_strip_actors_drawn"] = bool(far) and all(
        a["rendered_as"] == "sprite" for a in strip["actors"])
    evidence["screenshot_edge_50"] = screenshot(main, options.out, "edge-50")


def choose_zoom(browser: GameBrowser, percent: int) -> str:
    """Click 画面缩放 -> `percent` with the real pointer; return the stored options."""
    browser.pw("press", "Alt+o")
    browser.wait(f"JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='system.zoom.{percent}')")
    browser.click(f"system.zoom.{percent}")
    browser.wait(f"Math.abs(JSON.parse(window.xlqy_render()).camera.world_zoom-{percent / 100})<1e-3")
    stored = browser.ev("localStorage.getItem('xlqy.options')||''")
    browser.click("window.System.close")
    time.sleep(0.6)
    return stored


FRAME_SAMPLE_JS = """(async()=>{const d=[];let last=performance.now();
const end=last+4000;await new Promise(done=>{const tick=t=>{d.push(t-last);last=t;
if(t<end)requestAnimationFrame(tick);else done();};requestAnimationFrame(tick);});
d.shift();d.sort((a,b)=>a-b);const at=q=>d[Math.min(d.length-1,Math.floor(q*d.length))];
return {frames:d.length,mean_ms:d.reduce((a,b)=>a+b,0)/d.length,p50_ms:at(0.5),
p95_ms:at(0.95),max_ms:d[d.length-1]};})()"""


def frame_sample(browser: GameBrowser) -> dict:
    """Four seconds of requestAnimationFrame deltas plus the drawn map objects."""
    browser.activate()
    sample = browser.ev(FRAME_SAMPLE_JS)
    view = render(browser)
    sample.update(
        world_zoom=view["camera"]["world_zoom"],
        visible_ground_objects=view["map"]["visible_ground_objects"],
        visible_scene_objects=view["map"]["visible_scene_objects"],
        map_textures_loaded=view["map"]["textures"]["loaded"],
        entities=len(view["entities"]),
    )
    return {k: round(v, 2) if isinstance(v, float) else v for k, v in sample.items()}


def click_ground(browser: GameBrowser, label: str, evidence: dict) -> bool:
    """Ground click 300 world px west / 150 north of the camera at the current zoom."""
    view = render(browser)
    cx, cy, zoom = camera(view)
    target = (cx - 300, cy - 150)
    spot = world_to_plane(view, target)
    page = plane_to_page(browser, *spot)
    browser.activate()
    browser.pw("click-at", str(page[0]), str(page[1]))
    cell = ((target[0] // 64) * 64 + 32, (target[1] // 32) * 32 + 16)
    walk = settle(browser, cell, POINTER_ARRIVAL_TOLERANCE)
    walk.update({"plane": spot, "page": page, "zoom": zoom, "cell": cell})
    evidence[f"ground_click_{label}"] = walk
    return walk["arrived"]


# 自动寻路 follow (design decision 39): every animation frame of a long
# multi-point route, the hero's offset from the view centre on the source
# plane. The page reads the render report once per requestAnimationFrame.
FOLLOW_SAMPLE_JS = """(async()=>{const s=[];const end=performance.now()+%d;
await new Promise(done=>{const tick=t=>{const r=JSON.parse(window.xlqy_render()),c=r.camera;
s.push([t,c.player_x,c.player_y,c.x,c.y,c.world_zoom,r.player.moving?1:0]);
if(t<end)requestAnimationFrame(tick);else done();};requestAnimationFrame(tick);});return s;})()"""
FOLLOW_ROUTE = (STAND_AT[0] - 640, STAND_AT[1] + 420)
# Source-plane pixels: the hero stays on the view centre while it walks.
FOLLOW_CENTRED_PX = 4.0


def follow_route(browser: GameBrowser, label: str, evidence: dict, checks: dict) -> None:
    """Walk a long route at the current zoom and sample the follow per frame."""
    browser.activate()
    start = render(browser)["player"]["confirmed"]
    browser.ev("window.xlqy_cmd(" + json.dumps(f"walk {FOLLOW_ROUTE[0]} {FOLLOW_ROUTE[1]}")
               + ");true")
    samples = browser.ev(FOLLOW_SAMPLE_JS % 6000)
    offsets = [math.hypot((px - cx) * z, (py - cy) * z) for _, px, py, cx, cy, z, _ in samples]
    moving = [o for o, row in zip(offsets, samples) if row[6]]
    jumps = [abs(b - a) for a, b in zip(offsets, offsets[1:])]
    arrival = settle(browser, FOLLOW_ROUTE, 48.0)
    view = render(browser)
    cam = view["camera"]
    settled = math.hypot((cam["player_x"] - cam["x"]) * cam["world_zoom"],
                         (cam["player_y"] - cam["y"]) * cam["world_zoom"])
    evidence[f"follow_{label}"] = {
        "start": start, "route_to": list(FOLLOW_ROUTE), "frames": len(samples),
        "moving_frames": len(moving), "worst_moving_offset_px": round(max(moving, default=0.0), 2),
        "worst_frame_jump_px": round(max(jumps, default=0.0), 2),
        "settled_offset_px": round(settled, 2), "arrival": arrival,
        "first_frames": [[round(v, 1) for v in row] for row in samples[:8]],
    }
    checks[f"follow_route_walks_at_{label}"] = len(moving) > 60 and arrival["arrived"]
    checks[f"follow_keeps_the_hero_centred_at_{label}"] = (
        bool(moving) and max(moving) <= FOLLOW_CENTRED_PX)
    checks[f"follow_never_recentres_in_a_jump_at_{label}"] = max(jumps, default=0.0) <= FOLLOW_CENTRED_PX
    checks[f"follow_settles_on_the_hero_at_{label}"] = settled <= 1.0


def click_talk_npc(browser: GameBrowser, out: Path, label: str, inner_zoom: float,
                   evidence: dict, checks: dict) -> None:
    """Click the talk NPC on screen nearest the centre, preferring one only this
    zoom shows (beyond the `inner_zoom` edge); its dialogue must open."""
    view = render(browser)
    cx, cy, zoom = camera(view)
    inner = (400 / inner_zoom, 300 / inner_zoom)
    talkers = []
    for e in view["entities"]:
        if e["kind"] != "npc" or e["interaction"] != "talk":
            continue
        point = world_to_plane(view, (e["world_x"], e["world_y"] - 30 * min(1.0, 0.7 / zoom)))
        if in_safe_plane(point):
            beyond = abs(e["world_x"] - cx) > inner[0] or abs(e["world_y"] - 30 - cy) > inner[1]
            talkers.append((not beyond, distance(point, (400, 300)), e, point))
    talkers.sort(key=lambda row: (row[0], row[1]))
    evidence[f"talk_candidates_{label}"] = [(t[2]["name"], t[3], not t[0]) for t in talkers[:6]]
    checks[f"talk_npc_on_screen_at_{label}"] = bool(talkers)
    if not talkers:
        return
    _, _, npc, point = talkers[0]
    page = plane_to_page(browser, *point)
    browser.activate()
    browser.pw("hover-at", str(page[0]), str(page[1]))
    browser.settle_paint()
    browser.pw("click-at", str(page[0]), str(page[1]))
    started = time.monotonic()
    dialogue = None
    while time.monotonic() - started < 40:
        dialogue = render(browser).get("dialogue")
        if dialogue:
            break
        time.sleep(0.25)
    evidence[f"npc_click_{label}"] = {
        "npc": npc["name"], "id": npc["id"], "plane": point, "page": page,
        "beyond_inner_view": not talkers[0][0], "speaker": (dialogue or {}).get("speaker"),
        "options": (dialogue or {}).get("options"),
    }
    evidence[f"screenshot_dialogue_{label}"] = screenshot(browser, out, f"npc-dialogue-{label}")
    checks[f"npc_click_opens_its_dialogue_at_{label}"] = bool(dialogue)
    checks[f"clicked_npc_is_beyond_the_inner_view_at_{label}"] = not talkers[0][0]
    close_dialogue(browser)
    checks[f"npc_dialogue_closes_at_{label}"] = render(browser).get("dialogue") is None


def close_dialogue(browser: GameBrowser) -> None:
    """End the NPC dialogue with real pointer clicks: a menu's own 取消, or
    继续 through a talk NPC's lines (source Talk nodes ignore Escape)."""
    for _ in range(12):
        if render(browser).get("dialogue") is None:
            return
        for control in ("dialogue.table.cancel", "dialogue.continue"):
            if browser.ev("JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==="
                          + json.dumps(control) + "&&n.rect)"):
                browser.click(control)
                break
        else:
            browser.pw("press", "Escape")
        time.sleep(0.6)


def stored_zoom_cases(options, main: GameBrowser, evidence: dict, checks: dict) -> None:
    """The default for a fresh device and the unversioned-file migration."""
    cases = [
        ("fresh", None, 0.7),
        ("legacy_v1_eighty", "opt.3=1\nscreen_mode=windowed\nworld_zoom=80\n", 0.7),
        ("legacy_v1_ninety", "opt.3=1\nscreen_mode=windowed\nworld_zoom=90\n", 0.9),
    ]
    main.pw("open", page_url(options, ACCOUNT, MAIN, debug=False))
    # `open` can return while the new tab still shows its initial blank
    # document, whose opaque origin refuses localStorage (SecurityError).
    main.wait("location.protocol.startsWith('http')&&document.readyState!=='loading'")
    for name, stored, expected in cases:
        if stored is None:
            main.ev("localStorage.removeItem('xlqy.options');true")
        else:
            main.ev("localStorage.setItem('xlqy.options'," + json.dumps(stored) + ");true")
        main.pw("goto", page_url(options, ACCOUNT, MAIN, debug=False))
        wait_game(main, MAIN)
        zoom = render(main)["camera"]["world_zoom"]
        after = main.ev("localStorage.getItem('xlqy.options')")
        evidence[f"stored_{name}"] = {"stored": stored, "zoom": zoom, "after": after}
        checks[f"{name}_opens_at_{round(expected * 100)}"] = abs(zoom - expected) < 1e-3
        if stored is None:
            # Nothing was chosen, so nothing about the zoom is stored.
            checks["fresh_device_stores_no_zoom"] = "world_zoom=" not in (after or "")
    main.pw("close")


def run(options, main: GameBrowser, observer: GameBrowser, evidence: dict) -> dict[str, bool]:
    checks: dict[str, bool] = {}
    # 1. Defaults and migration on a device with no (or an old) options file.
    stored_zoom_cases(options, main, evidence, checks)

    observer.pw("open", page_url(options, OBSERVER_ACCOUNT, OBSERVER))
    wait_game(observer, OBSERVER)
    main.pw("open", page_url(options, ACCOUNT, MAIN))
    wait_game(main, MAIN)
    view = render(main)
    evidence["start_camera"] = view["camera"]
    checks["debug_page_starts_at_100"] = view["camera"]["world_zoom"] == 1.0

    # 2. Stand 500 px west of the observer.
    main.ev("window.xlqy_cmd(" + json.dumps(f"walk {STAND_AT[0]} {STAND_AT[1]}") + ");true")
    evidence["stand"] = settle(main, STAND_AT, 24.0)
    main.activate()
    view = render(main)
    obs = next((e for e in view["entities"] if e["name"] == OBSERVER), None)
    evidence["observer_at_100"] = obs and {
        "plane": world_to_plane(view, (obs["world_x"], obs["world_y"])), "camera": view["camera"]}
    checks["observer_beyond_100_view"] = bool(obs) and not (
        0 <= world_to_plane(view, (obs["world_x"], obs["world_y"]))[0] <= 800)
    evidence["screenshot_100"] = screenshot(main, options.out, "zoom-100")

    # 3. 系统设置 -> 画面: every step is offered inside the sheet.
    main.pw("press", "Alt+o")
    main.wait("JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==='system.zoom.50')")
    nodes = main.ev(
        "JSON.parse(window.xlqy_render()).ui_trace.nodes.filter(n=>n.parent_id==='window.System')"
        ".map(n=>({id:n.id,rect:n.rect}))"
    )
    sheet = main.ev(
        "JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==='window.System').rect"
    )
    outside = [n["id"] for n in nodes if not (
        n["rect"]["x"] >= sheet["x"] and n["rect"]["y"] >= sheet["y"]
        and n["rect"]["x"] + n["rect"]["width"] <= sheet["x"] + sheet["width"]
        and n["rect"]["y"] + n["rect"]["height"] <= sheet["y"] + sheet["height"])]
    evidence["system_nodes"] = len(nodes)
    checks["system_sheet_contains_its_controls"] = not outside and len(nodes) > 10
    steps = [f"system.zoom.{p}" for p in (100, 90, 80, 70, 60, 50)]
    checks["system_offers_every_zoom_step"] = all(any(n["id"] == s for n in nodes) for s in steps)
    evidence["system_outside"] = outside
    evidence["screenshot_system"] = screenshot(main, options.out, "system-settings")
    main.click("window.System.close")
    time.sleep(0.6)

    # 4. 70%, then 60% and 50%: each step's new ring, textures and clicks.
    # Each ring: actors beyond the edge of a view players already had.
    for percent, inner in ((70, 1.0), (60, 0.8), (50, 0.7)):
        label = str(percent)
        stored = choose_zoom(main, percent)
        evidence[f"stored_options_{label}"] = stored
        checks[f"zoom_click_persists_{label}"] = f"world_zoom={percent}\n" in stored and stored.startswith("version=2\n")
        if percent == 70:
            view = render(main)
            obs = next((e for e in view["entities"] if e["name"] == OBSERVER), None)
            plane = obs and world_to_plane(view, (obs["world_x"], obs["world_y"]))
            evidence["observer_at_70"] = {"plane": plane, "rendered_as": obs and obs["rendered_as"]}
            checks["observer_on_screen_at_70"] = bool(obs) and 0 <= plane[0] <= 800 and obs["rendered_as"] == "sprite"
        ring = wait_ring_sprites(main, inner)
        evidence[f"ring_{label}"] = ring
        checks[f"view_ring_actors_drawn_at_{label}"] = ring["count"] > 0 and all(
            a["rendered_as"] == "sprite" for a in ring["actors"])
        textures = wait_map_textures(main)
        evidence[f"map_textures_{label}"] = textures
        checks[f"map_textures_in_view_load_at_{label}"] = textures["settled"]
        evidence[f"screenshot_{label}"] = screenshot(main, options.out, f"zoom-{label}")
        checks[f"ground_click_walks_to_the_point_under_the_cursor_at_{label}"] = click_ground(
            main, label, evidence)
        if percent in (70, 50):
            follow_route(main, label, evidence, checks)
        # Stand east of the second 活动大使 so it is drawn on the left, beyond
        # the previous step's edge but clear of the HUD. 330 (was 350) source
        # px: since faf2b9cb3 (design decision 39) the view is centred on the
        # hero instead of trailing it by up to the 10 px MoveMap dead zone, and
        # the arrival cell can be 17 px further east, so 350 put the NPC at
        # plane x 38, just outside SAFE_PLANE.
        npc_stand = (AMBASSADOR_AT[0] + round(330 / (percent / 100)), AMBASSADOR_AT[1] + 20)
        main.ev("window.xlqy_cmd(" + json.dumps(f"walk {npc_stand[0]} {npc_stand[1]}") + ");true")
        evidence[f"npc_stand_{label}"] = settle(main, npc_stand, 24.0)
        main.activate()
        time.sleep(1.0)
        click_talk_npc(main, options.out, label, inner, evidence, checks)
        # Back to the observer's side for the next step's ring.
        main.ev("window.xlqy_cmd(" + json.dumps(f"walk {STAND_AT[0]} {STAND_AT[1]}") + ");true")
        evidence[f"restand_{label}"] = settle(main, STAND_AT, 24.0)

    # 5. Frame time and drawn objects: 80% against 50% at the same spot.
    perf = {}
    for percent in (80, 50):
        choose_zoom(main, percent)
        wait_map_textures(main)
        perf[str(percent)] = frame_sample(main)
    evidence["frame_time"] = perf
    checks["fifty_percent_frame_time_stays_playable"] = perf["50"]["p50_ms"] <= max(
        2.0 * perf["80"]["p50_ms"], 34.0)

    # 6. A normal (non-debug) page applies the stored 50%.
    main.pw("goto", page_url(options, ACCOUNT, MAIN, debug=False))
    wait_game(main, MAIN)
    reloaded = render(main)["camera"]
    evidence["reloaded_camera"] = reloaded
    checks["stored_zoom_applies_after_reload"] = abs(reloaded["world_zoom"] - 0.5) < 1e-3
    evidence["screenshot_reloaded"] = screenshot(main, options.out, "reloaded-50")

    # 7. A map edge at 50%: the far strip of the clamped view is populated.
    map_edge_strip(options, main, observer, evidence, checks)
    return checks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    options.out.mkdir(parents=True, exist_ok=True)
    for name in ("main", "observer"):
        (options.work_dir / name).mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    main_browser = GameBrowser(options.work_dir / "main")
    observer = GameBrowser(options.work_dir / "observer")
    report: dict[str, object] = {"scenario": "world-zoom-pwright", "status": "running"}
    evidence: dict[str, object] = {}
    try:
        checks = run(options, main_browser, observer, evidence)
        report.update(checks=checks, passed=all(checks.values()))
        report["status"] = "passed" if report["passed"] else "failed"
    except Exception as error:  # noqa: BLE001 - recorded, then re-raised
        report.update(status="failed", passed=False, error=repr(error))
        raise
    finally:
        report["evidence"] = evidence
        dump(options.out / "report.json", report)
        for browser in (main_browser, observer):
            try:
                browser.pw("close")
            except RuntimeError:
                pass
    if report["status"] != "passed":
        raise SystemExit(f"world zoom checks failed: {json.dumps(report['checks'], ensure_ascii=False)}")


if __name__ == "__main__":
    main()
