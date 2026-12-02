"""Real Chrome proof that a source NPC's Stand→Run vacates its current cell.

Two isolated accounts arrange a real, stationary source enemy on a planned
RandomMove waypoint. Once the authoritative blocked stop is observed, the lure
account arms pet-targeted AI through a debug-only typed command. By default,
one debug scheduling barrier calls the ordinary source AI pass while the
simulation clock is paused; this controlled mode does not prove natural 1 Hz
ordering. With --natural-ai-scheduler, the ordinary timer resumes instead,
and a read-only atomic sample catches its Run before freezing the clock.
Adding --natural-phase-fixture instead starts the server paused and advances
acknowledged ordinary 40 ms frames, with no resume or explicit AI barrier.
All modes require the same actor's typed Run route to originate at the exact
blocked x/y, then the same Assistant run to traverse that cell while the NPC
still occupies its source grid cell. A changed pose alone or a later NPC that
has already left the cell cannot satisfy the contract.
"""

from __future__ import annotations

import os
import argparse
import hashlib
import importlib.util
import json
import shlex
import subprocess
import time
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlencode
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# The original C++ client source is not part of this repository; point
# XLQY_ORIGINAL_SOURCE at a local checkout to run the source gates.
ORIGINAL_SOURCE_ROOT = Path(
    os.environ.get("XLQY_ORIGINAL_SOURCE", "/path/to/original-source")
)


ROOT = Path(__file__).resolve().parents[2]
R = "JSON.parse(window.xlqy_render())"
S = R + ".assistant_status_ui"
ACTOR_ID = "entity/npc-spawn/debug-combat-showcase/蓝灵兽/000"
RUNNER_POINT = [8720, 9328]
LURE_POINT = [8864, 9296]
PET_POINT = [LURE_POINT[0] - 64, LURE_POINT[1] - 32]
BLOCKED_POINT = [9120, 9328]


class FocusedGameBrowser(GameBrowser):
    def activate(self):
        """Retry one CDP reattach timeout; persistent/missing tabs still fail."""
        try:
            super().activate()
        except RuntimeError as error:
            if "failed to reattach tab: Timeout waiting for response" not in str(error):
                raise
            time.sleep(0.25)
            super().activate()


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
IMMUTABLE_M_WASM = (
    ROOT / ".artifacts/web-pair-proof-20261010m/site/"
    "xlqy-bevy-ae73c17f8d4b9421_bg.wasm"
)
IMMUTABLE_M_WASM_SHA256 = (
    "816dfa5d1cd38c8e09038766d3be0eeb635006697cb131b9c2a57fba033daa81"
)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def rendered_player_position(render: dict) -> list[int]:
    """Read the drawn walker position, not the last server confirmation.

    game_render uses walker.pos for the camera/local sprite and exposes it as
    player.predicted; player.confirmed is walker.last_server and may stay at
    the plan origin during an otherwise visible server-motion animation.
    """
    player = render["player"]
    position = [round(value) for value in player["predicted"]]
    camera = render["camera"]
    assert abs(camera["player_x"] - player["predicted"][0]) < 0.01
    assert abs(camera["player_y"] - player["predicted"][1]) < 0.01
    return position


def source_gate() -> dict:
    source = ROAM.source_gate()
    npc_path = ORIGINAL_SOURCE_ROOT / "blade2/src/KmNpc.cpp"
    text = npc_path.read_text(encoding="latin-1")
    run = text.split("void KmNpc::DoRun(int X, int Y)", 1)[1].split(
        "void KmNpc::DoAttack", 1
    )[0]
    assert run.index("ChangeState(NPC_RUN);") < run.index("SetObst(0);")
    assert "if (!FindPath(X, Y))" in run
    assert "m_Speed == 0" in run
    on_run = text.split("void KmNpc::OnRun()", 1)[1].split(
        "void KmNpc::OnAttack()", 1
    )[0]
    assert "if (m_Path.m_Index + 1 == m_Path.m_Length)" in on_run
    consumed_node = on_run.index("m_Path.m_Index++;")
    assert (consumed_node < on_run.index("NextX = m_Path.GetX();", consumed_node)
            < on_run.index("m_X += m_Speed << 1;"))
    server_world = ROOT / "server/crates/server/src/world.rs"
    pet_spawn = server_world.read_text(encoding="utf-8")
    assert "player.x.saturating_sub(64)" in pet_spawn
    assert "player.y.saturating_sub(32)" in pet_spawn
    callback_clock = ROOT / "server/crates/server/src/assistant/medicine/clock.rs"
    assert "now_ms.saturating_sub(last) < 1_000" in callback_clock.read_text(
        encoding="utf-8"
    )
    source["stand_to_run_obstacle_clear"] = "KmNpc.cpp:242-279"
    source["same_frame_nonterminal_step"] = "KmNpc.cpp:637-759"
    source["kmnpc_cpp_sha256"] = sha256(npc_path)
    source["server_pet_spawn_offset_sha256"] = sha256(server_world)
    source["one_second_main_loop_clock_sha256"] = sha256(callback_clock)
    ai_step = ROOT / "server/crates/server/src/ws/source_ai_step.rs"
    step_source = ai_step.read_text(encoding="utf-8")
    movement_runtime = ROOT / "server/crates/server/src/world/npc_navigation/runtime.rs"
    runtime_source = movement_runtime.read_text(encoding="utf-8")
    assert "crate::world::tick_once(&state.world).await" in step_source
    assert "world.simulation_clock.is_paused()" in step_source
    assert "actor.ai_timer == 0" in step_source
    assert "actor.ai_timer == before.1 + 1" in step_source
    assert "x-xlqy-debug-source-ai-pass" in step_source
    assert "source actor state requires debug simulation" in step_source
    assert "x-xlqy-debug-actor-active-ai" in step_source
    assert "map.debug_last_npc_movement_pass_ms() >= simulation_time_ms" in step_source
    assert "self.last_npc_movement_pass_ms = now_ms;" in runtime_source
    assert "deadline += std::time::Duration::from_millis(40);" in pet_spawn
    assert "frame = (frame + 1) % 25;" in pet_spawn
    assert "tick_once(&world).await" in pet_spawn
    ws_source = (ROOT / "server/crates/server/src/ws.rs").read_text(encoding="utf-8")
    assert (ws_source.index("if debug_simulation {")
            < ws_source.index("/debug/simulation/source-npc-position")
            < ws_source.index("Ok(router"))
    source["controlled_source_ai_step_sha256"] = sha256(ai_step)
    source["npc_movement_pass_sha256"] = sha256(movement_runtime)
    source["natural_25_frame_tick_sha256"] = sha256(server_world)
    return source


def checked_fixture(declaration: Path, provenance: Path, namespace: str) -> dict:
    world = json.loads(declaration.read_text(encoding="utf-8"))
    seeded = json.loads(provenance.read_text(encoding="utf-8"))
    assert world["format"] == "xlqy-test-world"
    assert world["id"] == seeded["world_id"] == "assistant/roam-same-cell-vacancy"
    assert seeded["declaration_sha256"] == sha256(declaration)
    assert seeded["storage_namespace"] == namespace
    assert world["random_seed"] == seeded["random_seed"] == 0
    assert world["clock"] == seeded["clock"] == {
        "kind": "controlled", "unix_ms": 1787788800000,
    }
    assert len(world["accounts"]) == seeded["resolved"]["character_count"] == 2
    players = {}
    for role, account in zip(("runner", "lure"), world["accounts"], strict=True):
        assert account["password"] == {"kind": "test-default"}
        assert len(account["characters"]) == 1
        character = account["characters"][0]
        assert character["archetype"] == "fresh-character"
        assert character["location"]["map"] == CITY.MAP_NAME
        players[role] = {
            "account": account["id"], "name": character["name"],
            "point": [character["location"]["x"], character["location"]["y"]],
        }
    assert players["runner"]["point"] == RUNNER_POINT
    assert players["lure"]["point"] == LURE_POINT
    assert 300 < abs(BLOCKED_POINT[0] - PET_POINT[0]) < 400
    assert abs(BLOCKED_POINT[1] - PET_POINT[1]) < 200
    pet = [
        {"slot": "pet", "item": "雪刃虎", "pet_level": 80, "pet_faith": 220}
    ]
    assert world["accounts"][0]["characters"][0]["equipment"] == pet
    assert world["accounts"][1]["characters"][0]["equipment"] == pet
    assert len(seeded["initial_player_revisions"]) == 2
    grid = LIVE.source_map()
    assert all(LIVE.passable(grid, point) for point in
               (RUNNER_POINT, LURE_POINT, PET_POINT, BLOCKED_POINT))
    assert LIVE.cell(LURE_POINT) != LIVE.cell(BLOCKED_POINT)
    return {
        "declaration_sha256": seeded["declaration_sha256"],
        "provenance_sha256": sha256(provenance),
        "namespace": namespace, "players": players,
        "obstacle_sha256": hashlib.sha256(grid["raw"]).hexdigest(),
    }


def history(browser: GameBrowser, cursor: int) -> dict:
    batch = browser.ev(f"JSON.parse(window.xlqy_transport_history({cursor}))")
    assert batch["schema_version"] == 1 and batch["gap"] is False
    assert batch["latest"] >= cursor
    return batch


def clock_pair(runner: GameBrowser, lure: GameBrowser, backend: str,
               command: str, milliseconds: int = 0) -> None:
    assert command in ("pause", "advance", "resume")
    before = {}
    for role, browser in (("runner", runner), ("lure", lure)):
        browser.activate()
        browser.ev("window.xlqy_time('advance',0);true")
        before[role] = browser.ev(R + ".timeline.seconds")
    suffix = f"/{command}" + (f"/{milliseconds}" if command == "advance" else "")
    with urlopen(Request(backend.rstrip("/") + "/debug/simulation" + suffix,
                         method="POST"), timeout=30) as response:
        assert response.status == 204 and not response.read()
    for role, browser in (("runner", runner), ("lure", lure)):
        browser.activate()
        browser.ev("window.xlqy_time(" + json.dumps(command) + ","
                   + str(milliseconds) + ");true")
        if command == "advance":
            expected = before[role] + milliseconds / 1000
            browser.wait(f"Math.abs({R}.timeline.seconds-{expected})<0.0005")
        else:
            browser.wait(R + ".timeline.paused==="
                         + str(command == "pause").lower())
    runner.activate()


def pause_server_first(runner: GameBrowser, lure: GameBrowser, backend: str) -> None:
    """Freeze the NPC immediately after Chrome sees Run, then sync UI clocks."""
    with urlopen(Request(backend.rstrip("/") + "/debug/simulation/pause",
                         method="POST"), timeout=30) as response:
        assert response.status == 204 and not response.read()
    for browser in (runner, lure):
        browser.activate()
        browser.ev("window.xlqy_time('pause',0);true")
        browser.wait(R + ".timeline.paused===true")
    runner.activate()


def resume_server_last(runner: GameBrowser, lure: GameBrowser, backend: str) -> None:
    """Prepare both browser clocks before releasing the 1 Hz server tick.

    No CDP round trip is allowed between resuming the server and polling the
    authoritative Run state: a valid short Run must not be lost to tab sync.
    """
    for browser in (runner, lure):
        browser.activate()
        browser.ev("window.xlqy_time('resume',0);true")
        browser.wait(R + ".timeline.paused===false")
    runner.activate()
    with urlopen(Request(backend.rstrip("/") + "/debug/simulation/resume",
                         method="POST"), timeout=30) as response:
        assert response.status == 204 and not response.read()


def scheduler_phase(backend: str, runner_name: str = "") -> dict:
    """Read natural-loop acknowledgements; this endpoint cannot advance time."""
    suffix = "?" + urlencode({"runner": runner_name}) if runner_name else ""
    url = backend.rstrip("/") + "/debug/simulation/phase" + suffix
    deadline = time.monotonic() + 10
    while True:
        try:
            with urlopen(Request(url, method="GET"), timeout=10) as response:
                assert response.status == 204 and response.read() == b""
                prefix = "x-xlqy-debug-phase-"
                result = {
                    name.replace("-", "_"): int(response.headers[prefix + name])
                    for name in ("sim-ms", "paused", "world-frame-count",
                                 "natural-ai-pass-count", "next-ai-due-ms",
                                 "world-next-frame-due-ms")
                }
                for name in ("mainloop-initialized", "mainloop-last-ms",
                             "mainloop-counter", "mainloop-next-due-ms",
                             "last-assistant-poll-ms", "next-assistant-poll-due-ms"):
                    value = response.headers.get(prefix + name)
                    if value is not None:
                        result[name.replace("-", "_")] = int(value)
                assert result["paused"] == 1, "phase fixture must never resume its clock"
                return result
        except HTTPError as error:
            if error.code != 409 or time.monotonic() >= deadline:
                raise
            time.sleep(0.025)  # Await initial world/session acknowledgement only.


def advance_natural_frames(backend: str, frames: int, runner_name: str = "",
                           browsers: tuple[GameBrowser, ...] = ()) -> dict:
    """Advance the real 25-frame loop without overdue world/session work.

    Browsers remain paused while HTTP acknowledges each 40 ms source frame.
    At the checkpoint they consume exactly the same accumulated delta; CDP
    latency can therefore neither alter server phase nor add browser wall time.
    """
    assert frames > 0
    before = scheduler_phase(backend, runner_name)
    current = before
    for _ in range(frames):
        target = current["sim_ms"] + 40
        expected_frame = current["world_frame_count"] + 1
        with urlopen(Request(backend.rstrip("/") + "/debug/simulation/advance/40",
                             method="POST"), timeout=30) as response:
            assert response.status == 204 and response.read() == b""
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            current = scheduler_phase(backend, runner_name)
            assert current["sim_ms"] == target, "unexpected external clock mutation"
            if (current["world_frame_count"] == expected_frame
                    and current["world_next_frame_due_ms"] > target
                    and (not runner_name or current.get(
                        "next_assistant_poll_due_ms", 0) > target)):
                break
            assert current["world_frame_count"] <= expected_frame, "duplicate source frame"
            time.sleep(0.01)
        else:
            raise AssertionError(f"natural scheduler did not acknowledge frame: {current}")
    for browser in browsers:
        browser.activate()
        seconds = browser.ev(R + ".timeline.seconds")
        assert browser.ev(R + ".timeline.paused") is True
        browser.ev(f"window.xlqy_time('advance',{frames * 40});true")
        browser.wait(f"Math.abs({R}.timeline.seconds-{seconds + frames * 0.04})<0.0005"
                     + f"&&{R}.timeline.paused===true")
    if browsers:
        browsers[0].activate()
    return {"before": before, "after": current, "frames": frames,
            "server_delta_ms": current["sim_ms"] - before["sim_ms"],
            "browser_delta_ms": frames * 40 if browsers else 0}


def prepare_natural_phase(backend: str) -> dict:
    """Anchor startup before any session, then retain the original AI cadence."""
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        initial = scheduler_phase(backend)
        if initial["world_frame_count"] == initial["natural_ai_pass_count"] == 1:
            break
        assert initial["world_frame_count"] <= 1
        time.sleep(0.01)
    else:
        raise AssertionError("start-paused world never completed its initial natural frame")
    shifted = advance_natural_frames(backend, 23)
    phase = shifted["after"]
    assert phase["sim_ms"] - initial["sim_ms"] == 920
    assert phase["world_frame_count"] == 24 and phase["natural_ai_pass_count"] == 1
    assert phase["next_ai_due_ms"] - phase["sim_ms"] == 80
    return {"startup": initial, "prelogin": shifted,
            "explicit_ai_step_calls": 0, "resume_calls": 0}


def actor_at_original_blocker(position: list[int], natural: bool) -> bool:
    """Controlled step requires exact origin; natural ticks may move in-cell."""
    return (LIVE.cell(position) == LIVE.cell(BLOCKED_POINT)
            if natural else position == BLOCKED_POINT)


def source_ai_step(backend: str, runner_name: str) -> dict:
    """Order exactly one ordinary AI pass after a typed blocked receipt.

    The same paused logical instant may already have seen a scheduled global
    tick. The endpoint therefore gates the target actor's first active-AI pass
    and its exact +1 timer delta; this does not claim natural 1 Hz scheduling.
    """
    query = urlencode({
        "map": CITY.MAP_NAME, "actor_id": ACTOR_ID, "runner": runner_name,
        "x": BLOCKED_POINT[0], "y": BLOCKED_POINT[1],
    })
    url = backend.rstrip("/") + "/debug/simulation/source-npc-ai-step?" + query
    for attempt in range(1, 41):
        try:
            with urlopen(Request(url, method="POST"), timeout=30) as response:
                assert response.status == 204 and response.read() == b""
                passes = int(response.headers["x-xlqy-debug-source-ai-pass"])
                clock_delta = int(response.headers[
                    "x-xlqy-debug-source-ai-clock-advanced-ms"
                ])
                natural = response.headers[
                    "x-xlqy-debug-source-ai-natural-timer-proof"
                ]
                assert natural in ("true", "false")
                return {
                    "status": response.status,
                    "attempts": attempt,
                    "ordinary_ai_passes": passes,
                    "logical_clock_advanced_ms": clock_delta,
                    "natural_timer_proof": natural == "true",
                    "scope": "one full-world source tick_once in an isolated paused debug world",
                }
        except HTTPError as error:
            detail = error.read().decode("utf-8", errors="replace")
            if (error.code == 409
                    and "not the first engaged Stand pass" in detail
                    and attempt < 40):
                time.sleep(0.05)  # Await the lure session's typed command.
                continue
            raise AssertionError(
                f"controlled source AI step rejected: HTTP {error.code}: {detail}"
            ) from error
    raise AssertionError("typed actor engagement did not reach the source AI barrier")


def natural_source_ai_tick(runner: GameBrowser, lure: GameBrowser,
                           backend: str) -> dict:
    """Let the ordinary 25-frame scheduler, not the debug AI barrier, enter Run.

    The clock is resumed only after the blocked receipt and authenticated pet
    engagement. It is paused again as soon as the same visible actor enters Run,
    so the existing strict same-cell and authoritative-position gates still
    apply. A slow or moved actor is a failed attempt, never a synthetic pass.
    """
    runner.activate()
    before = actor(runner)
    assert before is not None and before["state"] == 1
    assert [before["world_x"], before["world_y"]] == BLOCKED_POINT
    for _ in range(40):
        armed = source_actor_state(backend)
        if armed["active_ai"]:
            break
        time.sleep(0.025)
    else:
        raise AssertionError("authenticated pet engagement did not arm source AI")
    assert armed["state"] == 1 and armed["position"] == BLOCKED_POINT
    assert armed["ai_timer"] == 0
    logical_before = runner.ev(R + ".timeline.seconds")
    resume_server_last(runner, lure, backend)
    wall_before = time.monotonic()
    deadline = wall_before + 3.5
    polls = 0
    observed = armed
    while time.monotonic() < deadline:
        observed = source_actor_state(backend)
        polls += 1
        if observed["state"] == 2:
            break
        time.sleep(0.02)
    else:
        pause_server_first(runner, lure, backend)
        raise AssertionError(
            f"ordinary 1 Hz NPC scheduler Run not sampled; last={observed}"
        )
    wall_to_first_run_sample_ms = round((time.monotonic() - wall_before) * 1_000)
    pause_server_first(runner, lure, backend)
    # The pause can land between 40 ms movement deadlines. One controlled
    # movement-frame advance makes the authoritative read-only position route
    # sample this timestamp; it does not invoke or replace the source AI pass.
    clock_pair(runner, lure, backend, "advance", 40)
    current = actor(runner)
    assert current is not None and current["id"] == ACTOR_ID
    assert current["state"] == 2
    assert actor_at_original_blocker(
        [current["world_x"], current["world_y"]], natural=True
    ), "source NPC left its old obstacle cell before the natural-tick snapshot"
    logical_after = runner.ev(R + ".timeline.seconds")
    return {
        "mode": "ordinary_25_frame_scheduler",
        "explicit_ai_step_calls": 0,
        "post_run_movement_barrier_ms": 40,
        "armed_before_resume": armed,
        "first_run_sample": observed,
        "poll_attempts": polls,
        "wall_to_first_run_sample_ms": wall_to_first_run_sample_ms,
        "wall_elapsed_ms": round((time.monotonic() - wall_before) * 1_000),
        "logical_advance_ms": (
            observed["simulation_time_ms"] - armed["simulation_time_ms"]
        ),
        "browser_logical_advance_ms": round(
            (logical_after - logical_before) * 1_000
        ),
        "actor_id": current["id"],
        "actor_state": current["state"],
        "actor_cell": list(LIVE.cell([current["world_x"], current["world_y"]])),
    }


def paused_natural_source_ai_tick(runner: GameBrowser, lure: GameBrowser,
                                  backend: str, runner_name: str) -> dict:
    """One due natural AI frame, followed later by the admitted MainLoop.

    This advances the shared clock, never calls tick_once or the explicit AI
    barrier, and rejects a fixture whose callback ordering is already wrong.
    """
    for _ in range(40):
        armed = source_actor_state(backend)
        if armed["active_ai"]:
            break
        time.sleep(0.025)
    else:
        raise AssertionError("authenticated pet engagement did not arm source AI")
    assert armed["state"] == 1 and armed["position"] == BLOCKED_POINT
    assert armed["ai_timer"] == 0
    arm_phase = scheduler_phase(backend, runner_name)
    before, phase_wait = wait_before_due_ai(
        backend, runner_name, arm_phase, (runner, lure)
    )
    still_armed = source_actor_state(backend)
    assert still_armed["active_ai"] and still_armed["state"] == 1
    assert still_armed["position"] == BLOCKED_POINT and still_armed["ai_timer"] == 0
    advanced = advance_natural_frames(backend, 1, runner_name, (runner, lure))
    after = advanced["after"]
    assert after["natural_ai_pass_count"] == before["natural_ai_pass_count"] + 1
    assert after["mainloop_counter"] == before["mainloop_counter"]
    assert after["sim_ms"] == before["next_ai_due_ms"]
    observed = source_actor_state(backend)
    assert observed["state"] == 2 and observed["active_ai"] is True
    assert observed["ai_timer"] == 1 and observed["position"] == BLOCKED_POINT
    runner.wait("(()=>{const e=" + R + ".entities.find(e=>e.id==="
                + json.dumps(ACTOR_ID) + ");return e?.state===2;})()")
    return {
        "mode": "ordinary_25_frame_scheduler_paused",
        "explicit_ai_step_calls": 0, "resume_calls": 0,
        "arm_phase": arm_phase, "phase_wait": phase_wait,
        "phase_before": before, "frame_advance": advanced,
        "armed_before_advance": armed, "first_run_sample": observed,
        "actor_id": ACTOR_ID, "actor_state": observed["state"],
        "actor_cell": list(LIVE.cell(observed["position"])),
    }


def wait_before_due_ai(backend: str, runner_name: str, phase: dict,
                      browsers: tuple[GameBrowser, ...]) -> tuple[dict, dict | None]:
    """Use ordinary idle frames only when AI precedes the next MainLoop.

    No timer is rescheduled. A valid earlier blocked receipt may leave more
    than one frame before AI; every intervening frame must keep both natural
    AI and admitted Assistant counters unchanged.
    """
    assert phase["mainloop_initialized"] == 1
    gap = phase["next_ai_due_ms"] - phase["sim_ms"]
    assert 40 <= gap <= 1_000 and gap % 40 == 0, phase
    assert phase["next_ai_due_ms"] < phase["mainloop_next_due_ms"], phase
    if gap == 40:
        return phase, None
    waited = advance_natural_frames(backend, gap // 40 - 1, runner_name, browsers)
    after = waited["after"]
    assert waited["before"] == phase, "phase changed before idle-frame wait"
    assert after["natural_ai_pass_count"] == phase["natural_ai_pass_count"]
    assert after["mainloop_counter"] == phase["mainloop_counter"]
    assert after["next_ai_due_ms"] - after["sim_ms"] == 40
    return after, waited


def idle_phase_wait_ok(tick: dict) -> bool:
    original = tick["arm_phase"]
    before = tick["phase_before"]
    waited = tick["phase_wait"]
    if waited is None:
        return original == before and before["next_ai_due_ms"] - before["sim_ms"] == 40
    delta = before["sim_ms"] - original["sim_ms"]
    return (
        waited["before"] == original and waited["after"] == before
        and waited["frames"] * 40 == delta
        and waited["server_delta_ms"] == waited["browser_delta_ms"] == delta
        and 0 < delta < 1_000
        and before["world_frame_count"] == original["world_frame_count"] + waited["frames"]
        and before["natural_ai_pass_count"] == original["natural_ai_pass_count"]
        and before["mainloop_counter"] == original["mainloop_counter"]
        and before["next_ai_due_ms"] == original["next_ai_due_ms"]
        and before["mainloop_next_due_ms"] == original["mainloop_next_due_ms"]
        and before["paused"] == original["paused"] == 1
        and before["next_ai_due_ms"] - before["sim_ms"] == 40
    )


def source_actor_state(backend: str) -> dict:
    """Atomic read-only headers; this route cannot trigger AI or change time."""
    query = urlencode({"map": CITY.MAP_NAME, "actor_id": ACTOR_ID})
    url = backend.rstrip("/") + "/debug/simulation/source-npc-ai-state?" + query
    with urlopen(Request(url, method="GET"), timeout=10) as response:
        assert response.status == 204 and response.read() == b""
        header = response.headers
        return {
            "position": [int(header["x-xlqy-debug-actor-x"]),
                         int(header["x-xlqy-debug-actor-y"])],
            "state": int(header["x-xlqy-debug-actor-state"]),
            "active_ai": int(header["x-xlqy-debug-actor-active-ai"]) == 1,
            "ai_timer": int(header["x-xlqy-debug-actor-ai-timer"]),
            "simulation_time_ms": int(header[
                "x-xlqy-debug-simulation-time-ms"
            ]),
        }


def server_position(backend: str, runner_name: str) -> dict:
    """Sample both actors under one world lock after the 40 ms movement pass."""
    query = urlencode({
        "map": CITY.MAP_NAME, "actor_id": ACTOR_ID, "runner": runner_name,
    })
    url = backend.rstrip("/") + "/debug/simulation/source-npc-position?" + query
    for _ in range(40):
        try:
            with urlopen(Request(url, method="GET"), timeout=30) as response:
                assert response.status == 204 and response.read() == b""
                header = response.headers
                sample = {
                    "actor_position": [int(header["x-xlqy-debug-actor-x"]),
                                       int(header["x-xlqy-debug-actor-y"])],
                    "actor_state": int(header["x-xlqy-debug-actor-state"]),
                    "runner_position": [int(header["x-xlqy-debug-runner-x"]),
                                        int(header["x-xlqy-debug-runner-y"])],
                    "movement_pass_ms": int(header["x-xlqy-debug-movement-pass-ms"]),
                    "simulation_time_ms": int(header[
                        "x-xlqy-debug-simulation-time-ms"
                    ]),
                }
                assert sample["movement_pass_ms"] >= sample["simulation_time_ms"]
                return sample
        except HTTPError as error:
            detail = error.read().decode("utf-8", errors="replace")
            if (error.code == 409
                    and "movement pass has not caught up" in detail):
                time.sleep(0.05)
                continue
            raise AssertionError(
                f"authoritative source position rejected: HTTP {error.code}: {detail}"
            ) from error
    raise AssertionError("world movement pass did not catch up with paused logical time")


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
    assert browser.ev(R + ".player.name") == name
    return websocket


def actor(browser: GameBrowser) -> dict | None:
    return browser.ev(
        "(()=>" + "{const r=" + R + ";return r.entities.find(e=>e.id==="
        + json.dumps(ACTOR_ID) + ")||null;})()"
    )


def events_for(report: dict, identity: str, event: str) -> list[dict]:
    return [row for row in report["transport_events"]
            if row.get("id") == identity and row.get("event") == event]


def source_nonterminal_blocked_stop(route: list[list[int]], index: int,
                                    speed: int) -> list[int]:
    """OnRun moves once into a newly selected nonterminal blocked segment.

    The old waypoint is checked before Index++. Only a newly selected terminal
    node gets another immediate obstacle check; this fixture is nonterminal.
    Next frame checks the blocked current target before moving again.
    """
    assert 1 <= index < len(route) - 1 and 0 < speed <= 10
    prior, target = route[index - 1], route[index]
    result = []
    for current, end, limit in zip(prior, target, (2 * speed, speed), strict=True):
        delta = end - current
        result.append(current + (1 if delta > 0 else -1) * min(abs(delta), limit))
    return result


def gate_ok(gate: dict) -> bool:
    return (
        gate["player_drawn"] and bool(gate["player_frame_url"])
        and gate["map_ready"] and gate["background"]["ready"]
        and gate["background"]["failed"] == gate["textures"]["failed"] == 0
        and gate["sprites"] == {
            "loaded": gate["actor_count"], "loading": 0,
            "failed": 0, "not_loaded": 0,
        } and not gate["unrendered"]
    )


def paused_phase_contract(report: dict) -> bool:
    """Reject manufactured phase evidence even if actor screenshots look right."""
    fixture = report["natural_phase_fixture"]
    startup = fixture["startup"]
    prelogin = fixture["prelogin"]
    epoch = fixture["session_epoch"]
    city = fixture["city_callback"]["after"]
    initial = fixture["initial_plan_callback"]["after"]
    tick = report["natural_source_ai_tick"]
    blocked = report["blocked_phase"]
    armed = tick["arm_phase"]
    after_run = tick["frame_advance"]["after"]
    callback_step = fixture["post_run_callback"]
    callback_before = callback_step["before"]
    callback = callback_step["after"]
    callback_advance = report["post_run_replan_advance_ms"]
    return (
        fixture["explicit_ai_step_calls"] == fixture["resume_calls"] == 0
        and startup["paused"] == 1
        and startup["world_frame_count"] == startup["natural_ai_pass_count"] == 1
        and prelogin["frames"] == 23 and prelogin["server_delta_ms"] == 920
        and prelogin["after"]["world_frame_count"] == 24
        and prelogin["after"]["natural_ai_pass_count"] == 1
        and epoch["frames"] == 3
        and epoch["server_delta_ms"] == epoch["browser_delta_ms"] == 120
        and epoch["after"]["mainloop_initialized"] == 1
        and epoch["after"]["mainloop_counter"] == 0
        and epoch["after"]["mainloop_last_ms"] == epoch["after"]["sim_ms"]
        and epoch["after"]["mainloop_next_due_ms"]
        - epoch["after"]["next_ai_due_ms"] == 40
        and report["prestart_phase_advance_ms"] == 480
        and city["mainloop_counter"] == 1 and city["mainloop_last_ms"] == city["sim_ms"]
        and initial["mainloop_counter"] == 2
        and initial["mainloop_last_ms"] == initial["sim_ms"]
        and report["initial_plan"]["server_time_ms"] == initial["sim_ms"]
        and report["blocked_stop"]["server_time_ms"] == blocked["sim_ms"]
        and blocked["sim_ms"] <= armed["sim_ms"] < armed["next_ai_due_ms"]
        and armed["next_ai_due_ms"] < armed["mainloop_next_due_ms"]
        and blocked["mainloop_counter"] == armed["mainloop_counter"]
        and 40 <= callback_advance <= report["post_run_replan_horizon_ms"]
        and callback_advance % 40 == 0
        and callback_step["frames"] == 1
        and callback_step["server_delta_ms"] == callback_step["browser_delta_ms"] == 40
        and callback_before["paused"] == callback["paused"] == after_run["paused"] == 1
        and callback_before["sim_ms"] == callback["sim_ms"] - 40
        and callback["sim_ms"] == after_run["sim_ms"] + callback_advance
        and callback_before["world_frame_count"] == (
            after_run["world_frame_count"] + callback_advance // 40 - 1
        )
        and callback["world_frame_count"] == callback_before["world_frame_count"] + 1
        and callback_before["natural_ai_pass_count"] == (
            callback["natural_ai_pass_count"]
        ) == after_run["natural_ai_pass_count"]
        and callback_before["mainloop_counter"] == after_run["mainloop_counter"]
        and callback_before["mainloop_next_due_ms"] == after_run["mainloop_next_due_ms"]
        and callback["paused"] == 1
        and callback["mainloop_counter"] == after_run["mainloop_counter"] + 1
        and callback["sim_ms"] == after_run["mainloop_next_due_ms"]
        and callback["mainloop_last_ms"] == callback["sim_ms"]
        and report["replanned_plan"]["server_time_ms"] == callback["sim_ms"]
    )


def assess(report: dict) -> dict[str, bool]:
    runner_id = "entity/player/" + report["fixture"]["players"]["runner"]["name"]
    geometry = report["geometry"]
    initial = report["initial_plan"]
    blocked = report["blocked_stop"]
    blocked_actor = report["blocked_actor"]
    replanned = report["replanned_plan"]
    standing = report["standing_actor"]
    running = report["running_actor"]
    crossing = report["crossing"]
    server_run = report["server_run_position"]
    server_crossing = crossing["server"]
    change = report["run_change"]
    npc_run_plan = report["npc_run_plan"]
    events = report["transport_events"]
    npc_despawns = events_for(report, ACTOR_ID, "npc_despawned")
    natural_tick = report.get("natural_source_ai_tick")
    controlled_step = report.get("controlled_source_ai_step")
    if natural_tick is None:
        scheduler_ok = (
            controlled_step is not None
            and controlled_step["status"] == 204
            and controlled_step["logical_clock_advanced_ms"] == 0
            and controlled_step["ordinary_ai_passes"] == 1
            and controlled_step["natural_timer_proof"] is False
        )
    elif natural_tick["mode"] == "ordinary_25_frame_scheduler_paused":
        before = natural_tick["phase_before"]
        advanced = natural_tick["frame_advance"]
        after = advanced["after"]
        armed = natural_tick["armed_before_advance"]
        sample = natural_tick["first_run_sample"]
        scheduler_ok = (
            controlled_step is None
            and natural_tick["explicit_ai_step_calls"] == 0
            and natural_tick["resume_calls"] == 0
            and idle_phase_wait_ok(natural_tick)
            and before["paused"] == after["paused"] == 1
            and before["mainloop_initialized"] == after["mainloop_initialized"] == 1
            and before["sim_ms"] < before["next_ai_due_ms"]
            < before["mainloop_next_due_ms"]
            and advanced["frames"] == 1
            and advanced["server_delta_ms"] == advanced["browser_delta_ms"] == 40
            and after["sim_ms"] == before["sim_ms"] + 40 == before["next_ai_due_ms"]
            and after["world_frame_count"] == before["world_frame_count"] + 1
            and after["natural_ai_pass_count"] == before["natural_ai_pass_count"] + 1
            and after["mainloop_counter"] == before["mainloop_counter"]
            and armed["active_ai"] is True and armed["state"] == 1
            and armed["position"] == BLOCKED_POINT and armed["ai_timer"] == 0
            and sample["active_ai"] is True and sample["state"] == 2
            and sample["position"] == BLOCKED_POINT and sample["ai_timer"] == 1
            and sample["simulation_time_ms"] == after["sim_ms"]
            and natural_tick["actor_id"] == ACTOR_ID
            and natural_tick["actor_state"] == 2
            and natural_tick["actor_cell"] == list(LIVE.cell(BLOCKED_POINT))
            and paused_phase_contract(report)
        )
    else:
        scheduler_ok = (
            controlled_step is None
            and natural_tick["mode"] == "ordinary_25_frame_scheduler"
            and natural_tick["explicit_ai_step_calls"] == 0
            and natural_tick["post_run_movement_barrier_ms"] == 40
            and natural_tick["armed_before_resume"]["active_ai"] is True
            and natural_tick["armed_before_resume"]["state"] == 1
            and natural_tick["armed_before_resume"]["position"] == BLOCKED_POINT
            and natural_tick["armed_before_resume"]["ai_timer"] == 0
            and natural_tick["first_run_sample"]["state"] == 2
            and natural_tick["first_run_sample"]["active_ai"] is True
            and LIVE.cell(natural_tick["first_run_sample"]["position"])
            == LIVE.cell(BLOCKED_POINT)
            and natural_tick["first_run_sample"]["ai_timer"] >= 1
            and natural_tick["first_run_sample"]["simulation_time_ms"]
            > natural_tick["armed_before_resume"]["simulation_time_ms"]
            and natural_tick["poll_attempts"] > 0
            and 0 < natural_tick["logical_advance_ms"] <= 3_500
            and 0 < natural_tick["wall_to_first_run_sample_ms"] <= 4_500
            and natural_tick["actor_id"] == ACTOR_ID
            and natural_tick["actor_state"] == 2
            and natural_tick["actor_cell"] == list(LIVE.cell(BLOCKED_POINT))
        )
    checks = {
        "source_seed_fixture_and_strict_render_gate": (
            report["server"]["debug_random_seed"] == 0
            and report["source"]["first_city_sample"] == list(CITY.CITY_SAMPLE)
            and report["source"]["second_non_city_sample"] == list(CITY.NON_CITY_SAMPLE)
            and len(report["render_gates"]) >= 4
            and all(gate_ok(gate) for gate in report["render_gates"])
            and all(row["opened"] is True for row in report["websockets"].values())
            and report["runner_start"] == RUNNER_POINT
            and report["lure_start"] == LURE_POINT
            and report["lure_pet_start"] == PET_POINT
            and report["post_run_replan_horizon_ms"] >= 1_000
            and report["crossing_horizon_ms"] >= 1_000
            and scheduler_ok
            and (0 <= report["post_run_replan_advance_ms"] <= 1_200
                 if natural_tick is not None else
                 0 < report["post_run_replan_advance_ms"] <= 1_200)
            and 0 <= report["crossing_advance_ms"] <= 1_000
        ),
        "standing_source_npc_blocked_random_route": (
            geometry["blocker"] == BLOCKED_POINT
            and geometry["blocker_index"] >= 3
            and report["source_path"]["waypoints"][geometry["blocker_index"]]
            == BLOCKED_POINT
            and standing["id"] == ACTOR_ID and standing["name"] == ROAM.BLOCKER
            and standing["state"] == 1 and standing["hp"] > 0
            and blocked_actor["id"] == standing["id"]
            and blocked_actor["state"] == 1
            and [blocked_actor["world_x"], blocked_actor["world_y"]] == BLOCKED_POINT
            and standing["has_sprite"] and bool(standing["frame_url"])
            and standing["rendered_as"] == "sprite"
            and [standing["world_x"], standing["world_y"]] == BLOCKED_POINT
            and initial["event"] == "motion_plan" and initial["id"] == runner_id
            and initial["endpoint"] == report["source_path"]["effective_end"]
            and initial["waypoint_count"] == len(report["source_path"]["waypoints"])
            and blocked["event"] == "motion_stopped" and blocked["id"] == runner_id
            and blocked["movement_id"] == initial["movement_id"]
            and blocked["reason"] == "blocked"
            and blocked["position"] == (
                source_nonterminal_blocked_stop(
                    report["source_path"]["waypoints"], geometry["blocker_index"],
                    initial["speed"]
                ) if natural_tick is not None
                and natural_tick["mode"] == "ordinary_25_frame_scheduler_paused"
                else geometry["preceding_waypoint"]
            )
            and initial["seq"] < blocked["seq"]
            and report["run_id_before"] > 0
        ),
        "same_npc_stand_to_run_without_relocation_or_replacement": (
            report["engage_command_sent_after_block"] is True
            and report["engaged_actor"]["id"] == standing["id"]
            and report["engaged_actor"]["state"] == 1
            and [report["engaged_actor"]["world_x"],
                 report["engaged_actor"]["world_y"]] == BLOCKED_POINT
            and report["engaged_actor"]["hp"] == standing["hp"]
            and running["id"] == standing["id"] == ACTOR_ID
            and running["state"] == 2
            and ([running["world_x"], running["world_y"]] == BLOCKED_POINT
                 if natural_tick is None else
                 LIVE.cell([running["world_x"], running["world_y"]])
                 == LIVE.cell(BLOCKED_POINT))
            and [standing["world_x"], standing["world_y"]] == BLOCKED_POINT
            and (server_run["actor_position"] == BLOCKED_POINT
                 if natural_tick is None else
                 LIVE.cell(server_run["actor_position"])
                 == LIVE.cell(BLOCKED_POINT))
            and server_run["actor_state"] == 2
            and server_run["runner_position"] == blocked["position"]
            and server_run["movement_pass_ms"] >= server_run["simulation_time_ms"]
            and running["hp"] == standing["hp"]
            and change["event"] == "npc_changed" and change["id"] == ACTOR_ID
            and change["state"] == 2
            and blocked["seq"] < change["seq"]
            and npc_run_plan in events
            and npc_run_plan["event"] == "motion_plan"
            and npc_run_plan["id"] == ACTOR_ID
            and npc_run_plan["seq"] > change["seq"]
            and npc_run_plan["from"] == BLOCKED_POINT
            and npc_run_plan["waypoint_count"] > 0
            and not npc_despawns
        ),
        "same_run_replans_and_traverses_occupied_source_cell": (
            report["run_id_after"] == report["run_id_before"]
            and replanned["event"] == "motion_plan" and replanned["id"] == runner_id
            and replanned["movement_id"] > initial["movement_id"]
            and replanned["seq"] > change["seq"]
            and not any(
                row.get("event") == "motion_plan" and row.get("id") == runner_id
                and blocked["seq"] < row.get("seq", -1) < change["seq"]
                for row in events
            )
            and replanned["from"] == blocked["position"]
            and BLOCKED_POINT in report["replanned_source_path"]["waypoints"]
            and replanned["waypoint_count"]
            == len(report["replanned_source_path"]["waypoints"])
            and crossing["runner_cell"] == crossing["npc_cell"]
            == list(LIVE.cell(BLOCKED_POINT))
            and crossing["runner_cell"] == list(LIVE.cell(crossing["runner_position"]))
            and crossing["npc_cell"] == list(LIVE.cell(crossing["npc_position"]))
            and crossing["npc_state"] == 2
            and crossing["runner_position"] != blocked["position"]
            and crossing["server_runner_cell"] == crossing["server_npc_cell"]
            == list(LIVE.cell(BLOCKED_POINT))
            and crossing["server_runner_cell"]
            == list(LIVE.cell(server_crossing["runner_position"]))
            and crossing["server_npc_cell"]
            == list(LIVE.cell(server_crossing["actor_position"]))
            and server_crossing["actor_state"] == 2
            and server_crossing["runner_position"] != blocked["position"]
            and server_crossing["movement_pass_ms"]
            >= server_crossing["simulation_time_ms"]
        ),
        "typed_transport_without_gap_or_manual_override": (
            report["transport_gap"] is False
            and initial in events and blocked in events
            and change in events and replanned in events
            and not any(row.get("reason") == "manual_override" for row in events)
            and not npc_despawns
        ),
    }
    if not all(checks.values()):
        raise AssertionError(checks)
    return checks


def run(runner: GameBrowser, lure: GameBrowser, args, report: dict) -> None:
    players = report["fixture"]["players"]
    phase_fixture = args.natural_phase_fixture
    if phase_fixture:
        report["natural_phase_fixture"] = prepare_natural_phase(args.backend_url)
    report["websockets"] = {}
    for role, browser in (("runner", runner), ("lure", lure)):
        browser.pw("open", args.url)
        report[f"{role}_opened"] = True
        # The helper's reload is intentionally retained to exercise the same
        # navigation/asset path as the other strict source Assistant tests.
        browser.pw("reload")
        browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
        if phase_fixture:
            browser.ev("window.xlqy_time('pause',0);true")
            browser.wait(R + ".timeline.paused===true")
        report["websockets"][role] = browser.websocket_preflight()
        browser.forget_remembered_login()
        browser.click("session.login.clear")
        for field, value in (("account", players[role]["account"]),
                             ("password", "play")):
            browser.click("session.login." + field)
            for character in value:
                browser.pw("press", character)
        browser.click("session.login.submit")
        browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
        browser.click("session.character-select.enter")
        browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
        browser.ready()
        assert browser.ev(R + ".player.name") == players[role]["name"]
    lure.activate()
    lure.ready()
    first_lure = lure.ev(R)
    runner.activate()
    runner.ready()
    first_runner = runner.ev(R)
    report["runner_start"] = [round(value) for value in first_runner["player"]["confirmed"]]
    report["lure_start"] = [round(value) for value in first_lure["player"]["confirmed"]]
    assert report["runner_start"] == RUNNER_POINT
    assert report["lure_start"] == LURE_POINT
    lure_pet_id = "entity/pet/" + players["lure"]["name"]
    lure_pet = next((entity for entity in first_lure["entities"]
                     if entity["id"] == lure_pet_id), None)
    assert lure_pet is not None, "lure-owned equipped pet is not visible"
    report["lure_pet_start"] = [lure_pet["world_x"], lure_pet["world_y"]]
    assert report["lure_pet_start"] == PET_POINT
    assert first_runner["map_name"] == first_lure["map_name"] == CITY.MAP_NAME
    clock_pair(runner, lure, args.backend_url, "pause")
    report["paused"] = True
    if phase_fixture:
        established = advance_natural_frames(
            args.backend_url, 3, players["runner"]["name"], (runner, lure)
        )
        phase = established["after"]
        assert phase["mainloop_initialized"] == 1 and phase["mainloop_counter"] == 0
        assert phase["mainloop_last_ms"] == phase["sim_ms"]
        assert phase["mainloop_next_due_ms"] - phase["next_ai_due_ms"] == 40
        report["natural_phase_fixture"]["session_epoch"] = established
    report["source_path"] = LIVE.path_request(
        args.backend_url, RUNNER_POINT, list(CITY.NON_CITY_SAMPLE)
    )
    route = report["source_path"]["waypoints"]
    assert route.count(BLOCKED_POINT) == 1
    index = route.index(BLOCKED_POINT)
    assert 3 <= index < len(route) - 1
    assert LIVE.cell(BLOCKED_POINT) not in {
        LIVE.cell([entity["world_x"], entity["world_y"]])
        for entity in first_runner["entities"]
    }
    report["geometry"] = {
        "blocker": BLOCKED_POINT,
        "blocker_index": index,
        "preceding_waypoint": route[index - 1],
        "source_local_stop": source_nonterminal_blocked_stop(route, index, 4)
        if phase_fixture else None,
    }
    assert LIVE.cell(LURE_POINT) not in {
        LIVE.cell(point) for point in report["source_path"]["waypoints"]
    }
    report["render_gates"] = [LIVE.render_gate(first_runner), LIVE.render_gate(first_lure)]
    runner.activate()
    report["config"] = ROAM.configure_roam_only(runner)
    runner_id = "entity/player/" + players["runner"]["name"]
    cursor = history(runner, 0)["latest"]
    report["transport_events"] = []

    def drain() -> None:
        nonlocal cursor
        batch = history(runner, cursor)
        cursor = batch["latest"]
        report["transport_events"].extend(
            row for row in batch["events"]
            if row.get("id") in (runner_id, ACTOR_ID)
        )

    # The phase fixture keeps every source frame acknowledged. The legacy
    # barrier fixture retains its historical 500 ms arrangement separately.
    report["prestart_phase_advance_ms"] = 480 if phase_fixture else 500
    if phase_fixture:
        advance_natural_frames(args.backend_url, 12, players["runner"]["name"],
                               (runner, lure))
    else:
        clock_pair(runner, lure, args.backend_url, "advance", 500)
    RESOURCES.start(runner)
    report["assistant_started"] = True
    report["run_id_before"] = runner.ev(S + ".run_id")
    if phase_fixture:
        report["natural_phase_fixture"]["city_callback"] = advance_natural_frames(
            args.backend_url, 13, players["runner"]["name"], (runner, lure)
        )
    else:
        clock_pair(runner, lure, args.backend_url, "advance", 1_000)
    time.sleep(0.05)
    drain()
    assert not events_for(report, runner_id, "motion_plan")
    if phase_fixture:
        report["natural_phase_fixture"]["initial_plan_callback"] = advance_natural_frames(
            args.backend_url, 25, players["runner"]["name"], (runner, lure)
        )
    else:
        clock_pair(runner, lure, args.backend_url, "advance", 1_000)
    runner.wait(R + ".player.server_motion?.source==='assistant'")
    drain()
    plans = events_for(report, runner_id, "motion_plan")
    assert len(plans) == 1, plans
    report["initial_plan"] = plans[0]
    assert plans[0]["endpoint"] == report["source_path"]["effective_end"]
    runner.pw("screenshot", "--filename", str(args.out / "initial-roam.png"))

    # Spawn a source showcase enemy only after the motion plan exists. It
    # remains Stand and inactive until it has actually blocked the route.
    LIVE.control(args.backend_url, "combat/showcase", map=CITY.MAP_NAME,
                 name=ROAM.BLOCKER, x=BLOCKED_POINT[0] + 392,
                 y=BLOCKED_POINT[1], count=1, reset="true")
    report["fixture_arranged"] = True
    runner.wait("(()=>{const e=" + R + ".entities.find(e=>e.id==="
              + json.dumps(ACTOR_ID) + ");return e?.state===1;})()")
    drain()
    runner.ready(expect_enemy=True)
    standing = actor(runner)
    assert standing is not None
    report["standing_actor"] = standing
    assert standing["state"] == 1
    assert [standing["world_x"], standing["world_y"]] == BLOCKED_POINT
    report["render_gates"].append(LIVE.render_gate(runner.ev(R)))
    runner.pw("screenshot", "--filename", str(args.out / "same-cell-stand.png"))

    # While the actor is inactive it cannot enter Run. Wait for the actual
    # typed blocked stop, then reject any already-issued assistant replacement
    # plan before the actor has changed state.
    report["blocked_search_horizon_ms"] = 4_000
    if phase_fixture:
        report["natural_phase_fixture"]["route_approach"] = advance_natural_frames(
            args.backend_url, 40, players["runner"]["name"], (runner, lure)
        )
        drain()
        assert not events_for(report, runner_id, "motion_stopped"), \
            "fixture blocked before its measured 1,600 ms approach"
    for _ in range(100):
        if phase_fixture:
            advance_natural_frames(args.backend_url, 1, players["runner"]["name"],
                                   (runner, lure))
        else:
            clock_pair(runner, lure, args.backend_url, "advance", 40)
        time.sleep(0.025)
        drain()
        changed = actor(runner)
        stops = [row for row in events_for(report, runner_id, "motion_stopped")
                 if row["movement_id"] == report["initial_plan"]["movement_id"]]
        if changed and changed["state"] != 1:
            raise AssertionError("NPC entered Run before a standing blocked receipt")
        if stops:
            report["blocked_stop"] = stops[0]
            report["blocked_actor"] = changed
            if phase_fixture:
                report["blocked_phase"] = scheduler_phase(
                    args.backend_url, players["runner"]["name"]
                )
            break
    else:
        raise AssertionError("standing source NPC did not block in-flight RandomMove")
    assert report["blocked_stop"]["reason"] == "blocked"
    assert report["blocked_actor"] is not None
    report["render_gates"].append(LIVE.render_gate(runner.ev(R)))
    runner.pw("screenshot", "--filename", str(args.out / "same-cell-blocked.png"))

    assert not any(
        row["event"] == "motion_plan" and row["seq"] > report["blocked_stop"]["seq"]
        for row in events_for(report, runner_id, "motion_plan")
    ), "Assistant replanned before the blocked actor was engaged"

    # The authenticated lure arms that exact still-standing enemy by typed
    # FlatBuffer. The debug-only HTTP barrier then executes the regular AI
    # pass while time is paused; it never sets Run or changes actor position.
    report["engaged_actor"] = changed
    assert changed is not None and changed["state"] == 1
    assert [changed["world_x"], changed["world_y"]] == BLOCKED_POINT
    lure.activate()
    lure.ev("window.xlqy_cmd(" + json.dumps(
        f"engageexistingactor {ACTOR_ID} {BLOCKED_POINT[0]} {BLOCKED_POINT[1]}",
        ensure_ascii=False) + ");true")
    report["engage_command_sent_after_block"] = True
    runner.activate()
    if phase_fixture:
        report["natural_source_ai_tick"] = paused_natural_source_ai_tick(
            runner, lure, args.backend_url, players["runner"]["name"]
        )
    elif args.natural_ai_scheduler:
        report["natural_source_ai_tick"] = natural_source_ai_tick(
            runner, lure, args.backend_url
        )
    else:
        report["controlled_source_ai_step"] = source_ai_step(
            args.backend_url, players["runner"]["name"]
        )
    runner.wait("(()=>{const e=" + R + ".entities.find(e=>e.id==="
                + json.dumps(ACTOR_ID) + ");return e?.state===2;})()")
    drain()
    current = actor(runner)
    changes = [row for row in events_for(report, ACTOR_ID, "npc_changed")
               if row["state"] == 2]
    assert current is not None and changes, "source AI did not emit the NPC Run"
    report["running_actor"] = current
    report["run_change"] = changes[0]
    for _ in range(40):
        drain()
        npc_plans = [
            row for row in events_for(report, ACTOR_ID, "motion_plan")
            if row["seq"] > report["run_change"]["seq"]
        ]
        if npc_plans:
            report["npc_run_plan"] = npc_plans[0]
            break
        time.sleep(0.025)
    else:
        raise AssertionError("source NPC Run has no typed route-origin proof")
    assert report["npc_run_plan"]["from"] == BLOCKED_POINT
    assert actor_at_original_blocker(
        [report["running_actor"]["world_x"],
         report["running_actor"]["world_y"]],
        natural=args.natural_ai_scheduler,
    )
    report["server_run_position"] = server_position(
        args.backend_url, players["runner"]["name"]
    )
    assert actor_at_original_blocker(
        report["server_run_position"]["actor_position"],
        natural=args.natural_ai_scheduler,
    )
    assert report["server_run_position"]["actor_state"] == 2
    report["render_gates"].append(LIVE.render_gate(runner.ev(R)))
    runner.pw("screenshot", "--filename", str(args.out / "same-cell-run.png"))

    # MainLoopClock admits one normal callback per >=1,000 ms. The pass above
    # held the logical clock still; now advance in small steps to catch the
    # next eligible callback before this speed-1 NPC can leave the grid cell.
    # The full 1,200 ms search horizon is retained as an honest failure bound.
    report["post_run_replan_horizon_ms"] = 1_200
    report["post_run_replan_advance_ms"] = 0
    replan_step_ms = 40 if phase_fixture else 100
    for _ in range(1_200 // replan_step_ms + 1):
        drain()
        plans = [row for row in events_for(report, runner_id, "motion_plan")
                 if row["seq"] > report["run_change"]["seq"]]
        if plans:
            report["replanned_plan"] = plans[0]
            break
        if report["post_run_replan_advance_ms"] == 1_200:
            raise AssertionError("same Assistant run did not replan after in-place NPC Run")
        if phase_fixture:
            advanced = advance_natural_frames(
                args.backend_url, 1, players["runner"]["name"], (runner, lure)
            )
            report["natural_phase_fixture"]["post_run_callback"] = advanced
        else:
            clock_pair(runner, lure, args.backend_url, "advance", 100)
        report["post_run_replan_advance_ms"] += replan_step_ms
        time.sleep(0.025)
    report["run_id_after"] = runner.ev(S + ".run_id")
    assert report["run_id_after"] == report["run_id_before"]
    report["replanned_source_path"] = LIVE.path_request(
        args.backend_url, report["blocked_stop"]["position"],
        report["replanned_plan"]["endpoint"]
    )
    assert BLOCKED_POINT in report["replanned_source_path"]["waypoints"]
    report["crossing_trace"] = []
    report["crossing_horizon_ms"] = 1_000
    report["crossing_advance_ms"] = 0
    for _ in range(26):
        current = actor(runner)
        render = runner.ev(R)
        point = rendered_player_position(render)
        authoritative = server_position(
            args.backend_url, players["runner"]["name"]
        )
        row = {
            "runner_position": point,
            "runner_cell": list(LIVE.cell(point)),
            "npc_position": ([current["world_x"], current["world_y"]]
                             if current else None),
            "npc_cell": (list(LIVE.cell([current["world_x"], current["world_y"]]))
                         if current else None),
            "npc_state": current["state"] if current else None,
            "server": authoritative,
            "server_runner_cell": list(LIVE.cell(authoritative["runner_position"])),
            "server_npc_cell": list(LIVE.cell(authoritative["actor_position"])),
        }
        report["crossing_trace"].append(row)
        if (row["runner_cell"] == row["npc_cell"]
                == row["server_runner_cell"] == row["server_npc_cell"]
                == list(LIVE.cell(BLOCKED_POINT))
                and authoritative["actor_state"] == 2):
            report["crossing"] = row
            break
        if report["crossing_advance_ms"] == 1_000:
            raise AssertionError("runner never crossed still-geometrically-occupied source cell")
        if phase_fixture:
            advance_natural_frames(args.backend_url, 1, players["runner"]["name"],
                                   (runner, lure))
        else:
            clock_pair(runner, lure, args.backend_url, "advance", 40)
        report["crossing_advance_ms"] += 40
        time.sleep(0.025)
        drain()
    runner.ready(expect_enemy=True)
    report["render_gates"].append(LIVE.render_gate(runner.ev(R)))
    runner.pw("screenshot", "--filename", str(args.out / "same-cell-crossing.png"))
    report["transport_gap"] = False  # Every history call fails closed.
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
    parser.add_argument("--natural-ai-scheduler", action="store_true",
                        help="resume the ordinary 1 Hz tick instead of using the debug AI barrier")
    parser.add_argument("--natural-phase-fixture", action="store_true",
                        help="require start-paused server and acknowledge each ordinary 40 ms frame")
    args = parser.parse_args()
    assert not args.natural_phase_fixture or args.natural_ai_scheduler
    args.work_dir = args.work_dir.resolve()
    args.out = args.out.resolve()
    args.server_binary = args.server_binary.resolve()
    args.fixture = args.fixture.resolve()
    args.fixture_provenance = args.fixture_provenance.resolve()
    assert not args.work_dir.exists() and not args.out.exists(), "preserve prior evidence"
    assert sha256(IMMUTABLE_M_WASM) == IMMUTABLE_M_WASM_SHA256
    report: dict = {
        "status": "running", "browser_e2e": False,
        "scope": "source RandomMove same-NPC same-cell Stand-to-Run vacancy",
        "npc_scheduler_mode": ("natural-paused-phase" if args.natural_phase_fixture else
                               "natural" if args.natural_ai_scheduler else "controlled"),
        "source": source_gate(), "server": ROAM.checked_server(args),
        "fixture": checked_fixture(args.fixture, args.fixture_provenance,
                                   args.storage_namespace),
        "frontend": {
            "build": "immutable web-pair-proof-20261010m",
            "wasm_sha256": IMMUTABLE_M_WASM_SHA256,
            "scope": ("old Web WASM paired with source NPC natural-scheduler server"
                      if args.natural_ai_scheduler else
                      "old Web WASM paired with current debug-barrier server"),
        },
        "limitations": [
            "This E2E pairs the new release server with immutable m Web WASM, which predates later local manual-Run and peer-path changes; it proves only the scoped Assistant same-cell chain, not those newer client behaviors.",
            "The paused-phase fixture checks the original client OnRun partial-step stop after selecting a nonterminal occupied node. Its server-authored cursor represents that local pose; it does not prove original packet-ownership or server-checkpoint quantization equivalence.",
            "A controlled debug action spawns a stationary source enemy; after the authoritative blocked receipt, an authenticated typed debug command arms its ordinary AI against the lure-owned pet without replacing or moving it.",
            ("The server starts paused. Each acknowledged 40 ms advance executes the ordinary world loop, with one AI pass per 25 frames and separately observed Assistant callbacks; no explicit AI step or resume is used. This proves the bounded scheduler ordering, not wall-clock load behavior or every phase."
             if args.natural_phase_fixture else
             "The ordinary 25-frame scheduler runs after resuming the controlled clock; the browser pauses promptly on the NPC Run event. This proves the natural scheduler caused this NPC transition in this bounded fixture, not every phase or production-load schedule."
             if args.natural_ai_scheduler else
             "The paused-clock AI barrier executes one full ordinary world tick at the same logical timestamp. It can advance global one-second counters twice in a logical second, though the target actor's first active-AI decision is checked to increment exactly once; this is controlled ordering, not natural timer-cadence proof."),
            "The browser's typed motion event exposes waypoint_count but not its raw waypoint vector; source FlatBuffers /path plus an authoritative same-cell crossing are required.",
        ],
    }
    if args.natural_phase_fixture:
        command = subprocess.run(
            ["ps", "-p", str(args.server_pid), "-o", "command="],
            check=True, capture_output=True, text=True,
        ).stdout.strip()
        assert "--debug-start-paused" in shlex.split(command), \
            "phase fixture must freeze the clock before scheduler/listener startup"
        report["server"]["start_paused_at_boot"] = True
    args.work_dir.mkdir(parents=True)
    args.out.mkdir(parents=True)
    runner = FocusedGameBrowser(args.work_dir / "runner")
    lure = FocusedGameBrowser(args.work_dir / "lure")
    runner.work_dir.mkdir()
    lure.work_dir.mkdir()
    try:
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        report["chrome_status"] = subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True
        ).stdout.strip()
        run(runner, lure, args, report)
        report.update(status="passed", browser_e2e=True)
    except Exception as error:
        report.update(status="failed", browser_e2e=False, error=repr(error))
        for role, browser in (("runner", runner), ("lure", lure)):
            if report.get(f"{role}_opened"):
                try:
                    browser.activate()
                    report[f"{role}_failure_render"] = browser.ev(R)
                    browser.pw("screenshot", "--filename",
                               str(args.out / f"{role}-failure.png"))
                except Exception as diagnostic_error:  # noqa: BLE001
                    report[f"{role}_diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if report.get("assistant_started"):
            try:
                runner.activate()
                RESOURCES.stop(runner)
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              assistant_cleanup_error=repr(error))
        if report.get("fixture_arranged"):
            try:
                LIVE.control(args.backend_url, "map/restore", map=CITY.MAP_NAME)
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              fixture_cleanup_error=repr(error))
        if report.get("paused") and not args.natural_phase_fixture:
            try:
                clock_pair(runner, lure, args.backend_url, "resume")
            except Exception as error:  # noqa: BLE001
                report.update(status="failed", browser_e2e=False,
                              clock_cleanup_error=repr(error))
        for role, browser in (("lure", lure), ("runner", runner)):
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
        raise RuntimeError("same-cell Stand-to-Run Chrome proof or cleanup failed")


if __name__ == "__main__":
    main()
