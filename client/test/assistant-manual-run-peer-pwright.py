"""Real Chrome proof of a ground Run during a natural Assistant-owned route.

The clock fixture arranges callback timing. It never injects a Run, Move,
destination, waypoint, movement ID, or Assistant callback. The movement
sample is owner/peer typed-route rendering, not an authoritative checkpoint
or a captured C2sMove.
The distant route's terminal peer pose is range-limited and reported honestly.
"""

from __future__ import annotations

import os
import argparse
import importlib.util
import json
import math
import shlex
import subprocess
import time
from pathlib import Path

from assistant_manual_run_peer_contract import (
    TERMINAL_SINGLE_STEP_AFTER_FRAMES,
    assess,
    terminal_probe_step,
)
from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# The original C++ client source is not part of this repository; point
# XLQY_ORIGINAL_SOURCE at a local checkout to run the source gates.
ORIGINAL_SOURCE_ROOT = Path(
    os.environ.get("XLQY_ORIGINAL_SOURCE", "/path/to/original-source")
)


SOURCE = ORIGINAL_SOURCE_ROOT
R = "JSON.parse(window.xlqy_render())"


def sibling(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


REPLAY = sibling("assistant-reaffirm-peer-pwright.py")
PEER, PHASE = REPLAY.PEER, REPLAY.PHASE
ROAM, LIVE, RESOURCES = REPLAY.ROAM, REPLAY.LIVE, REPLAY.RESOURCES


class Inconclusive(RuntimeError):
    """The bounded natural route did not yield a terminal Stand-equivalent."""


def source_gate() -> dict:
    source = ROAM.source_gate()
    game_main = SOURCE / "GameClient/Src/GameMain.cpp"
    npc = SOURCE / "blade2/src/KmNpc.cpp"
    game_text = game_main.read_text(encoding="latin-1")
    npc_text = npc.read_text(encoding="latin-1")
    assert "m_Spc.DoCommand(NPC_RUN, X, Y, 0);" in game_text
    assert "void KmNpc::DoRun(int X, int Y)" in npc_text
    assert "if (m_State != NPC_RUN)" in npc_text
    return {**source, "game_main_cpp_sha256": PEER.sha256(game_main)}


def map_point(browser: GameBrowser, dx: int, dy: int) -> list[int]:
    return browser.ev(
        "(()=>{const c=document.querySelector('#game').getBoundingClientRect();"
        "const s=Math.min(c.width/800,c.height/600);"
        f"return [Math.round(c.left+c.width/2+({dx})*s),"
        f"Math.round(c.top+c.height/2+({dy})*s)];}})()"
    )


def choose_ground_click(local: dict, sampled: list[int]) -> dict:
    """Select a passable, entity-free canvas offset; the pointer remains real."""
    origin = local["player"]["predicted"]
    grid = LIVE.source_map()
    for dx, dy in ((256, 0), (224, 64), (224, -64), (-224, 0), (0, 176)):
        target = [round(origin[0] + dx), round(origin[1] + dy)]
        if target == sampled or not LIVE.passable(grid, target):
            continue
        if any(math.dist(target, (row["world_x"], row["world_y"])) <= 45
               for row in local["entities"]):
            continue
        return {"offset": [dx, dy], "expected_world": target}
    raise Inconclusive("no passable, entity-free ground click within the canvas")


def observation(owner: GameBrowser, peer: GameBrowser, actor: str,
                backend: str, runner: str) -> dict:
    PEER.select(owner)
    local = owner.ev(R)
    PEER.select(peer)
    remote = PEER.actor_view(peer, actor)
    row = remote["remote"] or {}
    intent = row.get("render_intent") or {}
    visible = PEER.peer_sprite_gate(remote, actor)
    return {
        "assistant": local["assistant_status_ui"],
        "owner": {
            "confirmed": list(local["player"]["confirmed"]),
            "predicted": list(local["player"]["predicted"]),
            "moving": local["player"]["moving"],
            "server_motion": local["player"]["server_motion"],
            "last_navigation_request": local["player"]["last_navigation_request"],
            "sprite_drawn": local["player"]["sprite_drawn"],
        },
        "peer": {
            "authoritative": ([row["world_x"], row["world_y"]] if row else None),
            "render_position": intent.get("world_position"),
            "state": intent.get("state"),
            "visible": visible,
            "sprite_drawn": visible,
        },
        "phase": PHASE.scheduler_phase(backend, runner),
    }


def run(owner: GameBrowser, peer: GameBrowser, args, report: dict) -> None:
    players = report["fixture"]["players"]
    report["accounts"] = {role: row["account"] for role, row in players.items()}
    REPLAY.prepare_accounts(owner, peer, args, report)
    actor = "entity/player/" + players["owner"]["name"]
    runner = players["owner"]["name"]
    report["actor_id"] = actor
    PEER.select(owner)
    local = owner.ev(R)
    report["start"] = [round(value) for value in local["player"]["confirmed"]]
    PEER.select(peer)
    peer_view = PEER.actor_view(peer, actor)
    report["render_ready"] = (
        local["player"]["sprite_drawn"] is True
        and PEER.peer_sprite_gate(peer_view, actor)
    )
    assert report["start"] == players["owner"]["point"] and report["render_ready"]
    PEER.clock_pair(owner, peer, args.backend_url, "pause")
    report["paused"] = True
    sample = list(REPLAY.CONTRACT.RAW_DESTINATION)
    report["source_path"] = LIVE.path_request(args.backend_url, report["start"], sample)
    report["mainloop_initialization"] = REPLAY.initialize_mainloop(
        owner, peer, args.backend_url, runner)
    PEER.select(owner)
    report["config"] = ROAM.configure_roam_only(owner)
    cursors = {}
    for role, browser in (("owner", owner), ("peer", peer)):
        PEER.select(browser)
        cursors[role] = PEER.history(browser, 0)["latest"]
    report["transport_start"] = dict(cursors)
    report["events"] = {"owner": [], "peer": []}
    report["transport_gap"] = {"owner": False, "peer": False}

    def drain() -> None:
        for role, browser in (("owner", owner), ("peer", peer)):
            PEER.select(browser)
            previous = cursors[role]
            batch = PEER.history(browser, previous)
            cursors[role] = batch["latest"]
            report["transport_gap"][role] |= batch["gap"]
            report["events"][role].extend(
                row for row in batch["events"]
                if row.get("seq", 0) > previous
                and row.get("id") == actor
                and row.get("event") in (
                    "pose", "motion_plan", "motion_reaffirmed", "motion_stopped")
            )

    def actor_events(role: str, kind: str) -> list[dict]:
        return [row for row in report["events"][role]
                if row["event"] == kind and row["id"] == actor]

    # Arrange: the source's first city sample is rejected and the second
    # natural MainLoop callback creates the previously sampled Assistant path.
    PEER.select(owner)
    RESOURCES.start(owner)
    report["assistant_started"] = True
    report["city_callback"] = REPLAY.next_mainloop(
        owner, peer, args.backend_url, runner, 1)
    drain()
    assert not actor_events("owner", "motion_plan")
    report["plan_callback"] = REPLAY.next_mainloop(
        owner, peer, args.backend_url, runner, 2)
    PEER.select(owner)
    owner.wait(R + ".player.server_motion?.source==='assistant'")
    PEER.select(peer)
    peer.wait("JSON.parse(window.xlqy_transport_history(" + str(cursors["peer"])
              + ")).events.some(e=>e.event==='motion_plan'&&e.id==="
              + json.dumps(actor) + ")")
    drain()
    initial_plan = actor_events("owner", "motion_plan")[0]
    assert actor_events("peer", "motion_plan")[0]["movement_id"] == (
        initial_plan["movement_id"])
    report["sampled_destination"] = initial_plan["raw_dest"]
    report["sampled_before_manual_run"] = initial_plan["raw_dest"] == sample
    assert report["sampled_before_manual_run"]

    # Place the click two source frames before the next natural MainLoop.
    # One frame then proves movement without crossing that callback; the next
    # frame is the callback that must re-issue the old sampled destination.
    phase = PHASE.scheduler_phase(args.backend_url, runner)
    frames_until_callback = math.ceil(
        (phase["mainloop_next_due_ms"] - phase["sim_ms"]) / 40)
    assert phase["mainloop_counter"] == 2 and frames_until_callback >= 3
    report["pre_click_advance"] = REPLAY.advance_natural_pair(
        owner, peer, args.backend_url, runner, frames_until_callback - 2)
    drain()
    report["observations"] = {}
    report["observations"]["before_manual_run"] = observation(
        owner, peer, actor, args.backend_url, runner)
    before = report["observations"]["before_manual_run"]
    assert before["phase"]["mainloop_counter"] == 2
    assert before["owner"]["server_motion"]["movement_id"] == initial_plan["movement_id"]
    assert before["peer"]["visible"] is True

    # Act: this is an ordinary real Chrome pointer event on empty map ground.
    PEER.select(owner)
    local = owner.ev(R)
    target = choose_ground_click(local, sample)
    x, y = map_point(owner, *target["offset"])
    owner.pw("hover-at", str(x), str(y))
    owner.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")
    owner.pw("click-at", str(x), str(y))
    owner.ev("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true))))")
    old_request = before["owner"]["last_navigation_request"]
    changed = (
        "n&&true" if old_request is None else
        "n&&(Math.abs(n[0]-" + str(old_request[0]) + ")>1||"
        "Math.abs(n[1]-" + str(old_request[1]) + ")>1)"
    )
    owner.wait("(()=>{const n=" + R + ".player.last_navigation_request;"
               "return " + changed + ";})()")
    navigation_request = owner.ev(R + ".player.last_navigation_request")
    requested = [round(axis) for axis in navigation_request]
    assert all(abs(actual - expected) <= 2 for actual, expected in
               zip(requested, target["expected_world"], strict=True))
    report["pointer_action"] = {
        "driver": "real-pointer", "target": "map-ground", "screen": [x, y],
        "offset": target["offset"], "expected_world": target["expected_world"],
        "observed_navigation_request": requested,
    }
    PEER.select(peer)
    peer.wait("JSON.parse(window.xlqy_transport_history(" + str(cursors["peer"])
              + ")).events.some(e=>e.event==='pose'&&e.pose==='run'&&e.id==="
              + json.dumps(actor) + ")")
    drain()
    runs = [row for row in actor_events("peer", "pose")
            if row.get("pose") == "run" and row.get("raw_dest") == requested]
    assert runs, "accepted ground Run must be published to the nearby peer"
    report["manual_run_seq"] = runs[-1]["seq"]
    report["owner_cursor_after_run"] = cursors["owner"]
    report["observations"]["after_run"] = observation(
        owner, peer, actor, args.backend_url, runner)
    after_run = report["observations"]["after_run"]
    assert after_run["owner"]["server_motion"]["movement_id"] == initial_plan["movement_id"]
    assert after_run["phase"]["mainloop_counter"] == 2

    # One real 40 ms source frame advances both typed presentation tracks.
    # The server may leave peer world_x/y unchanged until a later snapshot;
    # this does not claim an authoritative checkpoint or C2sMove packet.
    motion_trace = REPLAY.advance_natural_pair(
        owner, peer, args.backend_url, runner, 1)
    PEER.select(peer)
    old_position = after_run["peer"]["render_position"]
    assert old_position is not None
    peer.wait("(()=>{const e=" + R + ".entities.find(e=>e.id==="
              + json.dumps(actor) + ");const p=e?.render_intent?.world_position;"
              "return p&&Math.hypot(p[0]-" + str(old_position[0])
              + ",p[1]-" + str(old_position[1]) + ")>1;})()")
    drain()
    report["observations"]["after_motion_sample"] = observation(
        owner, peer, actor, args.backend_url, runner)
    motion = report["observations"]["after_motion_sample"]
    assert motion["phase"]["mainloop_counter"] == 2
    report["motion_sample"] = {
        "basis": "owner-and-peer-typed-render-positions",
        "peer_from": old_position, "peer_to": motion["peer"]["render_position"],
        "natural_frames": motion_trace["frames"],
        "owner_predicted_before": after_run["owner"]["predicted"],
        "owner_predicted_after": motion["owner"]["predicted"],
        "raw_c2s_move_coverage": "not-observable-from-browser-history",
    }

    callback_before = motion["phase"]["mainloop_counter"]
    callback_trace = REPLAY.next_mainloop(owner, peer, args.backend_url, runner, 3)
    for role, browser in (("owner", owner), ("peer", peer)):
        PEER.select(browser)
        browser.wait("JSON.parse(window.xlqy_transport_history(" + str(cursors[role])
                     + ")).events.some(e=>e.event==='motion_reaffirmed'&&e.id==="
                     + json.dumps(actor) + ")")
    drain()
    reaffirms = {
        role: [row for row in actor_events(role, "motion_reaffirmed")
               if row["seq"] > (report["manual_run_seq"] if role == "peer"
                                else report["owner_cursor_after_run"])]
        for role in ("owner", "peer")
    }
    assert all(reaffirms.values())
    report["callback"] = {
        "origin": "natural-main-loop",
        "mainloop_counter_before": callback_before,
        "mainloop_counter_after": callback_trace["after"]["mainloop_counter"],
        "event_seq": {role: rows[0]["seq"] for role, rows in reaffirms.items()},
        "trace": callback_trace,
    }
    report["observations"]["after_callback"] = observation(
        owner, peer, actor, args.backend_url, runner)

    # The existing fixture's sampled endpoint is distant. Only the owner is
    # guaranteed to see the terminal typed Stand-equivalent motion stop. The
    # stationary peer's terminal visibility is recorded, never invented.
    report["route_end_probe"] = {
        "single_step_after_frames": TERMINAL_SINGLE_STEP_AFTER_FRAMES,
        "prior_inconclusive_report_sha256":
            "d3b5794cebf2328476878d44d9b0cc24200b88ebcbff520851d1edf450c086be",
        "prior_observation": "blocked Stop at loop frame 1095, next Plan five frames later",
        "single_step_count": 0,
    }
    frames_advanced = 0
    terminal = None
    while frames_advanced < args.max_terminal_frames:
        PEER.select(owner)
        predicted = owner.ev(R + ".player.predicted")
        step = terminal_probe_step(
            frames_advanced, args.max_terminal_frames, predicted,
            report["source_path"]["effective_end"],
        )
        REPLAY.advance_natural_pair(owner, peer, args.backend_url, runner, step)
        frames_advanced += step
        report["route_end_probe"]["single_step_count"] += int(step == 1)
        drain()
        arrived = [row for row in actor_events("owner", "motion_stopped")
                   if row["seq"] > report["callback"]["event_seq"]["owner"]
                   and row.get("reason") in ("arrived", "blocked")]
        if arrived:
            terminal = arrived[0]
            break
    if terminal is None:
        report["route_end"] = {
            "kind": "inconclusive-timeout", "natural_frames": frames_advanced,
            "last_phase": PHASE.scheduler_phase(args.backend_url, runner),
        }
        raise Inconclusive("no natural terminal typed motion stop within frame bound")
    report["observations"]["after_route_end_stand"] = observation(
        owner, peer, actor, args.backend_url, runner)
    owner_at_end = report["observations"]["after_route_end_stand"]["owner"]
    if owner_at_end["server_motion"] is not None or owner_at_end["moving"] is not False:
        report["route_end"] = {
            "kind": "inconclusive-stop-window", "natural_frames": frames_advanced,
            "owner_terminal_event_seq": terminal["seq"],
        }
        raise Inconclusive("typed stop arrived but the Stand pose was not sampled")
    peer_stop = [row for row in actor_events("peer", "motion_stopped")
                 if row["seq"] > report["callback"]["event_seq"]["peer"]
                 and row.get("reason") in ("arrived", "blocked")]
    terminal_peer = report["observations"]["after_route_end_stand"]["peer"]
    report["route_end"] = {
        "kind": "typed-motion-stopped-stand-pose",
        "natural_frames": frames_advanced,
        "event_seq": {"owner": terminal["seq"],
                      **({"peer": peer_stop[0]["seq"]} if peer_stop else {})},
        "peer_coverage": ("observed-stand" if peer_stop and terminal_peer["visible"]
                          else "out-of-visibility" if not terminal_peer["visible"]
                          else "inconclusive-visible-without-stop"),
        "raw_c2s_stand_coverage": "not-observable-from-browser-history",
    }
    report["checks"] = assess(report)


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("url", "backend-url", "expected-route", "expected-server-sha256",
                 "storage-namespace"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--server-pid", required=True, type=int)
    parser.add_argument("--natural-phase-fixture", action="store_true", required=True)
    parser.add_argument("--max-terminal-frames", type=int, default=4000)
    for name in ("server-binary", "fixture", "fixture-provenance", "work-dir", "out"):
        parser.add_argument("--" + name, required=True, type=Path)
    options = parser.parse_args(argv)
    assert 1 <= options.max_terminal_frames <= 10000
    return options


def main() -> None:
    args = parse_args()
    for field in ("server_binary", "fixture", "fixture_provenance", "work_dir", "out"):
        setattr(args, field, getattr(args, field).resolve())
    REPLAY.require_new_evidence_paths(args)
    report = {
        "status": "running", "browser_e2e": False, "probe_version": 1,
        "scope": "real ground Run inside natural Assistant route; two-account raw Run and reaffirm; owner terminal typed Stand-equivalent",
        "source": source_gate(),
        "server": ROAM.checked_server(args),
        "fixture": PEER.checked_fixture(
            args.fixture, args.fixture_provenance, args.storage_namespace),
        "limitations": [
            "Transport history records received S2C packets, not C2sMove or C2sStand.",
            "The movement sample uses owner and peer typed-render positions, not a raw C2sMove checkpoint.",
            "The stationary peer may leave visibility before terminal route completion; only owner terminal stop is required.",
        ],
    }
    command = subprocess.run(
        ["ps", "-p", str(args.server_pid), "-o", "command="],
        check=True, capture_output=True, text=True).stdout.strip()
    assert "--debug-start-paused" in shlex.split(command)
    report["server"]["start_paused_at_boot"] = True
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    owner, peer = GameBrowser(args.work_dir / "owner"), GameBrowser(args.work_dir / "peer")
    owner.work_dir.mkdir()
    peer.work_dir.mkdir()
    try:
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        report["chrome"] = subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True).stdout.strip()
        run(owner, peer, args, report)
        report.update(status="passed", browser_e2e=True)
    except Exception as error:
        report.update(status="inconclusive" if isinstance(error, Inconclusive) else "failed",
                      browser_e2e=False, error=repr(error))
        for role, browser in (("owner", owner), ("peer", peer)):
            if report.get(f"{role}_opened"):
                try:
                    PEER.select(browser)
                    report[f"{role}_failure_view"] = browser.ev(R)
                    report[f"{role}_failure_transport"] = PEER.history(browser, 0)
                    browser.pw("screenshot", "--filename", str(args.out / f"{role}-failure.png"))
                except Exception as diagnostic_error:
                    report[f"{role}_diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if report.get("assistant_started"):
            try:
                PEER.select(owner)
                RESOURCES.stop(owner)
            except Exception as error:
                report.update(status="failed", browser_e2e=False,
                              assistant_cleanup_error=repr(error))
        if report.get("paused"):
            try:
                REPLAY.server_clock(args.backend_url, "resume")
                for role, browser in (("owner", owner), ("peer", peer)):
                    if report.get(f"{role}_clock_paused"):
                        PEER.select(browser)
                        browser.ev("window.xlqy_time('resume',0);true")
                        browser.wait(R + ".timeline.paused===false")
            except Exception as error:
                report.update(status="failed", browser_e2e=False,
                              clock_cleanup_error=repr(error))
        for role, browser in (("peer", peer), ("owner", owner)):
            if report.get(f"{role}_opened"):
                try:
                    browser.pw("close")
                except Exception as error:
                    report.update(status="failed", browser_e2e=False,
                                  **{f"{role}_close_error": repr(error)})
        path = REPLAY.persist_report(args.out, report)
        print(json.dumps({"status": report["status"], "report": str(path),
                          "sha256": PEER.sha256(path)}), flush=True)
    if report["status"] != "passed":
        raise RuntimeError("manual Run Assistant browser proof or cleanup failed")


if __name__ == "__main__":
    main()
