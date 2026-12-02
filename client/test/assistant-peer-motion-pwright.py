"""Two-account Chrome proof of Assistant-owned motion visible to a nearby peer.

The debug clock and one standing source NPC arrange a deterministic blocked
RandomMove route. Both accounts still authenticate over separate WebSockets;
the behavior under test is ordinary Assistant movement and FlatBuffers peer
delivery. This does not observe or claim repeated source DoRun/SendSpcRun
packets. A peer that receives only NpcChanged teleports must fail.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import subprocess
import time
from pathlib import Path
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


ROOT = Path(__file__).resolve().parents[2]
R = "JSON.parse(window.xlqy_render())"
S = R + ".assistant_status_ui"


def sidecar(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


ROAM = sidecar("assistant-roam-live-occupancy-pwright.py")
LIVE = sidecar("assistant-live-occupancy-pwright.py")
CITY = sidecar("assistant-roaming-city-pwright.py")
RESOURCES = sidecar("assistant-resources-pwright.py")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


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
    grid = LIVE.source_map()
    assert all(LIVE.passable(grid, player["point"]) for player in players.values())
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


def motion(events: list[dict], actor_id: str) -> list[dict]:
    return [row for row in events if row.get("id") == actor_id
            and row.get("event") in ("motion_plan", "motion_stopped")]


def plan_signature(plan: dict) -> tuple:
    return tuple(plan.get(field) for field in (
        "event", "id", "map_id", "from", "endpoint", "waypoint_count",
        "speed", "movement_id", "server_time_ms", "mounted",
    ))


def stop_signature(stop: dict) -> tuple:
    return tuple(stop.get(field) for field in (
        "event", "id", "map_id", "position", "movement_id",
        "server_time_ms", "reason",
    ))


def assess(report: dict) -> dict[str, bool]:
    actor_id = report["actor_id"]
    owner = motion(report["owner_events"], actor_id)
    peer = motion(report["peer_events"], actor_id)
    geometry = report["geometry"]
    path = report["source_path"]
    peer_snapshots = report["peer_snapshots"]
    checks = {
        "two_independent_nearby_accounts": (
            report["accounts"]["owner"] != report["accounts"]["peer"]
            and report["characters"]["owner"] != report["characters"]["peer"]
            and all(report["accounts"][role]
                    == report["fixture"]["players"][role]["account"]
                    and report["characters"][role]
                    == report["fixture"]["players"][role]["name"]
                    and report[f"{role}_start"]
                    == report["fixture"]["players"][role]["point"]
                    for role in ("owner", "peer"))
            and all(row["opened"] is True for row in report["websockets"].values())
            and report["initial_owner_map"] == report["initial_peer_map"] == CITY.MAP_NAME
            and sum(abs(a - b) for a, b in zip(
                report["owner_start"], report["peer_start"], strict=True)) == 64
            and all(abs(a - b) < bound for a, b, bound in zip(
                report["owner_start"], report["peer_start"], (400, 300), strict=True))
        ),
        "peer_sprite_loaded_at_each_motion_boundary": (
            len(peer_snapshots) == 4
            and all(peer_sprite_gate(snapshot, actor_id) for snapshot in peer_snapshots)
            and peer_snapshots[1]["remote"]["render_intent"]["state"] == 2
            and peer_snapshots[1]["remote"]["render_intent"]["action"] == "跑步"
            and peer_snapshots[2]["remote"]["render_intent"]["state"] == 1
            and peer_snapshots[2]["remote"]["render_intent"]["action"] == "站立"
            and peer_snapshots[3]["remote"]["render_intent"]["state"] == 2
            and peer_snapshots[3]["remote"]["render_intent"]["action"] == "跑步"
        ),
        "source_roam_path_and_initial_typed_plan": (
            report["source"]["first_city_sample"] == list(CITY.CITY_SAMPLE)
            and report["source"]["second_non_city_sample"] == list(CITY.NON_CITY_SAMPLE)
            and report["server"]["debug_random_seed"] == 0
            and path["request_end"] == list(CITY.NON_CITY_SAMPLE)
            and len(owner) >= 3 and len(peer) >= 3
            and owner[0]["event"] == peer[0]["event"] == "motion_plan"
            and owner[0]["id"] == actor_id
            and owner[0]["from"] == report["owner_start"]
            and owner[0]["endpoint"] == path["effective_end"]
            and owner[0]["waypoint_count"] == len(path["waypoints"])
            and owner[0]["waypoint_count"] > geometry["blocker_index"] + 1
            and owner[0]["movement_id"] > 0 and owner[0]["mounted"] is False
            and plan_signature(owner[0]) == plan_signature(peer[0])
        ),
        "peer_received_terminal_blocked_stop_before_new_plan": (
            len(owner) >= 3 and len(peer) >= 3
            and owner[1]["event"] == peer[1]["event"] == "motion_stopped"
            and owner[1]["reason"] == peer[1]["reason"] == "blocked"
            and owner[1]["movement_id"] == owner[0]["movement_id"]
            and owner[1]["position"] == geometry["preceding_waypoint"]
            and stop_signature(owner[1]) == stop_signature(peer[1])
            and owner[0]["seq"] < owner[1]["seq"]
            and peer[0]["seq"] < peer[1]["seq"]
            and peer_snapshots[2]["remote"]["world_x"] == owner[1]["position"][0]
            and peer_snapshots[2]["remote"]["world_y"] == owner[1]["position"][1]
        ),
        "peer_received_replanned_motion_in_order": (
            len(owner) >= 3 and len(peer) >= 3
            and owner[2]["event"] == peer[2]["event"] == "motion_plan"
            and owner[2]["movement_id"] > owner[0]["movement_id"]
            and owner[2]["from"] == owner[1]["position"]
            and plan_signature(owner[2]) == plan_signature(peer[2])
            and owner[1]["seq"] < owner[2]["seq"]
            and peer[1]["seq"] < peer[2]["seq"]
            and report["assistant_run_id_after"] == report["assistant_run_id"] > 0
        ),
        "no_npc_changed_only_false_green_or_transport_gap": (
            report["owner_transport_gap"] is False
            and report["peer_transport_gap"] is False
            and len(owner) >= 3 and len(peer) >= 3
            and not any(row.get("reason") == "manual_override"
                        for row in owner + peer)
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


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


def capture_peer(browser: GameBrowser, actor_id: str, report: dict,
                 stage: str, expected_state: int, out: Path) -> None:
    select(browser)
    browser.wait("(()=>{const r=" + R + ";const e=r.entities.find(e=>e.id==="
                 + json.dumps(actor_id) + ");return r.player.sprite_drawn&&"
                 "e?.rendered_as==='sprite'&&e?.texture_url&&e.render_intent?.state==="
                 + str(expected_state) + ";})()")
    snapshot = actor_view(browser, actor_id)
    if not peer_sprite_gate(snapshot, actor_id):
        raise AssertionError(f"peer sprite gate failed at {stage}: {snapshot}")
    report["peer_snapshots"].append(snapshot)
    browser.pw("screenshot", "--filename", str(out / f"peer-{stage}.png"))


def run(owner: GameBrowser, peer: GameBrowser, args, report: dict) -> None:
    players = report["fixture"]["players"]
    accounts = {role: player["account"] for role, player in players.items()}
    report["accounts"] = accounts
    for role, browser in (("owner", owner), ("peer", peer)):
        report[f"{role}_opened"] = True
        report.setdefault("websockets", {})[role] = login_seeded(
            browser, args.url, accounts[role], players[role]["name"]
        )
        report.setdefault("characters", {})[role] = players[role]["name"]
    assert report["characters"]["owner"] != report["characters"]["peer"]
    actor_id = "entity/player/" + report["characters"]["owner"]
    report["actor_id"] = actor_id
    select(owner)
    owner.ready()
    select(peer)
    peer.ready()
    report["peer_snapshots"] = []
    capture_peer(peer, actor_id, report, "baseline", 1, args.out)
    first_owner = owner.ev(R)
    first_peer = peer.ev(R)
    report["owner_start"] = [round(v) for v in first_owner["player"]["confirmed"]]
    report["peer_start"] = [round(v) for v in first_peer["player"]["confirmed"]]
    assert report["owner_start"] == players["owner"]["point"]
    assert report["peer_start"] == players["peer"]["point"]
    report["initial_owner_map"] = first_owner["map_name"]
    report["initial_peer_map"] = first_peer["map_name"]
    assert all(abs(a - b) < bound for a, b, bound in zip(
        report["owner_start"], report["peer_start"], (400, 300), strict=True))
    clock_pair(owner, peer, args.backend_url, "pause")
    report["paused"] = True
    report["source_path"] = LIVE.path_request(
        args.backend_url, report["owner_start"], list(CITY.NON_CITY_SAMPLE)
    )
    report["geometry"] = ROAM.choose_geometry(
        report["owner_start"], first_owner["entities"], report["source_path"]
    )
    select(owner)
    report["config"] = ROAM.configure_roam_only(owner)
    owner_cursor = history(owner, 0)["latest"]
    peer_cursor = history(peer, 0)["latest"]
    report["owner_events"] = []
    report["peer_events"] = []
    report["owner_transport_gap"] = report["peer_transport_gap"] = False

    def drain() -> None:
        nonlocal owner_cursor, peer_cursor
        for role, browser in (("owner", owner), ("peer", peer)):
            cursor = owner_cursor if role == "owner" else peer_cursor
            batch = history(browser, cursor)
            if role == "owner":
                owner_cursor = batch["latest"]
            else:
                peer_cursor = batch["latest"]
            report[f"{role}_events"].extend(
                event for event in batch["events"]
                if event.get("id") == actor_id
                and event.get("event") in ("motion_plan", "motion_stopped", "npc_changed")
            )

    RESOURCES.start(owner)
    report["assistant_started"] = True
    report["assistant_run_id"] = owner.ev(S + ".run_id")
    clock_pair(owner, peer, args.backend_url, "advance", 1_000)
    time.sleep(0.1)
    drain()
    assert not motion(report["owner_events"], actor_id)
    assert not motion(report["peer_events"], actor_id)

    clock_pair(owner, peer, args.backend_url, "advance", 1_000)
    owner.wait(R + ".player.server_motion?.source==='assistant'")
    peer.wait("JSON.parse(window.xlqy_transport_history(" + str(peer_cursor)
              + ")).events.some(e=>e.event==='motion_plan'&&e.id==="
              + json.dumps(actor_id) + ")")
    drain()
    report["initial_owner_plan"] = motion(report["owner_events"], actor_id)[0]
    report["initial_peer_plan"] = motion(report["peer_events"], actor_id)[0]
    assert report["initial_peer_plan"]["movement_id"] == (
        report["initial_owner_plan"]["movement_id"]
    )
    capture_peer(peer, actor_id, report, "initial-plan", 2, args.out)

    # Insert a genuine standing source NPC only after both peers saw the plan.
    blocker = report["geometry"]["blocker"]
    LIVE.control(args.backend_url, "combat/showcase", map=CITY.MAP_NAME,
                 name=ROAM.BLOCKER, x=blocker[0] + 392, y=blocker[1],
                 count=1, reset="true")
    report["fixture_arranged"] = True
    select(owner)
    report["blocker"] = LIVE.actor(owner, ROAM.BLOCKER_ID, blocker)
    owner.ready(expect_enemy=True)
    for _ in range(85):
        clock_pair(owner, peer, args.backend_url, "advance", 100)
        time.sleep(0.04)
        drain()
        if any(event["event"] == "motion_stopped"
               for event in motion(report["owner_events"], actor_id)):
            break
    else:
        raise AssertionError("dynamic blocker never produced a terminal motion stop")
    if not any(event["event"] == "motion_stopped"
               for event in motion(report["peer_events"], actor_id)):
        peer.wait("JSON.parse(window.xlqy_transport_history(" + str(peer_cursor)
                  + ")).events.some(e=>e.event==='motion_stopped'&&e.id==="
                  + json.dumps(actor_id) + ")")
        drain()
    capture_peer(peer, actor_id, report, "blocked-stop", 1, args.out)

    vacate = report["geometry"]["vacate"]
    LIVE.control(args.backend_url, "combat/relocate", map=CITY.MAP_NAME,
                 name=ROAM.BLOCKER, index=0, x=vacate[0], y=vacate[1])
    select(owner)
    report["vacated_blocker"] = LIVE.actor(owner, ROAM.BLOCKER_ID, vacate)
    for _ in range(16):
        clock_pair(owner, peer, args.backend_url, "advance", 1_000)
        time.sleep(0.05)
        drain()
        if len([event for event in motion(report["owner_events"], actor_id)
                if event["event"] == "motion_plan"]) >= 2:
            break
    else:
        raise AssertionError("blocked roam never published a second source route")
    if len([event for event in motion(report["peer_events"], actor_id)
            if event["event"] == "motion_plan"]) < 2:
        peer.wait("JSON.parse(window.xlqy_transport_history(" + str(peer_cursor)
                  + ")).events.some(e=>e.event==='motion_plan'&&e.id==="
                  + json.dumps(actor_id) + ")")
        drain()
    report["assistant_run_id_after"] = owner.ev(S + ".run_id")
    capture_peer(peer, actor_id, report, "replanned-route", 2, args.out)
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
    parser.add_argument("--fixture", required=True, type=Path)
    parser.add_argument("--fixture-provenance", required=True, type=Path)
    parser.add_argument("--work-dir", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    args.server_binary = args.server_binary.resolve()
    args.fixture = args.fixture.resolve()
    args.fixture_provenance = args.fixture_provenance.resolve()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve earlier evidence"
    report: dict = {
        "status": "running", "browser_e2e": False,
        "scope": "two authenticated nearby players observe assistant motion plan, blocked stop, new plan",
        "source": ROAM.source_gate(), "server": ROAM.checked_server(args),
        "fixture": checked_fixture(args.fixture, args.fixture_provenance,
                                    args.storage_namespace),
        "limitations": [
            "Typed peer transport and visible sprite are proved; internal repeated DoRun/SendSpcRun receipts are not exposed by the browser.",
            "The blocked stop is the first route's terminal event; this test does not claim natural arrival of the second route.",
        ],
    }
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    owner = GameBrowser(args.work_dir / "owner")
    peer = GameBrowser(args.work_dir / "peer")
    owner.work_dir.mkdir()
    peer.work_dir.mkdir()
    try:
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        report["chrome"] = subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True
        ).stdout.strip()
        run(owner, peer, args, report)
        report.update(status="passed", browser_e2e=True)
    except Exception as error:
        report.update(status="failed", browser_e2e=False, error=repr(error))
        for role, browser in (("owner", owner), ("peer", peer)):
            if report.get(f"{role}_opened"):
                try:
                    report[f"{role}_failure_render"] = actor_view(
                        browser, report.get("actor_id", "missing"))
                    select(browser)
                    browser.pw("screenshot", "--filename",
                               str(args.out / f"{role}-failure.png"))
                except Exception as diagnostic_error:  # noqa: BLE001
                    report[f"{role}_diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if report.get("assistant_started"):
            try:
                select(owner)
                RESOURCES.stop(owner)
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
                clock_pair(owner, peer, args.backend_url, "resume")
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              clock_cleanup_error=repr(error))
        for role, browser in (("peer", peer), ("owner", owner)):
            if report.get(f"{role}_opened"):
                try:
                    browser.pw("close")
                except Exception as error:  # noqa: BLE001
                    report.update(status="failed", browser_e2e=False,
                                  **{f"{role}_close_error": repr(error)})
        path = args.out / "report.json"
        path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n",
                        encoding="utf-8")
        print(json.dumps({"status": report["status"], "report": str(path),
                          "sha256": sha256(path)}, ensure_ascii=False), flush=True)
    if report["status"] != "passed":
        raise RuntimeError("two-account Assistant motion replication failed")


if __name__ == "__main__":
    main()
