"""Two-account Chrome proof of source-style remote manual Run presentation.

The repeated request uses only the debug-simulation `repeatrun x y` ingress:
it sends an ordinary C2sRun through server admission/broadcast without changing
the owner's walker. This proves the peer presentation of a controlled repeated
packet, not the timing of a naturally generated Assistant RandomMove packet.
"""

from __future__ import annotations

import argparse
import json
import math
import subprocess
import time
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import Request, urlopen

import assistant_motion_tools as MOTION
from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


def sidecar(filename: str):
    import importlib.util

    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module
CITY = MOTION.CITY
R = MOTION.R


def strict_path(backend: str, start: list[int], end: list[int],
                mounted: bool = False) -> dict | None:
    query = urlencode({
        "map": CITY.MAP_NAME, "start_x": start[0], "start_y": start[1],
        "end_x": end[0], "end_y": end[1],
        "mounted": str(mounted).lower(), "strict_source": "true",
    })
    try:
        with urlopen(backend.rstrip("/") + "/path?" + query, timeout=20) as response:
            assert response.status == 200
            assert response.headers.get("Content-Type", "").split(";", 1)[0] == (
                "application/vnd.google.flatbuffers"
            )
            path = MOTION.decode_source_path(response.read())
    except HTTPError as error:
        if error.code != 422:
            raise
        return None
    assert path["request_end"] == end
    return path


def distance(a: list[float], b: list[float]) -> float:
    return math.hypot(a[0] - b[0], a[1] - b[1])


def segment_ms(start: list[int], end: list[int], speed: int) -> float:
    assert 1 <= speed <= 10
    return 1000 * max(abs(end[0] - start[0]) / (50 * speed),
                      abs(end[1] - start[1]) / (25 * speed))


def source_step(start: list[int], end: list[int], speed: int,
                milliseconds: float) -> list[float]:
    def axis(a: int, b: int, span: float) -> float:
        return min(a + span, b) if a < b else max(a - span, b)

    return [axis(start[0], end[0], speed * milliseconds / 20),
            axis(start[1], end[1], speed * milliseconds / 40)]


def choose_path(backend: str, start: list[int], speed: int, busy: set[tuple[int, int]],
                *, exclude: set[tuple[int, int]] = frozenset(),
                detour: bool = False) -> dict:
    """Pick a short, visible, source-passable path whose first bend is observable."""
    grid = MOTION.source_map()
    col, row = MOTION.cell(start)
    candidates = []
    # The seeded Hangzhou street is open for about five cells. A truly bent
    # source path begins beyond that local patch, so search wider only for
    # the initial detour; the repeated targets remain short local routes.
    radius = 20 if detour else 5
    minimum = 6 if detour else 3
    maximum = 32 if detour else 8
    for dx in range(-radius, radius + 1):
        for dy in range(-radius, radius + 1):
            if not minimum <= abs(dx) + abs(dy) <= maximum:
                continue
            end = [(col + dx) * 64 + 32, (row + dy) * 32 + 16]
            if (tuple(end) in exclude or not MOTION.passable(grid, end)
                    or MOTION.cell(end) in busy):
                continue
            path = strict_path(backend, start, end)
            if path is None or path["target_was_blocked"]:
                continue
            waypoints = path["waypoints"]
            if len(waypoints) < 3 or any(MOTION.cell(point) in busy for point in waypoints):
                continue
            first = waypoints[0]
            first_ms = segment_ms(start, first, speed)
            if not 140 <= first_ms <= 1000:
                continue
            mid_ms = max(40, int(first_ms * 0.45))
            routed = source_step(start, first, speed, mid_ms)
            direct = source_step(start, end, speed, mid_ms)
            gap = distance(routed, direct)
            duration = sum(segment_ms(a, b, speed)
                           for a, b in zip([start, *waypoints[:-1]], waypoints, strict=True))
            if detour and (gap < 12 or duration < 1_200):
                continue
            candidates.append({"target": end, "path": path, "first_ms": first_ms,
                               "mid_ms": mid_ms, "route_mid": routed,
                               "direct_mid": direct, "gap": gap,
                               "duration_ms": duration})
    assert candidates, f"no strict source route fits the observed geometry from {start}"
    return max(candidates, key=lambda candidate: (
        candidate["gap"] if detour else candidate["duration_ms"],
        candidate["duration_ms"], len(candidate["path"]["waypoints"]),
    ))


FETCH_PROBE = r"""
(() => {
  const original = window.fetch.bind(window);
  const probe = {calls: [], failNext: false};
  window.__xlqyManualPathProbe = probe;
  window.fetch = (...args) => {
    const raw = typeof args[0] === 'string' ? args[0] : args[0]?.url;
    const url = new URL(raw, location.href);
    const watched = url.pathname === '/path' && url.searchParams.get('strict_source') === 'true';
    if (watched && probe.failNext) {
      probe.failNext = false;
      probe.calls.push({url: url.href, status: 422, injected: true});
      return Promise.resolve(new Response('test-induced no passable path', {status: 422}));
    }
    return original(...args).then(response => {
      if (watched) probe.calls.push({url: url.href, status: response.status, injected: false});
      return response;
    });
  };
  return true;
})()
""".strip()


def path_calls(browser: GameBrowser) -> list[dict]:
    MOTION.select(browser)
    return browser.ev("window.__xlqyManualPathProbe.calls")


def position(snapshot: dict) -> list[float]:
    # `world_x/y` are the authoritative entity snapshot. Manual PlayerRun
    # presentation intentionally follows its local source path between those
    # checkpoints; the render intent is the sprite position actually drawn.
    return list(snapshot["remote"]["render_intent"]["world_position"])


def fresh_transport_events(batch: dict, cursor: int) -> list[dict]:
    assert not batch["gap"] and batch["latest"] >= cursor, (
        "peer transport history lost packet evidence", batch)
    return [event for event in batch["events"] if event["seq"] > cursor]


def capture(browser: GameBrowser, actor_id: str, stage: str,
            report: dict, out: Path, state: int | None = None) -> dict:
    MOTION.select(browser)
    browser.wait("(()=>{const r=" + R + ";const e=r.entities.find(e=>e.id==="
                 + json.dumps(actor_id) + ");return r.player.sprite_drawn&&"
                 "e?.rendered_as==='sprite'&&e?.texture_url&&"
                 + ("true" if state is None else f"e.render_intent?.state==={state}")
                 + ";})()")
    snapshot = MOTION.actor_view(browser, actor_id)
    assert MOTION.peer_sprite_gate(snapshot, actor_id), (stage, snapshot)
    if state is not None:
        assert snapshot["remote"]["render_intent"]["state"] == state
    report.setdefault("snapshots", {})[stage] = snapshot
    browser.pw("screenshot", "--filename", str(out / f"peer-{stage}.png"))
    return snapshot


def wait_pose(browser: GameBrowser, cursor: int, actor_id: str,
              target: list[int]) -> None:
    deadline = time.monotonic() + 15
    while True:
        # Re-select between separate Pwright CLI invocations. Compare the
        # monotonic sequence in Python so a stale page/old matching Run cannot
        # satisfy the new packet assertion.
        MOTION.select(browser)
        batch = MOTION.history(browser, 0)
        fresh = fresh_transport_events(batch, cursor)
        if any(event.get("event") == "pose" and event.get("id") == actor_id
               and event.get("pose") == "run" and event.get("raw_dest") == target
               for event in fresh):
            return
        if time.monotonic() >= deadline:
            raise AssertionError(
                f"missing peer Run {target} after cursor {cursor}: {batch['events']}")
        time.sleep(0.1)


def assess(report: dict) -> dict[str, bool]:
    actor = report["actor_id"]
    runs = [event for event in report["peer_events"]
            if event.get("id") == actor and event.get("event") == "pose"
            and event.get("pose") == "run"]
    calls = report["path_calls"]
    snap = report["snapshots"]
    route = report["routes"]["first"]
    checks = {
        "two_real_accounts_and_visible_sprites": (
            report["accounts"]["owner"] != report["accounts"]["peer"]
            and all(socket["opened"] for socket in report["websockets"].values())
            and all(MOTION.peer_sprite_gate(value, actor) for value in snap.values())
        ),
        "raw_manual_runs_without_invented_motion_plan": (
            len(runs) >= 3
            and [run["raw_dest"] for run in runs[:3]] == [
                report["targets"][key] for key in ("first", "second", "third")]
            and all(1 <= run["speed"] <= 10 for run in runs[:3])
            and not any(event.get("id") == actor and event.get("event") == "motion_plan"
                        for event in report["peer_events"])
            and len([event for event in report["peer_events"]
                     if event.get("id") == actor and event.get("event") == "pose_applied"
                     and event.get("entity_found") is True]) >= 3
            and report["peer_transport_gap"] is False
        ),
        "strict_typed_route_not_a_straight_segment_or_snap": (
            len(route["path"]["waypoints"]) >= 3 and route["gap"] >= 12
            and distance(position(snap["initial_mid"]), route["route_mid"]) <= 7
            and distance(position(snap["initial_mid"]), route["direct_mid"]) >= 10
            and distance(position(snap["initial_mid"]), report["targets"]["first"]) > 30
            and calls[0]["status"] == 200 and not calls[0]["injected"]
        ),
        "repeated_run_turns_only_at_next_nonterminal_waypoint": (
            report["before_boundary_call_count"] == 1
            and distance(position(snap["before_boundary"]),
                         route["route_mid"]) <= 7
            and distance(position(snap["replan_boundary"]),
                         route["path"]["waypoints"][0]) <= 7
            and calls[1]["status"] == 200 and not calls[1]["injected"]
            and distance(position(snap["second_mid"]),
                         report["second_route_mid"]) <= 7
        ),
        "strict_422_holds_peer_despite_authoritative_motion": (
            report["same_cell_strict_status"] == 422
            and calls[2]["status"] == 422 and calls[2]["injected"]
            and distance(position(snap["held_before"]),
                         position(snap["held_after"])) <= 1
            and distance(report["owner_before_hold"],
                         report["owner_after_hold"]) >= 4
            and snap["held_after"]["remote"]["render_intent"]["state"] == 1
        ),
        "all_peer_queries_strict_and_only_expected_requests": (
            len(calls) == 3
            and all("strict_source=true" in call["url"] for call in calls)
            and [call["status"] for call in calls] == [200, 200, 422]
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def run(owner: GameBrowser, peer: GameBrowser, args, report: dict) -> None:
    players = report["fixture"]["players"]
    report["accounts"] = {role: row["account"] for role, row in players.items()}
    report["websockets"] = {}
    for role, browser in (("owner", owner), ("peer", peer)):
        report[f"{role}_opened"] = True
        report["websockets"][role] = MOTION.login_seeded(
            browser, args.url, players[role]["account"], players[role]["name"])
    actor_id = "entity/player/" + players["owner"]["name"]
    report["actor_id"] = actor_id
    capture(peer, actor_id, "baseline", report, args.out, 1)
    MOTION.select(owner)
    owner_start = [round(value) for value in owner.ev(R + ".player.confirmed")]
    # The debug xlqy_state hook is an unused UI placeholder (`{}`), not the
    # authoritative FBS world. Fresh unmounted characters are normalized to
    # source speed 4; the observed S2cPlayerRun speed is checked below too.
    assert owner.ev(R + ".character_state.mounted") is False
    speed = 4
    assert owner_start == players["owner"]["point"] and 1 <= speed <= 10
    report["owner_start"] = owner_start
    report["speed"] = speed
    MOTION.clock_pair(owner, peer, args.backend_url, "pause")
    report["paused"] = True

    # A real strict endpoint failure is attested separately; the later peer
    # fetch is deliberately fault-injected to exercise client fail-closed UI.
    query = urlencode({"map": CITY.MAP_NAME, "start_x": owner_start[0],
                       "start_y": owner_start[1], "end_x": owner_start[0],
                       "end_y": owner_start[1], "mounted": "false",
                       "strict_source": "true"})
    try:
        urlopen(args.backend_url.rstrip("/") + "/path?" + query, timeout=20)
    except HTTPError as error:
        report["same_cell_strict_status"] = error.code
    assert report.get("same_cell_strict_status") == 422

    busy = {MOTION.cell([row["world_x"], row["world_y"]])
            for row in owner.ev(R)["entities"] if row["id"] != actor_id}
    first = choose_path(args.backend_url, owner_start, speed, busy, detour=True)
    second = choose_path(args.backend_url, first["path"]["waypoints"][0], speed,
                         busy, exclude={tuple(first["target"])})
    third_route = choose_path(args.backend_url, second["path"]["waypoints"][0],
                              speed, busy, exclude={tuple(second["target"])})
    third = third_route["target"]
    report["routes"] = {"first": first, "second": second, "third": third_route}
    report["targets"] = {"first": first["target"],
                         "second": second["target"], "third": third}
    report["initial_owner_map"] = owner.ev(R + ".map_name")
    report["initial_peer_map"] = peer.ev(R + ".map_name")
    assert report["initial_owner_map"] == report["initial_peer_map"] == CITY.MAP_NAME

    MOTION.select(peer)
    assert peer.ev(FETCH_PROBE) is True
    before_first_run = MOTION.history(peer, 0)
    cursor = before_first_run["latest"]
    report["peer_transport_before_first_run"] = before_first_run
    assert not any(event.get("event") == "pose" and event.get("id") == actor_id
                   and event.get("pose") == "run"
                   for event in before_first_run["events"])
    report["peer_events"] = []
    report["peer_transport_gap"] = False

    def drain() -> None:
        nonlocal cursor
        batch = MOTION.history(peer, 0)
        fresh = fresh_transport_events(batch, cursor)
        cursor = batch["latest"]
        report["peer_events"].extend(fresh)

    MOTION.select(owner)
    owner.ev("window.xlqy_cmd(" + json.dumps(
        f"walk {first['target'][0]} {first['target'][1]}") + ");true")
    # `walk` queues an asynchronous typed path fetch. Keep the owner visible
    # until its real movement frame sends C2sRun before selecting the peer.
    # Otherwise a paused hidden owner can leave the command queued throughout
    # the peer packet wait and only send it during failure diagnostics.
    owner.wait("(()=>{const p=" + R + ".player;return p.run_active&&"
               f"p.route_destination?.[0]==={first['target'][0]}&&"
               f"p.route_destination?.[1]==={first['target'][1]};" + "})()")
    wait_pose(peer, cursor, actor_id, first["target"])
    capture(peer, actor_id, "initial_route", report, args.out, 2)
    drain()
    first_run = next(event for event in report["peer_events"]
                     if event.get("id") == actor_id and event.get("event") == "pose"
                     and event.get("pose") == "run")
    assert first_run["speed"] == speed, first_run
    assert len(path_calls(peer)) == 1
    MOTION.clock_pair(owner, peer, args.backend_url, "advance", first["mid_ms"])
    capture(peer, actor_id, "initial_mid", report, args.out, 2)

    # A second normal C2sRun arrives while Run is active. The test command
    # intentionally does not modify the local walker or the server's gates.
    MOTION.select(owner)
    owner.ev("window.xlqy_cmd(" + json.dumps(
        f"repeatrun {second['target'][0]} {second['target'][1]}") + ");true")
    wait_pose(peer, cursor, actor_id, second["target"])
    drain()
    capture(peer, actor_id, "before_boundary", report, args.out, 2)
    report["before_boundary_call_count"] = len(path_calls(peer))
    assert report["before_boundary_call_count"] == 1
    remaining = math.ceil(first["first_ms"] - first["mid_ms"]) + 20
    MOTION.clock_pair(owner, peer, args.backend_url, "advance", remaining)
    MOTION.select(peer)
    peer.wait("window.__xlqyManualPathProbe.calls.length===2")
    capture(peer, actor_id, "replan_boundary", report, args.out, 2)
    drain()
    report["second_route_mid"] = source_step(
        first["path"]["waypoints"][0], second["path"]["waypoints"][0],
        speed, second["mid_ms"])
    MOTION.clock_pair(owner, peer, args.backend_url, "advance", second["mid_ms"])
    capture(peer, actor_id, "second_mid", report, args.out, 2)

    MOTION.select(peer)
    peer.ev("window.__xlqyManualPathProbe.failNext=true;true")
    MOTION.select(owner)
    owner.ev("window.xlqy_cmd(" + json.dumps(
        f"repeatrun {third[0]} {third[1]}") + ");true")
    wait_pose(peer, cursor, actor_id, third)
    drain()
    assert len(path_calls(peer)) == 2
    remaining = math.ceil(second["first_ms"] - second["mid_ms"]) + 20
    MOTION.clock_pair(owner, peer, args.backend_url, "advance", remaining)
    MOTION.select(peer)
    peer.wait("window.__xlqyManualPathProbe.calls.length===3")
    capture(peer, actor_id, "held_before", report, args.out, 1)
    MOTION.select(owner)
    report["owner_before_hold"] = owner.ev(R + ".player.confirmed")
    for _ in range(5):
        MOTION.clock_pair(owner, peer, args.backend_url, "advance", 100)
        MOTION.select(owner)
        report["owner_after_hold"] = owner.ev(R + ".player.confirmed")
        if distance(report["owner_before_hold"], report["owner_after_hold"]) >= 4:
            break
    capture(peer, actor_id, "held_after", report, args.out, 1)
    drain()
    report["path_calls"] = path_calls(peer)
    report["checks"] = assess(report)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("url", "backend-url", "expected-route", "expected-server-sha256",
                 "storage-namespace"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--server-pid", required=True, type=int)
    for name in ("server-binary", "fixture", "fixture-provenance", "work-dir", "out"):
        parser.add_argument("--" + name, required=True, type=Path)
    args = parser.parse_args()
    for name in ("server_binary", "fixture", "fixture_provenance", "work_dir", "out"):
        setattr(args, name, getattr(args, name).resolve())
    assert not args.work_dir.exists() and not args.out.exists(), "preserve earlier evidence"
    report = {
        "status": "running", "browser_e2e": False,
        "scope": "real two-account manual Run, deferred repeat, strict typed path and 422 hold",
        "limitations": [
            "The repeat is a controlled debug-only normal C2sRun, not natural Assistant timing.",
            "The 422 on the peer's third request is browser fault injection; a separate real "
            "same-cell server request proves the strict endpoint's 422 contract.",
            "Mount and same-map team relay need separate scenarios.",
        ],
        "fixture": MOTION.checked_fixture(args.fixture, args.fixture_provenance,
                                        args.storage_namespace),
        "server": MOTION.validate_isolated_backend(
            args.url, args.backend_url, args.expected_route, args.server_pid,
            args.server_binary, args.expected_server_sha256, args.storage_namespace),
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
                    MOTION.select(browser)
                    report[f"{role}_failure_render"] = browser.ev(R)
                    report[f"{role}_failure_transport"] = MOTION.history(browser, 0)
                    browser.pw("screenshot", "--filename",
                               str(args.out / f"{role}-failure.png"))
                    if role == "peer":
                        report["path_calls"] = path_calls(browser)
                except Exception as diagnostic_error:  # noqa: BLE001
                    report[f"{role}_diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if report.get("paused"):
            try:
                MOTION.clock_pair(owner, peer, args.backend_url, "resume")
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
                          "sha256": MOTION.sha256(path)}, ensure_ascii=False), flush=True)
    if report["status"] != "passed":
        raise RuntimeError("two-account manual Run path proof failed")


if __name__ == "__main__":
    main()
