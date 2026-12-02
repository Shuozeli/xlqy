"""Real two-account Chrome proof of a source skill expiring during Assistant Run.

Arrange with an offline test-world, not an injected speed. The Buddhist owner
casts actual 佛陀引路 (speed +4, ten source seconds), then starts seeded
RandomMove just before expiry. The first source city sample is rejected; the
second creates one long route. Only real typed owner/peer motion transport and
visible poses can satisfy the pure contract. Run against an isolated release
server after reserving the dedicated Chrome CDP lane.
"""

from __future__ import annotations

import os
import argparse
import hashlib
import importlib.util
import json
import subprocess
import time
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# The original C++ client source is not part of this repository; point
# XLQY_ORIGINAL_SOURCE at a local checkout to run the source gates.
ORIGINAL_SOURCE_ROOT = Path(
    os.environ.get("XLQY_ORIGINAL_SOURCE", "/path/to/original-source")
)


ROOT = Path(__file__).resolve().parents[2]
SOURCE = ORIGINAL_SOURCE_ROOT
R = "JSON.parse(window.xlqy_render())"
S = R + ".assistant_status_ui"


def sibling(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CONTRACT = sibling("assistant-speed-change-contract.py")
REPLAY = sibling("assistant-reaffirm-peer-pwright.py")
PEER = sibling("assistant-peer-motion-pwright.py")
ROAM = sibling("assistant-roam-live-occupancy-pwright.py")
CITY = sibling("assistant-roaming-city-pwright.py")
LIVE = sibling("assistant-live-occupancy-pwright.py")
RESOURCES = sibling("assistant-resources-pwright.py")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def source_gate() -> dict:
    skill_path = ROOT / "data/skills/释家/释家_武道_009.json"
    skill = json.loads(skill_path.read_text(encoding="utf-8"))
    assert skill["id"] == CONTRACT.SKILL_ID
    assert skill["name"] == "佛陀引路" and skill["func"] == "1"
    assert skill["target"] == "SELF_OR_CASTER_AREA"
    assert skill["levels"][0]["effects"]["speed"] == 4
    assert skill["levels"][0]["timing"]["duration"] == 10
    npc = SOURCE / "blade2/src/KmNpc.cpp"
    game_server = SOURCE / "GameServer/Src/GameMain.cpp"
    game_client = SOURCE / "GameClient/Src/GameMain.cpp"
    assert all(path.is_file() for path in (npc, game_server, game_client))
    npc_text = npc.read_text(encoding="latin-1")
    server_text = game_server.read_text(encoding="latin-1")
    client_text = game_client.read_text(encoding="latin-1")
    assert "m_X += m_Speed << 1;" in npc_text
    assert "m_Y += m_Speed;" in npc_text
    assert "Spc->m_Speed != p->Speed || p->Speed > 10" in server_text
    assert "Spc->m_StateEffect[EFFECT_SPEEDTIME] > 0" in server_text
    assert "Mpc->m_Speed = p->Speed;" in client_text
    assert CITY.source_city_contains(CITY.CITY_SAMPLE)
    assert not CITY.source_city_contains(CITY.NON_CITY_SAMPLE)
    return {
        "skill_id": skill["id"], "speed_bonus": 4, "duration_seconds": 10,
        "skill_sha256": sha256(skill_path), "kmnpc_sha256": sha256(npc),
        "server_source_sha256": sha256(game_server),
        "client_source_sha256": sha256(game_client),
    }


def fixture_gate(declaration: Path, provenance: Path, namespace: str) -> dict:
    world = json.loads(declaration.read_text(encoding="utf-8"))
    seeded = json.loads(provenance.read_text(encoding="utf-8"))
    assert world["format"] == "xlqy-test-world"
    assert world["id"] == seeded["world_id"] == "assistant/speed-change-expiry"
    assert seeded["declaration_sha256"] == sha256(declaration)
    assert seeded["storage_namespace"] == namespace
    assert seeded["resolved"]["character_count"] == 2
    assert len(seeded["initial_player_revisions"]) == 2
    assert world["random_seed"] == seeded["random_seed"] == 0
    assert world["clock"] == seeded["clock"] == {
        "kind": "controlled", "unix_ms": 1787788800000,
    }
    accounts = world["accounts"]
    assert len(accounts) == 2
    players = {}
    for role, account in zip(("owner", "peer"), accounts, strict=True):
        assert account["password"] == {"kind": "test-default"}
        assert len(account["characters"]) == 1
        character = account["characters"][0]
        assert character["archetype"] == "fresh-character"
        assert character["location"]["map"] == CONTRACT.MAP
        assert character["gender"] == "female"
        players[role] = {
            "account": account["id"], "name": character["name"],
            "point": [character["location"]["x"], character["location"]["y"]],
        }
    assert accounts[0]["characters"][0]["profession"] == "buddhist"
    assert accounts[1]["characters"][0]["profession"] == "taoist"
    assert accounts[0]["characters"][0]["skills"] == [
        {"skill": CONTRACT.SKILL_ID, "level": 1},
    ]
    assert accounts[0]["characters"][0]["quick_skills"] == [
        {"slot": 0, "skill": CONTRACT.SKILL_ID},
    ]
    assert players["owner"]["account"] != players["peer"]["account"]
    assert players["owner"]["name"] != players["peer"]["name"]
    grid = LIVE.source_map()
    assert all(LIVE.passable(grid, player["point"]) for player in players.values())
    return {
        "declaration_sha256": seeded["declaration_sha256"],
        "provenance_sha256": sha256(provenance), "namespace": namespace,
        "random_seed": 0, "clock": world["clock"],
        "accounts": {role: row["account"] for role, row in players.items()},
        "characters": {role: row["name"] for role, row in players.items()},
        "points": {role: row["point"] for role, row in players.items()},
        "obstacle_sha256": hashlib.sha256(grid["raw"]).hexdigest(),
    }


def observed_positions(local: dict, remote: dict) -> dict:
    """Capture drawn positions without substituting an authoritative snapshot."""
    actor = remote["remote"]
    # world_x/y are entity authority, not RemotePresentation's sprite pose.
    # Missing actual render intent must fail before any movement assertion.
    drawn = list(actor["render_intent"]["world_position"])
    assert len(drawn) == 2
    return {
        "owner": list(local["player"]["predicted"]),
        "peer": drawn,
        "owner_position_source": "player.predicted",
        "peer_position_source": "render_intent.world_position",
        "peer_authoritative": [actor["authoritative_world_x"],
                               actor["authoritative_world_y"]],
    }


def sample(owner: GameBrowser, peer: GameBrowser, actor_id: str,
           elapsed_ms: int, phase: str, backend: str, runner_name: str) -> dict:
    PEER.select(owner)
    local = owner.ev(R)
    PEER.select(peer)
    remote = PEER.actor_view(peer, actor_id)
    peer_clock = peer.ev(R + ".timeline")
    server_phase = REPLAY.PHASE.scheduler_phase(backend, runner_name)
    actor = remote["remote"] or {}
    intent = actor.get("render_intent") or {}
    motion = local["player"].get("server_motion") or {}
    return {
        "t_ms": elapsed_ms, "phase": phase,
        **observed_positions(local, remote),
        "owner_render_time_ms": round(local["timeline"]["seconds"] * 1_000),
        "peer_render_time_ms": round(peer_clock["seconds"] * 1_000),
        "both_render_clocks_paused": (
            local["timeline"]["paused"] and peer_clock["paused"]
        ),
        "server_clock_ms": server_phase["sim_ms"],
        "server_clock_basis": "read-only scheduler phase",
        "server_phase": server_phase,
        "owner_motion_id": motion.get("movement_id"),
        "owner_drawn": local["player"]["sprite_drawn"] is True,
        "peer_sprite": PEER.peer_sprite_gate(remote, actor_id),
        "peer_state": intent.get("state"),
        "peer_frame_url": actor.get("frame_url"),
    }


def prepare_accounts(owner: GameBrowser, peer: GameBrowser, args, report: dict) -> None:
    """Freeze source and each rendered account before the first route plan."""
    REPLAY.server_clock(args.backend_url, "pause")
    report["paused"] = True
    report["clock_setup"] = {"server_paused_before_login": True,
                             "advance_order": ["owner_render", "peer_render", "server"]}
    fixture = report["fixture"]
    for role, browser in (("owner", owner), ("peer", peer)):
        report[f"{role}_opened"] = True
        report["websockets"][role] = PEER.login_seeded(
            browser, args.url, fixture["accounts"][role],
            fixture["characters"][role],
        )
        PEER.select(browser)
        browser.ev("window.xlqy_time('pause',0);true")
        browser.wait(R + ".timeline.paused===true")
        report[f"{role}_clock_paused"] = True
        report["clock_setup"][role] = browser.ev(R + ".timeline")


def advance_pair(owner: GameBrowser, peer: GameBrowser, backend: str,
                 milliseconds: int) -> None:
    """Present both clients at the new instant before server motion arrives."""
    REPLAY.advance_render_clocks(owner, peer, milliseconds)
    REPLAY.server_clock(backend, "advance", milliseconds)


def run(owner: GameBrowser, peer: GameBrowser, args, report: dict) -> None:
    fixture = report["fixture"]
    prepare_accounts(owner, peer, args, report)
    actor_id = "entity/player/" + fixture["characters"]["owner"]
    report["actor_id"] = actor_id
    PEER.select(owner)
    initial_owner = owner.ev(R)
    PEER.select(peer)
    initial_peer = peer.ev(R)
    report["map"] = initial_owner["map_name"]
    report["start"] = {
        "owner": [round(v) for v in initial_owner["player"]["confirmed"]],
        "peer": [round(v) for v in initial_peer["player"]["confirmed"]],
    }
    peer_gate = PEER.peer_sprite_gate(PEER.actor_view(peer, actor_id), actor_id)
    report["render_ready"] = (
        initial_owner["map"]["ready"] is True
        and initial_owner["map"]["background"]["ready"] is True
        and initial_owner["map"]["textures"]["failed"] == 0
        and initial_owner["player"]["sprite_drawn"] is True
        and initial_peer["map"]["ready"] is True
        and initial_peer["map"]["background"]["ready"] is True
        and initial_peer["map"]["textures"]["failed"] == 0
        and peer_gate
    )
    assert report["render_ready"], "both real characters must render before movement"
    assert report["start"] == fixture["points"]
    report["source_path"] = LIVE.path_request(
        args.backend_url, report["start"]["owner"], CONTRACT.RAW_DESTINATION
    )
    assert len(report["source_path"]["waypoints"]) >= 8

    # Arrange: one real source skill cast, no speed injection/debug mutation.
    PEER.select(owner)
    before_seq = owner.ev(R + ".last_action_seq")
    quick = owner.ev(R + ".hud.quick_skill_ids[0]")
    assert quick == CONTRACT.SKILL_ID
    owner.pw("press", "F1")
    owner.wait(R + ".last_action_seq>" + str(before_seq))
    owner.wait(R + ".skill_presentation_events.some(e=>e.skill_id==="
               + json.dumps(CONTRACT.SKILL_ID, ensure_ascii=False)
               + "&&e.kind==='released')")
    cast_view = owner.ev(R)
    action = cast_view["last_action"]
    report["cast"] = {
        "quick_skill_id": quick, "skill_id": action.get("skill_id"),
        "kind": action.get("kind"), "result": action.get("result"),
        "before_seq": before_seq, "after_seq": cast_view["last_action_seq"],
        "released": any(row["skill_id"] == CONTRACT.SKILL_ID
                        and row["kind"] == "released"
                        for row in cast_view["skill_presentation_events"]),
    }
    assert report["cast"]["result"] == "accepted", report["cast"]

    # Seven source seconds leave the ten-second speed buff alive at the
    # second (non-city) RandomMove callback, but expire it during that route.
    elapsed_ms = 0
    for _ in range(7):
        advance_pair(owner, peer, args.backend_url, 1_000)
        elapsed_ms += 1_000
    PEER.select(owner)
    report["config"] = ROAM.configure_roam_only(owner)
    cursors = {role: PEER.history(browser, 0)["latest"]
               for role, browser in (("owner", owner), ("peer", peer))}
    report["events"] = {"owner": [], "peer": []}
    report["transport_gap"] = {"owner": False, "peer": False}

    def drain() -> None:
        for role, browser in (("owner", owner), ("peer", peer)):
            PEER.select(browser)
            batch = PEER.history(browser, cursors[role])
            cursors[role] = batch["latest"]
            report["transport_gap"][role] |= batch["gap"]
            report["events"][role].extend(
                row for row in batch["events"] if row.get("id") == actor_id
                and row.get("event") in (
                    "motion_plan", "motion_reaffirmed", "motion_stopped",
                )
            )

    PEER.select(owner)
    RESOURCES.start(owner)
    report["assistant_started"] = True
    report["run_id_before"] = owner.ev(S + ".run_id")
    advance_pair(owner, peer, args.backend_url, 1_000)
    elapsed_ms += 1_000
    time.sleep(0.08)
    drain()
    report["city_events"] = list(report["events"]["owner"])
    assert not report["city_events"], "first source city sample must not move"
    advance_pair(owner, peer, args.backend_url, 1_000)
    elapsed_ms += 1_000
    PEER.select(owner)
    owner.wait(R + ".player.server_motion?.source==='assistant'")
    PEER.select(peer)
    peer.wait("JSON.parse(window.xlqy_transport_history("
              + str(cursors["peer"])
              + ")).events.some(e=>e.event==='motion_plan'&&e.id==="
              + json.dumps(actor_id) + ")")
    drain()
    assert any(row["event"] == "motion_plan" and row["speed"] == 8
               for row in report["events"]["owner"]), "buffed route did not start"
    runner_name = fixture["characters"]["owner"]
    report["samples"] = [sample(owner, peer, actor_id, elapsed_ms, "before",
                                args.backend_url, runner_name)]
    for _ in range(2):
        advance_pair(owner, peer, args.backend_url, 100)
        elapsed_ms += 100
        time.sleep(0.04)
        drain()
        report["samples"].append(sample(owner, peer, actor_id, elapsed_ms, "before",
                                        args.backend_url, runner_name))

    # Act: let the real source effect timer expire while the route is active.
    # No server speed mutation, forced plan, or synthetic transport is used.
    for _ in range(30):
        advance_pair(owner, peer, args.backend_url, 100)
        elapsed_ms += 100
        time.sleep(0.04)
        drain()
        changes = {role: [row for row in report["events"][role]
                          if row["event"] == "motion_reaffirmed"
                          and row["speed"] == 4]
                   for role in ("owner", "peer")}
        phase = "after" if all(changes.values()) else "before"
        report["samples"].append(sample(owner, peer, actor_id, elapsed_ms, phase,
                                        args.backend_url, runner_name))
        if phase == "after":
            break
    else:
        raise AssertionError("owner and peer did not both receive real speed-4 reaffirm")
    for _ in range(3):
        advance_pair(owner, peer, args.backend_url, 100)
        elapsed_ms += 100
        time.sleep(0.04)
        drain()
        report["samples"].append(sample(owner, peer, actor_id, elapsed_ms, "after",
                                        args.backend_url, runner_name))
    PEER.select(owner)
    report["run_id_after"] = owner.ev(S + ".run_id")
    PEER.select(peer)
    peer.pw("screenshot", "--filename", str(args.out / "peer-speed-after.png"))
    report["checks"] = CONTRACT.assess(report)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("url", "backend-url", "expected-route", "expected-server-sha256",
                     "storage-namespace"):
        parser.add_argument("--" + argument, required=True)
    parser.add_argument("--server-pid", required=True, type=int)
    for argument in ("server-binary", "fixture", "fixture-provenance", "work-dir", "out"):
        parser.add_argument("--" + argument, required=True, type=Path)
    args = parser.parse_args()
    for field in ("server_binary", "fixture", "fixture_provenance", "work_dir", "out"):
        setattr(args, field, getattr(args, field).resolve())
    assert not args.work_dir.exists() and not args.out.exists(), "preserve prior evidence"
    report = {
        "status": "running", "browser_e2e": False,
        "scope": "two-account source skill expiry during one Assistant Run",
        "source": source_gate(), "server": ROAM.checked_server(args),
        "fixture": fixture_gate(args.fixture, args.fixture_provenance,
                                args.storage_namespace),
        "websockets": {},
        "limitations": [
            "The source speed effect and Assistant route are real; controlled time only makes expiry deterministic.",
            "This test proves one in-progress speed boundary, not every skill or route geometry.",
            "Peer motion samples use render_intent.world_position; entity authoritative_world_x/y are stored separately and never substituted for the drawn sprite pose.",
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
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True,
        ).stdout.strip()
        run(owner, peer, args, report)
        report.update(status="passed", browser_e2e=True)
    except Exception as error:
        report.update(status="failed", browser_e2e=False, error=repr(error))
        for role, browser in (("owner", owner), ("peer", peer)):
            if report.get(f"{role}_opened"):
                try:
                    PEER.select(browser)
                    report[f"{role}_failure_view"] = browser.ev(R)
                    browser.pw("screenshot", "--filename",
                               str(args.out / f"{role}-failure.png"))
                except Exception as diagnostic_error:  # noqa: BLE001
                    report[f"{role}_diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if report.get("assistant_started"):
            try:
                PEER.select(owner)
                RESOURCES.stop(owner)
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              assistant_cleanup_error=repr(error))
        if report.get("paused"):
            try:
                PEER.clock_pair(owner, peer, args.backend_url, "resume")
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
        raise RuntimeError("Assistant speed-change Chrome proof failed")


if __name__ == "__main__":
    main()
