"""Real two-account Chrome proof of two natural same-Run reaffirm callbacks.

The controlled clock arranges callback time. No Run packet, destination,
movement ID, speed, path, or presentation is injected by this probe.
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
from urllib.request import Request, urlopen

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


CONTRACT = sibling("assistant-reaffirm-peer-contract.py")
SYNCHRONY = sibling("assistant-peer-synchrony-contract.py")
PEER = sibling("assistant-peer-motion-pwright.py")
PHASE = sibling("assistant-roam-same-cell-vacancy-pwright.py")
ROAM, LIVE, CITY, RESOURCES = PEER.ROAM, PEER.LIVE, PEER.CITY, PEER.RESOURCES


def server_clock(backend: str, command: str, milliseconds: int = 0) -> None:
    assert command in ("pause", "advance", "resume")
    suffix = f"/{command}" + (f"/{milliseconds}" if command == "advance" else "")
    with urlopen(Request(backend.rstrip("/") + "/debug/simulation" + suffix,
                         method="POST"), timeout=30) as response:
        assert response.status == 204 and not response.read()


def advance_pair(owner: GameBrowser, peer: GameBrowser, backend: str, milliseconds: int) -> None:
    # Present both clocks at the new logical instant before delivering the
    # corresponding server plan/heartbeat. Otherwise the hidden peer may
    # anchor that new plan at its old time, then immediately age it by a full
    # advance when activated, skipping the first waypoint measurement.
    advance_render_clocks(owner, peer, milliseconds)
    server_clock(backend, "advance", milliseconds)


def advance_render_clocks(owner: GameBrowser, peer: GameBrowser, milliseconds: int) -> None:
    for browser in (owner, peer):
        PEER.select(browser)
        before = browser.ev(R + ".timeline")
        assert before["paused"] is True
        browser.ev(f"window.xlqy_time('advance',{milliseconds});true")
        expected = before["seconds"] + milliseconds / 1000
        browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")


def advance_natural_pair(owner: GameBrowser, peer: GameBrowser, backend: str,
                         runner_name: str, frames: int) -> dict:
    advance_render_clocks(owner, peer, frames * 40)
    return PHASE.advance_natural_frames(backend, frames, runner_name, browsers=())


def initialize_mainloop(owner: GameBrowser, peer: GameBrowser, backend: str,
                        runner_name: str) -> dict:
    before = PHASE.scheduler_phase(backend, runner_name)
    assert before["mainloop_counter"] == 0, "initialize before the first MainLoop callback"
    trace = {"before": before}
    if before["mainloop_initialized"] == 0:
        frames = math.ceil((before["next_assistant_poll_due_ms"] - before["sim_ms"]) / 40)
        assert 0 < frames <= 3, "first ordinary 100ms assistant poll must be next"
        trace["initialize"] = advance_natural_pair(owner, peer, backend, runner_name, frames)
    after = PHASE.scheduler_phase(backend, runner_name)
    assert after["mainloop_initialized"] == 1 and after["mainloop_counter"] == 0
    assert after["mainloop_last_ms"] <= after["sim_ms"] < after["mainloop_next_due_ms"]
    trace["after"] = after
    return trace


def next_mainloop(owner: GameBrowser, peer: GameBrowser, backend: str,
                  runner_name: str, counter: int) -> dict:
    before = PHASE.scheduler_phase(backend, runner_name)
    assert before["mainloop_initialized"] == 1 and before["mainloop_counter"] == counter - 1
    frames = math.ceil((before["mainloop_next_due_ms"] - before["sim_ms"]) / 40)
    assert 0 < frames <= 25
    trace = advance_natural_pair(owner, peer, backend, runner_name, frames)
    assert trace["after"]["mainloop_counter"] == counter
    return trace


def prepare_accounts(owner: GameBrowser, peer: GameBrowser, args, report: dict) -> None:
    # Do not mix a running server clock with a hidden, frozen browser during
    # the second account's login. That can age the peer's first Run sample
    # past the first waypoint before the measured advance loop begins.
    server_clock(args.backend_url, "pause")
    report["paused"] = True
    report["websockets"] = {}
    report["clock_setup"] = {"server_paused_before_login": True,
                             "advance_order": ["owner_render", "peer_render", "server"]}
    for role, browser in (("owner", owner), ("peer", peer)):
        report[f"{role}_opened"] = True
        player = report["fixture"]["players"][role]
        report["websockets"][role] = PEER.login_seeded(
            browser, args.url, player["account"], player["name"])
        PEER.select(browser)
        browser.ev("window.xlqy_time('pause',0);true")
        browser.wait(R + ".timeline.paused===true")
        report[f"{role}_clock_paused"] = True
        report["clock_setup"][role] = browser.ev(R + ".timeline")


def sample(owner: GameBrowser, peer: GameBrowser, actor: str, milliseconds: int,
           plan_server_time_ms: int, server_phase: dict | None = None) -> dict:
    PEER.select(owner)
    local = owner.ev(R)
    PEER.select(peer)
    remote = PEER.actor_view(peer, actor)
    peer_clock = peer.ev(R + ".timeline")
    row = remote["remote"] or {}
    intent = row.get("render_intent") or {}
    return {
        "t_ms": milliseconds, "owner": list(local["player"]["predicted"]),
        "owner_render_time_ms": round(local["timeline"]["seconds"] * 1000),
        "peer_render_time_ms": round(peer_clock["seconds"] * 1000),
        "both_render_clocks_paused": local["timeline"]["paused"] and peer_clock["paused"],
        "server_clock_ms": server_phase["sim_ms"] if server_phase else plan_server_time_ms + milliseconds,
        "server_clock_basis": "read-only scheduler phase" if server_phase else
                              "derived: received plan server_time_ms + controlled advances",
        "server_phase": server_phase,
        "peer": intent.get("world_position"),
        "peer_position_basis": "render_intent.world_position",
        "peer_authoritative": [row.get("world_x"), row.get("world_y")],
        "owner_motion_id": (local["player"].get("server_motion") or {}).get("movement_id"),
        "owner_drawn": local["player"]["sprite_drawn"] is True,
        "peer_sprite": PEER.peer_sprite_gate(remote, actor),
        "peer_state": intent.get("state"),
        "peer_frame_url": row.get("frame_url"),
    }


def assess_report(report: dict, require_synchrony: bool) -> None:
    """Retain the six original gates; opt in to the seventh q7 gate."""
    report["checks"] = CONTRACT.assess(report)
    if require_synchrony:
        assert len(report["checks"]) == 6 and all(report["checks"].values()), report["checks"]
        try:
            report["checks"].update(SYNCHRONY.assess(report))
        except AssertionError as error:
            # Keep the failed seventh gate in the new evidence directory.
            if error.args and isinstance(error.args[0], dict):
                report["checks"].update(error.args[0])
            raise
        assert len(report["checks"]) == 7 and all(report["checks"].values()), report["checks"]


def run(owner: GameBrowser, peer: GameBrowser, args, report: dict) -> None:
    players = report["fixture"]["players"]
    report["accounts"] = {role: row["account"] for role, row in players.items()}
    prepare_accounts(owner, peer, args, report)
    actor = "entity/player/" + players["owner"]["name"]
    report["actor_id"] = actor
    PEER.select(owner)
    local = owner.ev(R)
    report["start"] = [round(value) for value in local["player"]["confirmed"]]
    PEER.select(peer)
    baseline = PEER.actor_view(peer, actor)
    report["render_ready"] = local["player"]["sprite_drawn"] and PEER.peer_sprite_gate(baseline, actor)
    assert report["start"] == players["owner"]["point"] and report["render_ready"]
    PEER.clock_pair(owner, peer, args.backend_url, "pause")
    report["paused"] = True
    report["source_path"] = LIVE.path_request(args.backend_url, report["start"], CONTRACT.RAW_DESTINATION)
    runner_name = players["owner"]["name"]
    report["mainloop_initialization"] = initialize_mainloop(owner, peer, args.backend_url, runner_name)
    PEER.select(owner)
    report["config"] = ROAM.configure_roam_only(owner)
    cursors = {}
    for role, browser in (("owner", owner), ("peer", peer)):
        PEER.select(browser)
        cursors[role] = PEER.history(browser, 0)["latest"]
    report["events"] = {"owner": [], "peer": []}
    report["transport_gap"] = {"owner": False, "peer": False}
    report["transport_start"] = dict(cursors)

    def drain() -> None:
        for role, browser in (("owner", owner), ("peer", peer)):
            PEER.select(browser)
            before = cursors[role]
            batch = PEER.history(browser, before)
            observed_clock = browser.ev(R + ".timeline")
            observed_phase = PHASE.scheduler_phase(args.backend_url, runner_name)
            assert observed_clock["paused"] is True
            cursors[role] = batch["latest"]
            report["transport_gap"][role] |= batch["gap"]
            report["events"][role].extend(dict(row, client_observed_render_time_ms=
                                              round(observed_clock["seconds"] * 1000),
                                              observed_server_phase=observed_phase)
                                         for row in batch["events"]
                                         if row.get("seq", 0) > before
                                         and row.get("id") == actor and row.get("event") in (
                                             "motion_plan", "motion_reaffirmed", "motion_stopped"))

    PEER.select(owner)
    RESOURCES.start(owner)
    report["assistant_started"] = True
    report["run_id_before"] = owner.ev(S + ".run_id")
    report["city_callback"] = next_mainloop(owner, peer, args.backend_url, runner_name, 1)
    time.sleep(0.08)
    drain()
    report["city_events"] = list(report["events"]["owner"])
    assert not report["city_events"]
    report["plan_callback"] = next_mainloop(owner, peer, args.backend_url, runner_name, 2)
    PEER.select(owner)
    owner.wait(R + ".player.server_motion?.source==='assistant'")
    PEER.select(peer)
    peer.wait("JSON.parse(window.xlqy_transport_history(" + str(cursors["peer"])
              + ")).events.some(e=>e.event==='motion_plan'&&e.id===" + json.dumps(actor) + ")")
    drain()
    plan_server_time_ms = next(row["server_time_ms"] for row in report["events"]["owner"]
                               if row["event"] == "motion_plan")
    report["samples"] = [sample(owner, peer, actor, 0, plan_server_time_ms,
                                PHASE.scheduler_phase(args.backend_url, runner_name))]
    peer.pw("screenshot", "--filename", str(args.out / "peer-plan.png"))
    captured = 0
    for index in range(1, 23):
        trace = advance_natural_pair(owner, peer, args.backend_url, runner_name, 3)
        report.setdefault("natural_sample_advances", []).append(trace)
        time.sleep(0.04)
        drain()
        report["samples"].append(sample(owner, peer, actor, index * 120, plan_server_time_ms,
                                        PHASE.scheduler_phase(args.backend_url, runner_name)))
        count = sum(row["event"] == "motion_reaffirmed" for row in report["events"]["peer"])
        if count > captured:
            peer.pw("screenshot", "--filename", str(args.out / f"peer-reaffirm-{count}.png"))
            captured = count
    PEER.select(owner)
    report["run_id_after"] = owner.ev(S + ".run_id")
    assess_report(report, getattr(args, "require_synchrony", False))


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("url", "backend-url", "expected-route", "expected-server-sha256", "storage-namespace"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--server-pid", required=True, type=int)
    parser.add_argument("--natural-phase-fixture", action="store_true", required=True)
    parser.add_argument("--require-synchrony", action="store_true",
                        help="q7: also require owner and peer actual draws to stay synchronized")
    for name in ("server-binary", "fixture", "fixture-provenance", "work-dir", "out"):
        parser.add_argument("--" + name, required=True, type=Path)
    return parser.parse_args(argv)


def require_new_evidence_paths(args: argparse.Namespace) -> None:
    assert not args.work_dir.exists() and not args.out.exists(), "preserve earlier evidence"


def persist_report(out: Path, report: dict) -> Path:
    path = out / "report.json"
    path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return path


def main() -> None:
    args = parse_args()
    for field in ("server_binary", "fixture", "fixture_provenance", "work_dir", "out"):
        setattr(args, field, getattr(args, field).resolve())
    require_new_evidence_paths(args)
    source = SOURCE / "GameClient/Src/Assistant.cpp"
    assert "GpSpc->DoRun(m_RandomX, m_RandomY);" in source.read_text(encoding="latin-1")
    report = {
        "status": "running", "browser_e2e": False,
        "probe_version": 3,
        "scope": "two natural Assistant same-Run callbacks, typed owner/near-peer transport and poses",
        "source": {"assistant_cpp_sha256": PEER.sha256(source)},
        "server": ROAM.checked_server(args),
        "fixture": PEER.checked_fixture(args.fixture, args.fixture_provenance, args.storage_namespace),
        "limitations": ["Controlled time arranges callbacks; only nearby peer visibility is covered.",
                        "Manual Run has no typed movement ID and is covered by a separate probe."],
    }
    if args.require_synchrony:
        report["probe_version"] = 4
        report["scope"] += "; q7 drawn-pose synchronization at shared server time"
    command = subprocess.run(["ps", "-p", str(args.server_pid), "-o", "command="],
                             check=True, capture_output=True, text=True).stdout.strip()
    assert "--debug-start-paused" in shlex.split(command), "freeze phase before listener startup"
    report["server"]["start_paused_at_boot"] = True
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    owner, peer = GameBrowser(args.work_dir / "owner"), GameBrowser(args.work_dir / "peer")
    owner.work_dir.mkdir()
    peer.work_dir.mkdir()
    try:
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        report["chrome"] = subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True).stdout.strip()
        run(owner, peer, args, report)
        report.update(status="passed", browser_e2e=True)
    except Exception as error:
        report.update(status="failed", browser_e2e=False, error=repr(error))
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
                report.update(status="failed", browser_e2e=False, assistant_cleanup_error=repr(error))
        if report.get("paused"):
            try:
                server_clock(args.backend_url, "resume")
                for role, browser in (("owner", owner), ("peer", peer)):
                    if report.get(f"{role}_clock_paused"):
                        PEER.select(browser)
                        browser.ev("window.xlqy_time('resume',0);true")
                        browser.wait(R + ".timeline.paused===false")
            except Exception as error:
                report.update(status="failed", browser_e2e=False, clock_cleanup_error=repr(error))
        for role, browser in (("peer", peer), ("owner", owner)):
            if report.get(f"{role}_opened"):
                try:
                    browser.pw("close")
                except Exception as error:
                    report.update(status="failed", browser_e2e=False, **{f"{role}_close_error": repr(error)})
        path = persist_report(args.out, report)
        print(json.dumps({"status": report["status"], "report": str(path), "sha256": PEER.sha256(path)}), flush=True)
    if report["status"] != "passed":
        raise RuntimeError("two-account reaffirm proof or cleanup failed")


if __name__ == "__main__":
    main()
