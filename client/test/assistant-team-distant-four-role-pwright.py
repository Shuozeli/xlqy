"""Four real Chrome accounts prove source-style distant team Assistant relay.

The offline test-world fixes identity and spawn points. A test-only console
command sends the *normal typed TeamInvite* by name because the original Team
window's invite button deliberately targets only its nearby selection. The
invite acceptance, leave, Assistant controls, and movement transport otherwise
use the ordinary game UI/protocol. No player or motion state is injected.
"""

from __future__ import annotations

import argparse
import hashlib
import http.client
import importlib.util
import json
import subprocess
import time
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


CONTRACT = sibling("assistant-team-distant-four-role-contract.py")
PEER = sibling("assistant-peer-motion-pwright.py")
REPLAY = sibling("assistant-reaffirm-peer-pwright.py")
ROAM, LIVE, CITY, RESOURCES = PEER.ROAM, PEER.LIVE, PEER.CITY, PEER.RESOURCES
R = PEER.R
ROLES = ("owner", "far", "near", "other")
ROOT = Path(__file__).resolve().parents[2]


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def fixture_gate(declaration: Path, provenance: Path, namespace: str) -> dict:
    world = json.loads(declaration.read_text(encoding="utf-8"))
    seeded = json.loads(provenance.read_text(encoding="utf-8"))
    assert world["format"] == "xlqy-test-world"
    assert world["id"] == seeded["world_id"] == "assistant/team-distant-four-role"
    assert world["random_seed"] == seeded["random_seed"] == 0
    assert world["clock"] == seeded["clock"] == {
        "kind": "controlled", "unix_ms": 1787788800000,
    }
    assert seeded["declaration_sha256"] == sha256(declaration)
    assert seeded["storage_namespace"] == namespace
    assert len(world["accounts"]) == seeded["resolved"]["character_count"] == 4
    assert len(seeded["initial_player_revisions"]) == 4
    assert len({account["id"] for account in world["accounts"]}) == 4
    players = {}
    for role, account in zip(ROLES, world["accounts"], strict=True):
        assert account["password"] == {"kind": "test-default"}
        # The actual Web login TextEdit has a 30-character hard limit. The
        # seeder intentionally accepts longer IDs, so gate this before Chrome.
        assert 1 <= len(account["id"]) <= 30
        assert len(account["characters"]) == 1
        character = account["characters"][0]
        assert character["archetype"] == "fresh-character"
        assert character["profession"] == "taoist"
        assert character["gender"] == "female"
        assert character["level"] == 80 and character["ascension"] == 3
        location = character["location"]
        players[role] = {
            "account": account["id"], "name": character["name"],
            "map": location["map"], "point": [location["x"], location["y"]],
        }
    assert len({entry["name"] for entry in players.values()}) == 4
    assert all(players[role]["map"] == CITY.MAP_NAME for role in ROLES[:3])
    assert players["other"]["map"] == CONTRACT.OTHER_MAP
    city = LIVE.source_map()
    assert all(LIVE.passable(city, players[role]["point"]) for role in ROLES[:3])
    assert players["near"]["point"][0] - players["owner"]["point"][0] == 64
    far, owner = players["far"]["point"], players["owner"]["point"]
    assert far[0] - owner[0] >= CONTRACT.SOURCE_VIEW[0]
    assert far[1] - owner[1] >= CONTRACT.SOURCE_VIEW[1]
    refresh_destination = [far[0] + 592, far[1]]
    assert all(LIVE.passable(city, [x, far[1]])
               for x in range(far[0], refresh_destination[0] + 1, 32))
    assert LIVE.passable(city, refresh_destination)
    maps = json.loads((ROOT / "data/maps/obstacles/catalogue.json").read_text())
    other = next(entry for entry in maps["maps"] if entry["name"] == CONTRACT.OTHER_MAP)
    raw = (ROOT / "data/maps" / other["file"]).read_bytes()
    point = players["other"]["point"]
    at = 2 * ((point[1] // 32) * other["cols"] + point[0] // 64)
    assert int.from_bytes(raw[at:at + 2], "little") == 0
    return {
        "declaration_sha256": seeded["declaration_sha256"],
        "provenance_sha256": sha256(provenance), "namespace": namespace,
        "build_identity": seeded["build_identity"],
        "world_id": world["id"], "clock": world["clock"],
        "players": players, "city_obstacle_sha256": sha256(ROOT / "data/maps" / city["row"]["file"]),
        "other_obstacle_sha256": sha256(ROOT / "data/maps" / other["file"]),
        "source_view": list(CONTRACT.SOURCE_VIEW),
        "source_refresh": list(CONTRACT.SOURCE_REFRESH),
        "refresh_destination": refresh_destination,
    }


def compact_view(browser: GameBrowser) -> dict:
    PEER.select(browser)
    return browser.ev("""(()=>{const r=JSON.parse(window.xlqy_render());
      const a=r.actor_sprites,t=r.window?.team;
      return {map:r.map_name,point:r.player.confirmed,player_name:r.player.name,
       player_drawn:r.player.sprite_drawn,assets_loaded:r.map.ready&&
        r.map.background.ready&&r.map.background.failed===0&&r.map.textures.failed===0&&
        a.failed===0&&a.loading===0&&a.not_loaded===0&&a.loaded===r.actor_count,
       team:(t?.members??[]).map(m=>m.name),
       players:r.entities.filter(e=>e.kind==='player').map(e=>({
         id:e.id,name:e.name,kind:e.kind,world_x:e.world_x,world_y:e.world_y,
         has_sprite:e.has_sprite,rendered_as:e.rendered_as,
         frame_url:e.frame_url,texture_url:e.texture_url,
       render_intent:e.render_intent}))};})()""")


def assistant_runtime(browser: GameBrowser) -> dict:
    PEER.select(browser)
    return browser.ev("(()=>{const r=JSON.parse(window.xlqy_render());return "
                      "{status:r.assistant_status_ui,timeline:r.timeline,"
                      "server_motion:r.player.server_motion,"
                      "confirmed:r.player.confirmed,last_action:r.last_action};})()")


def wait_active(browser: GameBrowser, expression: str) -> None:
    """A hidden Bevy tab may not apply queued packets until foregrounded."""
    PEER.select(browser)
    browser.wait(expression)


def screenshot_active(browser: GameBrowser, path: Path) -> None:
    PEER.select(browser)
    browser.pw("screenshot", "--filename", str(path))


def boot_diagnostic(browser: GameBrowser, screenshot: Path) -> dict:
    """Record diagnostics even when the WASM runtime never installed xlqy_render."""
    result: dict = {"screenshot": str(screenshot)}
    try:
        screenshot_active(browser, screenshot)
    except Exception as error:  # noqa: BLE001
        result["screenshot_error"] = repr(error)
    try:
        PEER.select(browser)
        result["page"] = browser.ev("""(()=>({
          document_ready:document.readyState,visibility:document.visibilityState,
          title:document.title,boot_text:document.querySelector('#boot')?.textContent??null,
          xlqy_ready:window.xlqy_ready===true,
          render_type:typeof window.xlqy_render,
          session_type:typeof window.xlqy_session_state,
          errors:window.__xlqy_boot_errors??[],
          resources:performance.getEntriesByType('resource')
            .filter(e=>/\\.(js|wasm)(?:\\?|$)/.test(e.name))
            .map(e=>({name:e.name,status:e.responseStatus??null,
              duration:e.duration,transfer_size:e.transferSize,
              decoded_size:e.decodedBodySize}))
        }))()""")
    except Exception as error:  # noqa: BLE001
        result["page_error"] = repr(error)
    for suffix in (".js", ".wasm"):
        try:
            PEER.select(browser)
            result["network_" + suffix[1:]] = browser.pw(
                "network-list", "--filter", suffix)[:12_000]
        except Exception as error:  # noqa: BLE001
            result["network_" + suffix[1:] + "_error"] = repr(error)
    return result


def definite_boot_failure(diagnostic: dict) -> bool:
    page = diagnostic.get("page") or {}
    errors = page.get("errors") or []
    for row in errors:
        kind, source = row.get("kind"), row.get("source", "")
        if kind in ("javascript", "unhandled-rejection"):
            return True
        if kind == "resource" and (".js" in source or ".wasm" in source):
            return True
    return any((row.get("status") or 0) >= 400 for row in page.get("resources", []))


def login_seeded_with_boot_diagnostics(browser: GameBrowser, url: str,
                                       account: str, name: str, role: str,
                                       report: dict, out: Path) -> dict:
    """Normal UI login; a cold tab gets one retry only after diagnostics."""
    browser.pw("open", url)
    PEER.select(browser)
    browser.ev("""(()=>{
      window.__xlqy_boot_errors=[];
      window.addEventListener('error',e=>{
        window.__xlqy_boot_errors.push(e.message
          ? {kind:'javascript',message:String(e.message),source:String(e.filename??'')}
          : {kind:'resource',source:String(e.target?.src??e.target?.href??'')});
      },true);
      window.addEventListener('unhandledrejection',e=>{
        window.__xlqy_boot_errors.push({kind:'unhandled-rejection',
          message:String(e.reason??'unknown')});
      });return true;
    })()""")
    for attempt in (1, 2):
        report.setdefault("boot_attempts", {})[role] = attempt
        try:
            wait_active(browser, "window.xlqy_ready===true&&document.visibilityState==='visible'")
            break
        except RuntimeError:
            diagnostic = boot_diagnostic(
                browser, out / f"boot-timeout-{role}-attempt{attempt}.png")
            report.setdefault("boot_diagnostics", {}).setdefault(role, []).append(diagnostic)
            if definite_boot_failure(diagnostic) or attempt == 2:
                raise
    websocket = browser.websocket_preflight()
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "play")):
        browser.click("session.login." + field)
        for character in value:
            browser.pw("press", character)
    browser.click("session.login.submit")
    wait_active(browser, "JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.enter")
    wait_active(browser, "JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    observed = browser.ev(R + ".player.name")
    assert observed == name, (observed, name)
    return websocket


def open_team(browser: GameBrowser) -> None:
    PEER.select(browser)
    if "Team" not in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        browser.click("hud.action.team")
    wait_active(browser, "JSON.parse(window.xlqy_ui_state()).open.includes('Team')")


def close_team(browser: GameBrowser) -> None:
    PEER.select(browser)
    if "Team" in browser.ev("JSON.parse(window.xlqy_ui_state()).open"):
        browser.click("window.Team.close")
    wait_active(browser, "!JSON.parse(window.xlqy_ui_state()).open.includes('Team')")


def capture(report: dict, browsers: dict[str, GameBrowser], stage: str, out: Path) -> dict:
    views = {role: compact_view(browser) for role, browser in browsers.items()}
    report.setdefault("stage_views", {})[stage] = views
    for role, browser in browsers.items():
        screenshot_active(browser, out / f"{stage}-{role}.png")
    return views


def advance_all(browsers: dict[str, GameBrowser], backend: str, milliseconds: int) -> None:
    before = {}
    for browser in browsers.values():
        PEER.select(browser)
        browser.ev("window.xlqy_time('advance',0);true")
        old = browser.ev(R + ".timeline")
        assert old["paused"] is True
        before[browser] = old["seconds"]
    # Match the already-proven peer-motion harness: publish the authoritative
    # instant before ticking each tab's Assistant and interpolation clock.
    REPLAY.server_clock(backend, "advance", milliseconds)
    for browser in browsers.values():
        PEER.select(browser)
        browser.ev(f"window.xlqy_time('advance',{milliseconds});true")
        expected = before[browser] + milliseconds / 1000
        wait_active(browser, f"Math.abs({R}.timeline.seconds-{expected})<0.0005")


def actor_motion(event: dict, actor_id: str) -> bool:
    return event.get("id") == actor_id and event.get("event") in (
        "motion_plan", "motion_stopped")


def server_phase(backend: str, runner: str) -> dict:
    """Read the source scheduler's debug headers without advancing either clock."""
    url = backend.rstrip("/") + "/debug/simulation/phase?" + urlencode({"runner": runner})
    try:
        with urlopen(Request(url, method="GET"), timeout=15) as response:
            return {"http_status": response.status,
                    "headers": {key.lower(): value for key, value in response.headers.items()
                                if key.lower().startswith("x-xlqy-debug-phase-")}}
    except HTTPError as error:
        return {"http_status": error.code, "body": error.read().decode("utf-8", "replace")}


def origin_preflight(page_url: str, backend_url: str) -> dict:
    """Fail before Chrome if the isolated server rejects this site's Origin."""
    page, backend = urlsplit(page_url), urlsplit(backend_url)
    assert page.scheme == backend.scheme == "http"
    assert page.hostname == backend.hostname and page.port != backend.port
    origin = f"{page.scheme}://{page.netloc}"
    connection = http.client.HTTPConnection(backend.hostname, backend.port, timeout=10)
    try:
        connection.request("GET", "/ws", headers={
            "Origin": origin,
            "Connection": "Upgrade",
            "Upgrade": "websocket",
            "Sec-WebSocket-Version": "13",
            "Sec-WebSocket-Key": "dGhlIHNhbXBsZSBub25jZQ==",
        })
        response = connection.getresponse()
        return {"expected_xlqy_web_origins": origin,
                "http_status": response.status,
                "websocket_upgrade": response.getheader("Upgrade")}
    finally:
        connection.close()


def wait_source_poll(backend: str, runner: str) -> dict:
    """Wait for the server's own 100ms poll loop to consume this clock step."""
    deadline = time.monotonic() + 20
    while True:
        phase = server_phase(backend, runner)
        headers = phase.get("headers", {})
        now = int(headers.get("x-xlqy-debug-phase-sim-ms", "-1"))
        last = int(headers.get("x-xlqy-debug-phase-last-assistant-poll-ms", "-1"))
        next_due = int(headers.get("x-xlqy-debug-phase-next-assistant-poll-due-ms", "-1"))
        if phase["http_status"] == 204 and last == now and next_due > now:
            return phase
        if time.monotonic() >= deadline:
            raise AssertionError(f"source Assistant poll did not consume clock step: {phase}")
        time.sleep(0.05)


def drain(report: dict, browsers: dict[str, GameBrowser], cursors: dict[str, int],
          actor_id: str) -> None:
    for role, browser in browsers.items():
        PEER.select(browser)
        batch = PEER.history(browser, cursors[role])
        report["transport_gap"][role] |= batch["gap"]
        cursors[role] = batch["latest"]
        report["events"][role].extend(
            event for event in batch["events"] if actor_motion(event, actor_id))


def record_initial_tick(report: dict, browsers: dict[str, GameBrowser],
                        cursors: dict[str, int], actor_id: str, label: str,
                        backend: str, runner: str) -> None:
    phase = wait_source_poll(backend, runner)
    owner_status = assistant_runtime(browsers["owner"])
    transport = {}
    for role, browser in browsers.items():
        PEER.select(browser)
        batch = browser.ev(f"JSON.parse(window.xlqy_transport_history({cursors[role]}))")
        assert batch["schema_version"] == 1 and batch["latest"] >= cursors[role]
        transport[role] = {
            "cursor_before": cursors[role], "latest": batch["latest"],
            "gap": batch["gap"], "event_count": len(batch["events"]),
            "owner_motion": [event for event in batch["events"]
                             if actor_motion(event, actor_id)],
        }
    report.setdefault("initial_clock_ticks", []).append(
        {"label": label, "owner": owner_status, "transport": transport,
         "server_phase": phase})


def wait_motion_count(report: dict, browsers: dict[str, GameBrowser],
                      cursors: dict[str, int], actor_id: str, count: int) -> None:
    deadline = time.monotonic() + 25
    while True:
        drain(report, browsers, cursors, actor_id)
        if all(len(report["events"][role]) >= count for role in ROLES[:3]):
            return
        if time.monotonic() >= deadline:
            raise AssertionError(f"motion count {count} did not reach all three roles: "
                                 f"{report['events']}")
        time.sleep(0.08)


def followup_blocker(start: list[int], path: dict, busy: set[tuple[int, int]]) -> list[int]:
    grid = LIVE.source_map()
    assert len(path["waypoints"]) >= 5
    for waypoint in path["waypoints"][3:10]:
        if (LIVE.passable(grid, waypoint)
                and LIVE.cell(waypoint) not in busy
                and abs(waypoint[0] - start[0]) < 700
                and abs(waypoint[1] - start[1]) < 500):
            return waypoint
    raise AssertionError("no clear nonterminal waypoint for post-leave stop")


def run(args, report: dict, browsers: dict[str, GameBrowser]) -> None:
    fixture = report["fixture"]["players"]
    actor_id = "entity/player/" + fixture["owner"]["name"]
    far_id = "entity/player/" + fixture["far"]["name"]
    report["actor_id"] = actor_id
    REPLAY.server_clock(args.backend_url, "pause")
    report["paused"] = True
    report["websockets"] = {}
    for role, browser in browsers.items():
        report.setdefault("opened", []).append(role)
        report["websockets"][role] = login_seeded_with_boot_diagnostics(
            browser, args.url, fixture[role]["account"], fixture[role]["name"],
            role, report, args.out)
        PEER.select(browser)
        browser.ev("window.xlqy_time('pause',0);true")
        wait_active(browser, R + ".timeline.paused===true")
    report["baseline"] = capture(report, browsers, "00-before-team", args.out)
    assert not any(player["id"] == far_id
                   for player in report["baseline"]["owner"]["players"])
    assert not any(player["id"] == actor_id
                   for player in report["baseline"]["far"]["players"])

    # Arrange the team through the normal FlatBuffers TeamInvite command.
    # The debug text ingress is only needed to name an off-screen invitee.
    owner, far = browsers["owner"], browsers["far"]
    report["setup_ingress"] = "xlqy_cmd typed TeamInvite by explicit far name"
    PEER.select(owner)
    owner.ev("window.xlqy_cmd(" + json.dumps("teaminvite " + fixture["far"]["name"])
             + ");true")
    PEER.select(far)
    wait_active(far, R + ".window?.message_tip?.kind==='team-invitation'")
    tip = far.ev(R + ".window.message_tip")
    assert tip["actor"] == fixture["owner"]["name"]
    far.click("message-tip.accept")
    for role, browser in browsers.items():
        open_team(browser)
    wait_active(owner, R + ".entities.some(e=>e.id===" + json.dumps(far_id) + ")")
    wait_active(far, R + ".entities.some(e=>e.id===" + json.dumps(actor_id) + ")")
    report["joined"] = capture(report, browsers, "01-team-introduced", args.out)
    assert report["joined"]["owner"]["team"] == [
        fixture["owner"]["name"], fixture["far"]["name"]]
    assert report["joined"]["far"]["team"] == report["joined"]["owner"]["team"]
    close_team(owner)

    report["pre_start_events"] = {}
    report["pre_start_transport_gap"] = {}
    for role, browser in browsers.items():
        PEER.select(browser)
        batch = PEER.history(browser, 0)
        report["pre_start_events"][role] = batch["events"]
        report["pre_start_transport_gap"][role] = batch["gap"]
    report["source_path"] = LIVE.path_request(
        args.backend_url, fixture["owner"]["point"], list(CITY.NON_CITY_SAMPLE))
    report["geometry"] = ROAM.choose_geometry(
        fixture["owner"]["point"],
        owner.ev(R + ".entities"), report["source_path"])
    report["config"] = ROAM.configure_roam_only(owner)
    cursors = {}
    report["events"] = {role: [] for role in ROLES}
    report["transport_gap"] = {role: False for role in ROLES}
    for role, browser in browsers.items():
        PEER.select(browser)
        cursors[role] = PEER.history(browser, 0)["latest"]

    RESOURCES.start(owner)
    report["assistant_started"] = True
    report["assistant_run_id"] = owner.ev(R + ".assistant_status_ui.run_id")
    report["server_phase_after_start"] = server_phase(
        args.backend_url, fixture["owner"]["name"])
    advance_all(browsers, args.backend_url, 1_000)
    record_initial_tick(report, browsers, cursors, actor_id, "first_1000ms",
                        args.backend_url, fixture["owner"]["name"])
    drain(report, browsers, cursors, actor_id)
    assert not report["events"]["owner"]
    advance_all(browsers, args.backend_url, 1_000)
    record_initial_tick(report, browsers, cursors, actor_id, "second_1000ms",
                        args.backend_url, fixture["owner"]["name"])
    drain(report, browsers, cursors, actor_id)
    second_headers = report["initial_clock_ticks"][-1]["server_phase"]["headers"]
    if (not report["events"]["owner"]
            and int(second_headers["x-xlqy-debug-phase-mainloop-counter"]) < 2):
        advance_all(browsers, args.backend_url, 1_000)
        record_initial_tick(report, browsers, cursors, actor_id, "third_1000ms",
                            args.backend_url, fixture["owner"]["name"])
    wait_motion_count(report, browsers, cursors, actor_id, 1)
    report["initial_transport_history"] = {}
    for role in ("far", "near"):
        PEER.select(browsers[role])
        report["initial_transport_history"][role] = PEER.history(browsers[role], 0)
    # At the exact plan-start instant the source route has travelled 0 px.
    # Preserve that observation, then sample an active Bevy frame after one
    # 100 ms source/client clock step. Receiving a packet alone cannot prove
    # that either peer actually selected and loaded the Run sprite.
    immediate_far = compact_view(far)
    immediate_actor = next(player for player in immediate_far["players"]
                           if player["id"] == actor_id)
    report["phase_views"] = {"initial_far_immediate": {
        "owner_motion_state": immediate_actor["render_intent"]["state"],
        "owner_world_position": immediate_actor["render_intent"]["world_position"],
    }}
    advance_all(browsers, args.backend_url, 100)
    report["timeline_after_100ms"] = {
        role: assistant_runtime(browser)["timeline"]
        for role, browser in browsers.items()
    }
    report["transport_after_100ms"] = {}
    for role in ("far", "near"):
        PEER.select(browsers[role])
        report["transport_after_100ms"][role] = PEER.history(browsers[role], 0)
    for role in ("far", "near"):
        wait_active(browsers[role], "(()=>{const e=" + R
                    + ".entities.find(e=>e.id===" + json.dumps(actor_id)
                    + ");return e?.render_intent?.state===2&&"
                    "e.render_intent.action==='跑步'&&"
                    "e.rendered_as==='sprite'&&!!e.texture_url&&"
                    "(e.render_intent.world_position[0]!=="
                    + str(fixture["owner"]["point"][0])
                    + "||e.render_intent.world_position[1]!=="
                    + str(fixture["owner"]["point"][1]) + ");})()")
    drain(report, browsers, cursors, actor_id)
    initial_far = compact_view(far)
    remote = next(player for player in initial_far["players"] if player["id"] == actor_id)
    report["phase_views"]["initial_far"] = {
        "owner_motion_state": remote["render_intent"]["state"],
        "owner_has_sprite": remote["has_sprite"],
        "owner_world_position": remote["render_intent"]["world_position"],
        "owner_action": remote["render_intent"]["action"],
        "owner_texture_url": remote["texture_url"],
    }
    report["stage_views"]["02-initial-plan"] = {
        role: compact_view(browser) for role, browser in browsers.items()}
    screenshot_active(far, args.out / "02-initial-plan-far.png")
    if args.initial_frame_only:
        report["checks"] = {"initial_plan_renders_run_after_100ms": True}
        return

    blocker = report["geometry"]["blocker"]
    LIVE.control(args.backend_url, "combat/showcase", map=CITY.MAP_NAME,
                 name=ROAM.BLOCKER, x=blocker[0] + 392, y=blocker[1],
                 count=1, reset="true")
    report["fixture_arranged"] = True
    PEER.select(owner)
    LIVE.actor(owner, ROAM.BLOCKER_ID, blocker)
    for _ in range(85):
        advance_all(browsers, args.backend_url, 100)
        drain(report, browsers, cursors, actor_id)
        if any(event["event"] == "motion_stopped"
               for event in report["events"]["owner"]):
            break
    else:
        raise AssertionError("source blocker never produced terminal stop")
    wait_motion_count(report, browsers, cursors, actor_id, 2)
    report["stage_views"]["03-blocked-stop"] = {
        role: compact_view(browser) for role, browser in browsers.items()}
    screenshot_active(far, args.out / "03-blocked-stop-far.png")

    vacate = report["geometry"]["vacate"]
    LIVE.control(args.backend_url, "combat/relocate", map=CITY.MAP_NAME,
                 name=ROAM.BLOCKER, index=0, x=vacate[0], y=vacate[1])
    PEER.select(owner)
    LIVE.actor(owner, ROAM.BLOCKER_ID, vacate)
    for _ in range(16):
        advance_all(browsers, args.backend_url, 1_000)
        drain(report, browsers, cursors, actor_id)
        if len(report["events"]["owner"]) >= 3:
            break
    else:
        raise AssertionError("source assistant did not issue a new route")
    wait_motion_count(report, browsers, cursors, actor_id, 3)
    report["assistant_run_id_after"] = owner.ev(R + ".assistant_status_ui.run_id")
    report["stage_views"]["04-new-plan"] = {
        role: compact_view(browser) for role, browser in browsers.items()}
    screenshot_active(far, args.out / "04-new-plan-far.png")

    # Leaving the roster does not itself delete the introduced MPC actor.
    PEER.select(far)
    far.click("team.action.3")
    wait_active(far, R + ".window.team.members.length===0")
    open_team(owner)
    wait_active(owner, R + ".window.team.members.length===1")
    leave_far = compact_view(far)
    leave_owner = compact_view(owner)
    assert any(player["id"] == actor_id for player in leave_far["players"])
    close_team(owner)
    for role, browser in browsers.items():
        PEER.select(browser)
        cursors[role] = PEER.history(browser, cursors[role])["latest"]

    second = report["events"]["owner"][2]
    # The typed plan retains both the assistant's requested destination and
    # the pathfinder's reachable endpoint. Reconstruct from the former.
    followup = LIVE.path_request(args.backend_url, second["from"], second["raw_dest"])
    assert followup["request_end"] == second["raw_dest"]
    assert followup["effective_end"] == second["endpoint"]
    assert len(followup["waypoints"]) == second["waypoint_count"]
    current = owner.ev(R)
    busy = {LIVE.cell([row["world_x"], row["world_y"]])
            for row in current["entities"] if row["id"] != ROAM.BLOCKER_ID}
    second_blocker = followup_blocker(second["from"], followup, busy)
    report["after_leave_geometry"] = {"path": followup, "blocker": second_blocker}
    LIVE.control(args.backend_url, "combat/relocate", map=CITY.MAP_NAME,
                 name=ROAM.BLOCKER, index=0, x=second_blocker[0], y=second_blocker[1])
    PEER.select(owner)
    LIVE.actor(owner, ROAM.BLOCKER_ID, second_blocker)
    post_leave = {role: [] for role in ROLES}
    for _ in range(85):
        advance_all(browsers, args.backend_url, 100)
        for role, browser in browsers.items():
            PEER.select(browser)
            batch = PEER.history(browser, cursors[role])
            report["transport_gap"][role] |= batch["gap"]
            cursors[role] = batch["latest"]
            post_leave[role].extend(event for event in batch["events"]
                                    if actor_motion(event, actor_id))
        if any(event["event"] == "motion_stopped" for event in post_leave["owner"]):
            break
    else:
        raise AssertionError("second source blocker never stopped the post-leave route")
    assert any(event["event"] == "motion_stopped" for event in post_leave["near"])
    report["after_leave"] = {
        "far_team": leave_far["team"], "owner_team": leave_owner["team"],
        "far_still_has_owner": any(player["id"] == actor_id
                                   for player in leave_far["players"]),
        "owner_stop": next(event for event in post_leave["owner"]
                           if event["event"] == "motion_stopped"),
        "near_stop": next(event for event in post_leave["near"]
                          if event["event"] == "motion_stopped"),
        "far_private_motion": post_leave["far"],
        "far_transport_gap": report["transport_gap"]["far"],
    }
    report["post_leave_events"] = post_leave
    report["stage_views"]["05-left-team-retained"] = {
        role: compact_view(browser) for role, browser in browsers.items()}
    screenshot_active(far, args.out / "05-left-team-retained-far.png")

    # This is an ordinary client path request. The console supplies only an
    # off-screen destination; server checkpoints and near-list refresh remain
    # real. The former teammate must disappear only at the source threshold.
    RESOURCES.stop(owner)
    report["assistant_stopped"] = True
    PEER.select(far)
    far_cursor = PEER.history(far, cursors["far"])["latest"]
    refresh_destination = report["fixture"]["refresh_destination"]
    far.ev("window.xlqy_cmd(" + json.dumps(
        f"walk {refresh_destination[0]} {refresh_destination[1]}") + ");true")
    refresh_events = []
    for _ in range(35):
        advance_all(browsers, args.backend_url, 200)
        PEER.select(far)
        batch = PEER.history(far, far_cursor)
        far_cursor = batch["latest"]
        report["transport_gap"]["far"] |= batch["gap"]
        refresh_events.extend(batch["events"])
        current_far = compact_view(far)
        if (current_far["point"][0] > fixture["far"]["point"][0] + 512
                and any(event.get("event") == "resync"
                        and event.get("reason") == "npc_visibility"
                        for event in refresh_events)):
            break
    else:
        raise AssertionError("normal far-player walk never crossed source refresh")
    report["after_refresh"] = {
        "member_point": current_far["point"],
        "far_owner_actor": next((player for player in current_far["players"]
                                 if player["id"] == actor_id), None),
        "far_team": current_far["team"],
        "transport": refresh_events,
        "transport_gap": report["transport_gap"]["far"],
    }
    report["stage_views"]["06-near-list-refreshed"] = {
        role: compact_view(browser) for role, browser in browsers.items()}
    screenshot_active(far, args.out / "06-near-list-refreshed-far.png")
    report["checks"] = CONTRACT.assess(report)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--expected-route", required=True)
    parser.add_argument("--server-pid", required=True, type=int)
    parser.add_argument("--server-binary", required=True, type=Path)
    parser.add_argument("--source-build-binary", required=True, type=Path)
    parser.add_argument("--storage-namespace", required=True)
    parser.add_argument("--fixture", required=True, type=Path)
    parser.add_argument("--fixture-provenance", required=True, type=Path)
    parser.add_argument("--wasm-path", required=True, type=Path)
    parser.add_argument("--expected-wasm-sha256", required=True)
    parser.add_argument("--work-dir", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--initial-frame-only", action="store_true",
                        help="Stop after the first 100 ms Run-frame proof")
    args = parser.parse_args()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    args.fixture = args.fixture.resolve()
    args.fixture_provenance = args.fixture_provenance.resolve()
    args.server_binary = args.server_binary.resolve()
    args.source_build_binary = args.source_build_binary.resolve()
    args.wasm_path = args.wasm_path.resolve()
    assert not args.work_dir.exists() and not args.out.exists(), "never overwrite E2E evidence"
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    report: dict = {
        "status": "running", "browser_e2e": False,
        "scope": "four authenticated Chrome roles: distant same-map team relay, nearby public control, other-map nonmember control, source roster refresh",
        "limitations": [
            "The off-screen invite is arranged with a test-only text ingress that emits normal typed TeamInvite; the source Team HUD invite button targets only nearby selection.",
            "NpcSpawned is asserted by absent-before/present-after typed world projections before any Assistant action; the client's compact transport trace does not assign NpcSpawned a sequence.",
            "Far-player refresh uses a test-only destination command but ordinary client pathing, server checkpoints, and source near-list thresholds.",
        ],
    }
    browsers = {}
    try:
        report["fixture"] = fixture_gate(args.fixture, args.fixture_provenance,
                                          args.storage_namespace)
        source_sha = sha256(args.source_build_binary)
        isolated_sha = sha256(args.server_binary)
        report["source_build"] = {
            "path": str(args.source_build_binary), "sha256": source_sha,
            "isolated_binary_sha256": isolated_sha,
            "provenance_build_identity": report["fixture"]["build_identity"],
        }
        assert source_sha == isolated_sha == report["fixture"]["build_identity"]
        args.expected_server_sha256 = source_sha
        report["source"] = ROAM.source_gate()
        report["static"] = {"route": args.expected_route,
                            "wasm_path": str(args.wasm_path),
                            "wasm_sha256": sha256(args.wasm_path)}
        assert report["static"]["wasm_sha256"] == args.expected_wasm_sha256
        report["server"] = ROAM.checked_server(args)
        report["origin_preflight"] = origin_preflight(args.url, args.backend_url)
        assert report["origin_preflight"]["http_status"] == 101
        assert report["origin_preflight"]["websocket_upgrade"] == "websocket"
        browsers = {role: GameBrowser(args.work_dir / role) for role in ROLES}
        for browser in browsers.values():
            browser.work_dir.mkdir()
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        report["chrome"] = subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True).stdout.strip()
        run(args, report, browsers)
        report.update(status="focused-passed" if args.initial_frame_only else "passed",
                      browser_e2e=True)
    except Exception as error:
        report.update(status="failed", browser_e2e=False, error=repr(error))
        for role in report.get("opened", []):
            report.setdefault("failure_boot", {})[role] = boot_diagnostic(
                browsers[role], args.out / f"failure-{role}.png")
            try:
                if report["failure_boot"][role].get("page", {}).get("render_type") == "function":
                    report.setdefault("failure_views", {})[role] = compact_view(browsers[role])
                    report.setdefault("failure_runtime", {})[role] = assistant_runtime(
                        browsers[role])
                    PEER.select(browsers[role])
                    report.setdefault("failure_transport", {})[role] = PEER.history(
                        browsers[role], 0)
            except Exception as diagnostic_error:  # noqa: BLE001
                report.setdefault("diagnostic_errors", {})[role] = repr(diagnostic_error)
        raise
    finally:
        if report.get("assistant_started") and not report.get("assistant_stopped"):
            try:
                RESOURCES.stop(browsers["owner"])
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              assistant_cleanup_error=repr(error))
        if report.get("fixture_arranged"):
            try:
                LIVE.control(args.backend_url, "map/restore", map=CITY.MAP_NAME)
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              fixture_cleanup_error=repr(error))
        if report.get("paused"):
            try:
                REPLAY.server_clock(args.backend_url, "resume")
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              clock_cleanup_error=repr(error))
        for role in reversed(report.get("opened", [])):
            try:
                browsers[role].pw("close")
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              **{f"{role}_close_error": repr(error)})
        path = args.out / "report.json"
        path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n",
                        encoding="utf-8")
        print(json.dumps({"status": report["status"], "report": str(path),
                          "sha256": sha256(path)}, ensure_ascii=False), flush=True)
    if report["status"] not in ("passed", "focused-passed"):
        raise RuntimeError("four-role distant team Assistant relay E2E failed")


if __name__ == "__main__":
    main()
