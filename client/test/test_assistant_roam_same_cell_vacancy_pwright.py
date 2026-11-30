"""Offline AAA guards against false-green same-cell vacancy Chrome reports."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


PATH = Path(__file__).with_name("assistant-roam-same-cell-vacancy-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_roam_same_cell_vacancy", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def render_gate() -> dict:
    return {
        "player_drawn": True, "player_frame_url": "/player/frame",
        "map_ready": True, "background": {"ready": True, "failed": 0},
        "textures": {"failed": 0}, "actor_count": 3,
        "sprites": {"loaded": 3, "loading": 0, "failed": 0, "not_loaded": 0},
        "unrendered": [],
    }


def report() -> dict:
    runner_id = "entity/player/VacRun"
    blocked_cell = SUBJECT.BLOCKED_POINT
    initial = {
        "event": "motion_plan", "id": runner_id, "seq": 10,
        "movement_id": 2, "endpoint": [8736, 15696], "waypoint_count": 13,
        "speed": 4,
    }
    blocked = {
        "event": "motion_stopped", "id": runner_id, "seq": 11,
        "movement_id": 2, "reason": "blocked", "position": [9056, 9328],
    }
    change = {
        "event": "npc_changed", "id": SUBJECT.ACTOR_ID, "seq": 12,
        "state": 2,
    }
    npc_run_plan = {
        "event": "motion_plan", "id": SUBJECT.ACTOR_ID, "seq": 13,
        "from": list(blocked_cell), "endpoint": [8864, 9264],
        "waypoint_count": 4,
    }
    replanned = {
        "event": "motion_plan", "id": runner_id, "seq": 14,
        "movement_id": 3, "from": [9056, 9328], "endpoint": [15712, 14096],
        "waypoint_count": 8,
    }
    npc = {
        "id": SUBJECT.ACTOR_ID, "name": SUBJECT.ROAM.BLOCKER,
        "state": 1, "hp": 5000, "has_sprite": True,
        "frame_url": "/source/sprite", "rendered_as": "sprite",
        "world_x": blocked_cell[0], "world_y": blocked_cell[1],
    }
    first_path = [[8800, 9328], [8864, 9328], [8928, 9328],
                  [8992, 9328], [9056, 9328], blocked_cell,
                  [9184, 9360], [9248, 9392], [9312, 9424],
                  [9376, 9456], [9440, 9488], [9504, 9520],
                  [8736, 15696]]
    replanned_path = [blocked_cell, [9184, 9360], [9248, 9392],
                      [9312, 9424], [9376, 9456], [9440, 9488],
                      [9504, 9520], [15712, 14096]]
    return {
        "server": {"debug_random_seed": 0},
        "source": {
            "first_city_sample": list(SUBJECT.CITY.CITY_SAMPLE),
            "second_non_city_sample": list(SUBJECT.CITY.NON_CITY_SAMPLE),
        },
        "fixture": {"players": {
            "runner": {"name": "VacRun"}, "lure": {"name": "VacPet"},
        }},
        "websockets": {"runner": {"opened": True}, "lure": {"opened": True}},
        "runner_start": list(SUBJECT.RUNNER_POINT),
        "lure_start": list(SUBJECT.LURE_POINT),
        "lure_pet_start": list(SUBJECT.PET_POINT),
        "post_run_replan_horizon_ms": 1_200,
        "post_run_replan_advance_ms": 100,
        "crossing_horizon_ms": 1_000,
        "crossing_advance_ms": 160,
        "controlled_source_ai_step": {
            "status": 204, "ordinary_ai_passes": 1,
            "logical_clock_advanced_ms": 0, "natural_timer_proof": False,
        },
        "render_gates": [render_gate() for _ in range(6)],
        "geometry": {"blocker": blocked_cell, "blocker_index": 5,
                     "preceding_waypoint": [9056, 9328]},
        "source_path": {"waypoints": first_path, "effective_end": [8736, 15696]},
        "initial_plan": initial, "blocked_stop": blocked,
        "standing_actor": npc, "engaged_actor": dict(npc),
        "blocked_actor": dict(npc),
        "running_actor": {**npc, "state": 2},
        "server_run_position": {
            "actor_position": list(blocked_cell), "actor_state": 2,
            "runner_position": list(blocked["position"]),
            "movement_pass_ms": 2_000, "simulation_time_ms": 2_000,
        },
        "run_change": change,
        "npc_run_plan": npc_run_plan,
        "engage_command_sent_after_block": True,
        "replanned_plan": replanned,
        "replanned_source_path": {"waypoints": replanned_path},
        "crossing": {
            "runner_position": list(blocked_cell),
            "npc_position": list(blocked_cell),
            "runner_cell": list(SUBJECT.LIVE.cell(blocked_cell)),
            "npc_cell": list(SUBJECT.LIVE.cell(blocked_cell)),
            "npc_state": 2,
            "server": {
                "actor_position": list(blocked_cell), "actor_state": 2,
                "runner_position": list(blocked_cell),
                "movement_pass_ms": 2_160, "simulation_time_ms": 2_160,
            },
            "server_runner_cell": list(SUBJECT.LIVE.cell(blocked_cell)),
            "server_npc_cell": list(SUBJECT.LIVE.cell(blocked_cell)),
        },
        "run_id_before": 7, "run_id_after": 7,
        "transport_events": [initial, blocked, change, npc_run_plan, replanned],
        "transport_gap": False,
    }


def test_source_gate_requires_paused_clock_and_real_source_ai_pass() -> None:
    if not SUBJECT.ORIGINAL_SOURCE_ROOT.is_dir():
        pytest.skip("set XLQY_ORIGINAL_SOURCE to a local original-source checkout")
    # Arrange / Act
    source = SUBJECT.source_gate()

    # Assert
    assert len(source["controlled_source_ai_step_sha256"]) == 64
    assert len(source["npc_movement_pass_sha256"]) == 64
    assert len(source["one_second_main_loop_clock_sha256"]) == 64
    assert len(source["natural_25_frame_tick_sha256"]) == 64


def natural_report() -> dict:
    evidence = report()
    del evidence["controlled_source_ai_step"]
    evidence["post_run_replan_advance_ms"] = 0
    evidence["natural_source_ai_tick"] = {
        "mode": "ordinary_25_frame_scheduler",
        "explicit_ai_step_calls": 0,
        "post_run_movement_barrier_ms": 40,
        "armed_before_resume": {
            "position": list(SUBJECT.BLOCKED_POINT), "state": 1,
            "active_ai": True, "ai_timer": 0,
            "simulation_time_ms": 2_000,
        },
        "first_run_sample": {
            "position": list(SUBJECT.BLOCKED_POINT), "state": 2,
            "active_ai": True, "ai_timer": 1,
            "simulation_time_ms": 3_000,
        },
        "poll_attempts": 20,
        "wall_to_first_run_sample_ms": 1_050,
        "wall_elapsed_ms": 1_050,
        "logical_advance_ms": 1_040,
        "browser_logical_advance_ms": 1_040,
        "actor_id": SUBJECT.ACTOR_ID,
        "actor_state": 2,
        "actor_cell": list(SUBJECT.LIVE.cell(SUBJECT.BLOCKED_POINT)),
    }
    return evidence


def test_accepts_natural_scheduler_without_explicit_ai_step() -> None:
    # Arrange
    evidence = natural_report()

    # Act
    checks = SUBJECT.assess(evidence)

    # Assert
    assert all(checks.values())
    assert "controlled_source_ai_step" not in evidence


def test_natural_scheduler_allows_a_few_ordinary_movement_frames_in_old_cell() -> None:
    # Arrange: Chrome needs time to observe Run and pause the 40 ms scheduler.
    evidence = natural_report()
    evidence["running_actor"]["world_x"] += 2
    evidence["server_run_position"]["actor_position"][0] += 3

    # Act
    checks = SUBJECT.assess(evidence)

    # Assert
    assert all(checks.values())


def paused_natural_report() -> dict:
    evidence = report()
    del evidence["controlled_source_ai_step"]

    def phase(milliseconds: int, frame: int, ai: int, last: int = 0,
              counter: int = 0) -> dict:
        value = {
            "sim_ms": milliseconds, "paused": 1, "world_frame_count": frame,
            "natural_ai_pass_count": ai, "next_ai_due_ms": ai * 1_000,
            "world_next_frame_due_ms": milliseconds + 40,
        }
        if last:
            value.update(mainloop_initialized=1, mainloop_last_ms=last,
                         mainloop_counter=counter, mainloop_next_due_ms=last + 1_000)
        return value

    def advance(before: dict, after: dict, frames: int,
                browser: bool = True) -> dict:
        return {"before": before, "after": after, "frames": frames,
                "server_delta_ms": frames * 40,
                "browser_delta_ms": frames * 40 if browser else 0}

    startup = phase(0, 1, 1)
    prelogin = phase(920, 24, 1)
    epoch = phase(1_040, 27, 2, 1_040)
    before = phase(4_960, 125, 5, 4_040, 3)
    after = phase(5_000, 126, 6, 4_040, 3)
    callback = phase(5_040, 127, 6, 5_040, 4)
    evidence["prestart_phase_advance_ms"] = 480
    evidence["post_run_replan_advance_ms"] = 40
    evidence["initial_plan"]["server_time_ms"] = 3_040
    evidence["blocked_stop"]["server_time_ms"] = 4_960
    evidence["blocked_phase"] = before
    stopped = SUBJECT.source_nonterminal_blocked_stop(
        evidence["source_path"]["waypoints"], evidence["geometry"]["blocker_index"],
        evidence["initial_plan"]["speed"]
    )
    evidence["blocked_stop"]["position"] = stopped
    evidence["server_run_position"]["runner_position"] = stopped.copy()
    evidence["replanned_plan"]["from"] = stopped.copy()
    evidence["replanned_plan"]["server_time_ms"] = 5_040
    evidence["natural_phase_fixture"] = {
        "startup": startup, "prelogin": advance(startup, prelogin, 23, False),
        "session_epoch": advance(prelogin, epoch, 3),
        "city_callback": {"after": phase(2_040, 52, 3, 2_040, 1)},
        "initial_plan_callback": {"after": phase(3_040, 77, 4, 3_040, 2)},
        "post_run_callback": advance(after, callback, 1),
        "explicit_ai_step_calls": 0, "resume_calls": 0,
    }
    evidence["natural_source_ai_tick"] = {
        "mode": "ordinary_25_frame_scheduler_paused",
        "explicit_ai_step_calls": 0, "resume_calls": 0,
        "arm_phase": before, "phase_wait": None,
        "phase_before": before, "frame_advance": advance(before, after, 1),
        "armed_before_advance": {
            "position": list(SUBJECT.BLOCKED_POINT), "state": 1,
            "active_ai": True, "ai_timer": 0, "simulation_time_ms": 4_960,
        },
        "first_run_sample": {
            "position": list(SUBJECT.BLOCKED_POINT), "state": 2,
            "active_ai": True, "ai_timer": 1, "simulation_time_ms": 5_000,
        },
        "actor_id": SUBJECT.ACTOR_ID, "actor_state": 2,
        "actor_cell": list(SUBJECT.LIVE.cell(SUBJECT.BLOCKED_POINT)),
    }
    return evidence


def test_accepts_acknowledged_natural_25_frame_scheduler_without_resume() -> None:
    # Arrange
    evidence = paused_natural_report()

    # Act
    checks = SUBJECT.assess(evidence)

    # Assert
    assert all(checks.values())
    assert SUBJECT.paused_phase_contract(evidence)


@pytest.mark.parametrize("change", (
    "resume", "explicit_ai", "wrong_frame_count", "duplicate_ai",
    "callback_before_run", "wrong_browser_delta", "timer_twice", "relocated_actor",
    "fake_startup", "wrong_prelogin", "wrong_epoch", "wrong_city_callback",
    "wrong_plan_time", "missing_post_run_callback", "wrong_replan_time",
))
def test_rejects_false_paused_natural_scheduler_proof(change: str) -> None:
    # Arrange
    evidence = paused_natural_report()
    tick = evidence["natural_source_ai_tick"]
    fixture = evidence["natural_phase_fixture"]
    if change == "resume":
        tick["resume_calls"] = 1
    elif change == "explicit_ai":
        tick["explicit_ai_step_calls"] = 1
    elif change == "wrong_frame_count":
        tick["frame_advance"]["after"]["world_frame_count"] += 1
    elif change == "duplicate_ai":
        tick["frame_advance"]["after"]["natural_ai_pass_count"] += 1
    elif change == "callback_before_run":
        tick["phase_before"]["mainloop_next_due_ms"] = 4_980
    elif change == "wrong_browser_delta":
        tick["frame_advance"]["browser_delta_ms"] = 2_400
    elif change == "timer_twice":
        tick["first_run_sample"]["ai_timer"] = 2
    elif change == "relocated_actor":
        tick["first_run_sample"]["position"][0] += 1
    elif change == "fake_startup":
        fixture["startup"]["natural_ai_pass_count"] = 2
    elif change == "wrong_prelogin":
        fixture["prelogin"]["server_delta_ms"] = 1_000
    elif change == "wrong_epoch":
        fixture["session_epoch"]["after"]["mainloop_last_ms"] += 1
    elif change == "wrong_city_callback":
        fixture["city_callback"]["after"]["mainloop_counter"] = 2
    elif change == "wrong_plan_time":
        evidence["initial_plan"]["server_time_ms"] += 40
    elif change == "missing_post_run_callback":
        fixture["post_run_callback"]["after"]["mainloop_counter"] -= 1
    elif change == "wrong_replan_time":
        evidence["replanned_plan"]["server_time_ms"] += 40

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess(evidence)


def test_idle_frames_wait_for_ai_without_rescheduling_or_triggering_it(monkeypatch) -> None:
    # Arrange
    before = copy.deepcopy(paused_natural_report()["natural_source_ai_tick"]["phase_before"])
    before["sim_ms"] -= 160
    before["world_frame_count"] -= 4
    after = copy.deepcopy(paused_natural_report()["natural_source_ai_tick"]["phase_before"])
    waited = {"before": before, "after": after, "frames": 4,
              "server_delta_ms": 160, "browser_delta_ms": 160}
    calls = []

    def advance(backend, frames, name, browsers):
        calls.append((backend, frames, name, browsers))
        return waited

    monkeypatch.setattr(SUBJECT, "advance_natural_frames", advance)

    # Act
    observed, evidence = SUBJECT.wait_before_due_ai("backend", "VacRun", before, ())

    # Assert
    assert observed == after and evidence == waited
    assert calls == [("backend", 4, "VacRun", ())]
    assert SUBJECT.idle_phase_wait_ok({"arm_phase": before, "phase_before": after,
                                      "phase_wait": waited})


@pytest.mark.parametrize(("prior", "target", "speed", "expected"), (
    ([9056, 9328], [9120, 9328], 4, [9064, 9328]),
    ([160, 80], [224, 112], 8, [176, 88]),
    ([224, 112], [160, 80], 4, [216, 108]),
    ([160, 80], [163, 81], 4, [163, 81]),
))
def test_original_nonterminal_stop_keeps_same_frame_partial_step(prior, target, speed, expected):
    # Arrange
    route = [prior, target, [1000, 1000]]

    # Act
    position = SUBJECT.source_nonterminal_blocked_stop(route, 1, speed)

    # Assert
    assert position == expected


def test_paused_phase_proof_rejects_the_old_extra_idle_frame_stop() -> None:
    # Arrange
    evidence = paused_natural_report()
    evidence["blocked_stop"]["position"] = evidence["geometry"]["preceding_waypoint"].copy()

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(evidence)
    assert error.value.args[0]["standing_source_npc_blocked_random_route"] is False


@pytest.mark.parametrize("mutation", ("ai_tick", "callback", "duplicate_frame",
                                     "browser_delta", "deadline", "resumed"))
def test_idle_wait_evidence_rejects_early_callbacks_or_extra_ai(mutation) -> None:
    # Arrange
    after = copy.deepcopy(paused_natural_report()["natural_source_ai_tick"]["phase_before"])
    before = copy.deepcopy(after)
    before["sim_ms"] -= 160
    before["world_frame_count"] -= 4
    waited = {"before": before, "after": after, "frames": 4,
              "server_delta_ms": 160, "browser_delta_ms": 160}
    tick = {"arm_phase": before, "phase_before": after, "phase_wait": waited}
    if mutation == "ai_tick":
        after["natural_ai_pass_count"] += 1
    elif mutation == "callback":
        after["mainloop_counter"] += 1
    elif mutation == "duplicate_frame":
        after["world_frame_count"] += 1
    elif mutation == "browser_delta":
        waited["browser_delta_ms"] += 40
    elif mutation == "deadline":
        after["mainloop_next_due_ms"] += 40
    elif mutation == "resumed":
        after["paused"] = 0

    # Act
    valid = SUBJECT.idle_phase_wait_ok(tick)

    # Assert
    assert valid is False


def test_idle_wait_rejects_mainloop_before_ai_without_advancing(monkeypatch) -> None:
    # Arrange
    phase = copy.deepcopy(paused_natural_report()["natural_source_ai_tick"]["phase_before"])
    phase["mainloop_next_due_ms"] = phase["next_ai_due_ms"]
    calls = []
    monkeypatch.setattr(SUBJECT, "advance_natural_frames", lambda *args: calls.append(args))

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.wait_before_due_ai("backend", "VacRun", phase, ())
    assert calls == []


def test_natural_frame_driver_acks_each_source_frame_then_syncs_equal_paused_delta(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    # Arrange
    events: list[tuple] = []
    states = iter({
        "sim_ms": milliseconds, "paused": 1, "world_frame_count": frame,
        "world_next_frame_due_ms": milliseconds + 40,
        "next_assistant_poll_due_ms": 100,
    } for milliseconds, frame in ((0, 1), (40, 2), (80, 3)))

    def phase(backend: str, runner: str = "") -> dict:
        assert backend == "http://server.example" and runner == "VacRun"
        value = next(states)
        events.append(("phase", value["sim_ms"]))
        return value

    class Response:
        status = 204

        def __enter__(self):
            return self

        def __exit__(self, *args):
            return None

        def read(self):
            return b""

    def request(value, timeout: int):
        assert value.get_method() == "POST" and timeout == 30
        assert value.full_url.endswith("/advance/40")
        events.append(("server", 40))
        return Response()

    class Browser:
        def __init__(self, role: str):
            self.role = role

        def activate(self):
            events.append((self.role, "activate"))

        def ev(self, expression: str):
            if expression.endswith(".timeline.seconds"):
                return 10.0
            if expression.endswith(".timeline.paused"):
                return True
            assert expression == "window.xlqy_time('advance',80);true"
            events.append((self.role, "advance", 80))
            return True

        def wait(self, expression: str):
            assert "10.08" in expression and "paused===true" in expression
            events.append((self.role, "ack", 80))

    monkeypatch.setattr(SUBJECT, "scheduler_phase", phase)
    monkeypatch.setattr(SUBJECT, "urlopen", request)

    # Act
    result = SUBJECT.advance_natural_frames(
        "http://server.example", 2, "VacRun", (Browser("runner"), Browser("lure"))
    )

    # Assert
    assert events[:5] == [("phase", 0), ("server", 40), ("phase", 40),
                          ("server", 40), ("phase", 80)]
    assert result["server_delta_ms"] == result["browser_delta_ms"] == 80
    assert ("runner", "advance", 80) in events and ("lure", "advance", 80) in events
    assert not any("resume" in str(event) for event in events)


@pytest.mark.parametrize(("position", "natural", "expected"), (
    ([SUBJECT.BLOCKED_POINT[0], SUBJECT.BLOCKED_POINT[1]], False, True),
    ([SUBJECT.BLOCKED_POINT[0] + 2, SUBJECT.BLOCKED_POINT[1]], False, False),
    ([SUBJECT.BLOCKED_POINT[0] + 2, SUBJECT.BLOCKED_POINT[1]], True, True),
    ([SUBJECT.BLOCKED_POINT[0] + 64, SUBJECT.BLOCKED_POINT[1]], True, False),
))
def test_run_gate_respects_controlled_exactness_and_natural_cell(
    position: list[int], natural: bool, expected: bool
) -> None:
    # Arrange / Act
    accepted = SUBJECT.actor_at_original_blocker(position, natural)

    # Assert
    assert accepted is expected


def test_natural_resume_releases_server_only_after_both_browser_clocks(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    # Arrange
    events: list[str] = []

    class Browser:
        def __init__(self, role: str) -> None:
            self.role = role

        def activate(self) -> None:
            events.append(self.role + ":activate")

        def ev(self, expression: str) -> bool:
            assert "xlqy_time('resume',0)" in expression
            events.append(self.role + ":resume")
            return True

        def wait(self, expression: str) -> None:
            assert expression.endswith(".timeline.paused===false")
            events.append(self.role + ":ready")

    class Response:
        status = 204

        def __enter__(self) -> Response:
            return self

        def __exit__(self, *args: object) -> None:
            return None

        def read(self) -> bytes:
            return b""

    def fake_urlopen(request: object, timeout: int) -> Response:
        assert getattr(request, "full_url").endswith("/debug/simulation/resume")
        assert getattr(request, "get_method")() == "POST"
        assert timeout == 30
        events.append("server:resume")
        return Response()

    monkeypatch.setattr(SUBJECT, "urlopen", fake_urlopen)
    runner, lure = Browser("runner"), Browser("lure")

    # Act
    SUBJECT.resume_server_last(runner, lure, "http://server.example")

    # Assert
    assert events == [
        "runner:activate", "runner:resume", "runner:ready",
        "lure:activate", "lure:resume", "lure:ready",
        "runner:activate", "server:resume",
    ]


@pytest.mark.parametrize("change", (
    "hidden_controlled_step", "explicit_call", "wrong_mode", "wrong_barrier",
    "unarmed", "no_ai_timer", "not_run", "no_time_advance", "zero_polls",
    "zero_logical_time",
    "too_long", "wrong_actor", "wrong_state", "left_cell",
))
def test_rejects_false_natural_scheduler_proof(change: str) -> None:
    # Arrange
    evidence = natural_report()
    tick = evidence["natural_source_ai_tick"]
    if change == "hidden_controlled_step":
        evidence["controlled_source_ai_step"] = report()["controlled_source_ai_step"]
    elif change == "explicit_call":
        tick["explicit_ai_step_calls"] = 1
    elif change == "wrong_mode":
        tick["mode"] = "controlled_debug_step"
    elif change == "wrong_barrier":
        tick["post_run_movement_barrier_ms"] = 0
    elif change == "unarmed":
        tick["armed_before_resume"]["active_ai"] = False
    elif change == "no_ai_timer":
        tick["first_run_sample"]["ai_timer"] = 0
    elif change == "not_run":
        tick["first_run_sample"]["state"] = 1
    elif change == "no_time_advance":
        tick["first_run_sample"]["simulation_time_ms"] = 2_000
    elif change == "zero_polls":
        tick["poll_attempts"] = 0
    elif change == "zero_logical_time":
        tick["logical_advance_ms"] = 0
    elif change == "too_long":
        tick["wall_to_first_run_sample_ms"] = 4_501
    elif change == "wrong_actor":
        tick["actor_id"] = "entity/npc-spawn/replacement"
    elif change == "wrong_state":
        tick["actor_state"] = 1
    elif change == "left_cell":
        tick["actor_cell"][0] += 1

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(evidence)
    assert error.value.args[0]["source_seed_fixture_and_strict_render_gate"] is False


def test_accepts_same_npc_in_place_run_and_actual_assistant_crossing() -> None:
    # Arrange
    evidence = report()

    # Act
    checks = SUBJECT.assess(evidence)

    # Assert
    assert all(checks.values())
    assert evidence["standing_actor"]["world_x"] == (
        evidence["running_actor"]["world_x"]
    )


def test_rendered_player_position_uses_drawn_pose_not_stale_confirmation() -> None:
    # Arrange: a live motion plan leaves the last server confirmation behind.
    render = {
        "camera": {"player_x": 9100.25, "player_y": 9328.0},
        "player": {"predicted": [9100.25, 9328.0],
                   "confirmed": [9056.0, 9328.0]},
    }

    # Act
    point = SUBJECT.rendered_player_position(render)

    # Assert
    assert point == [9100, 9328]
    assert point != [round(value) for value in render["player"]["confirmed"]]


@pytest.mark.parametrize(
    ("mutation", "failed"),
    (
        ("wrong_seed", "source_seed_fixture_and_strict_render_gate"),
        ("bad_sprite", "source_seed_fixture_and_strict_render_gate"),
        ("wrong_websocket", "source_seed_fixture_and_strict_render_gate"),
        ("wrong_pet_spawn", "source_seed_fixture_and_strict_render_gate"),
        ("short_replan_horizon", "source_seed_fixture_and_strict_render_gate"),
        ("short_crossing_horizon", "source_seed_fixture_and_strict_render_gate"),
        ("ai_step_rejected", "source_seed_fixture_and_strict_render_gate"),
        ("ai_step_duplicated", "source_seed_fixture_and_strict_render_gate"),
        ("ai_step_claims_natural_timer", "source_seed_fixture_and_strict_render_gate"),
        ("ai_step_advanced_clock", "source_seed_fixture_and_strict_render_gate"),
        ("zero_replan_advance", "source_seed_fixture_and_strict_render_gate"),
        ("wrong_blocker_waypoint", "standing_source_npc_blocked_random_route"),
        ("non_source_actor", "standing_source_npc_blocked_random_route"),
        ("running_before_block", "standing_source_npc_blocked_random_route"),
        ("no_block", "standing_source_npc_blocked_random_route"),
        ("actor_runs_before_stop", "standing_source_npc_blocked_random_route"),
        ("wrong_initial_path", "standing_source_npc_blocked_random_route"),
        ("changed_id", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("relocated_actor", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("changed_hp", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("still_standing", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("missing_run_event", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("wrong_npc_route_origin", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("missing_npc_route", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("run_before_block", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("npc_replaced", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("not_engaged_after_block", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("new_assistant_run", "same_run_replans_and_traverses_occupied_source_cell"),
        ("replanned_before_run", "same_run_replans_and_traverses_occupied_source_cell"),
        ("route_avoids_cell", "same_run_replans_and_traverses_occupied_source_cell"),
        ("waypoint_count_mismatch", "same_run_replans_and_traverses_occupied_source_cell"),
        ("crossed_after_npc_left_cell", "same_run_replans_and_traverses_occupied_source_cell"),
        ("crossed_while_npc_stand", "same_run_replans_and_traverses_occupied_source_cell"),
        ("server_npc_left_cell", "same_run_replans_and_traverses_occupied_source_cell"),
        ("server_npc_position_left_cell", "same_run_replans_and_traverses_occupied_source_cell"),
        ("server_runner_missed_cell", "same_run_replans_and_traverses_occupied_source_cell"),
        ("server_runner_position_missed_cell", "same_run_replans_and_traverses_occupied_source_cell"),
        ("server_actor_stand_during_crossing", "same_run_replans_and_traverses_occupied_source_cell"),
        ("server_position_stale", "same_run_replans_and_traverses_occupied_source_cell"),
        ("client_predicted_stuck_before_cell", "same_run_replans_and_traverses_occupied_source_cell"),
        ("server_actor_reluctant_to_run", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("server_runner_moved_before_run", "same_npc_stand_to_run_without_relocation_or_replacement"),
        ("wrong_route_origin", "same_run_replans_and_traverses_occupied_source_cell"),
        ("manual_override", "typed_transport_without_gap_or_manual_override"),
        ("transport_gap", "typed_transport_without_gap_or_manual_override"),
    ),
)
def test_rejects_false_green(mutation: str, failed: str) -> None:
    # Arrange
    evidence = copy.deepcopy(report())
    if mutation == "wrong_seed":
        evidence["server"]["debug_random_seed"] = 1
    elif mutation == "bad_sprite":
        evidence["render_gates"][2]["sprites"]["failed"] = 1
    elif mutation == "wrong_websocket":
        evidence["websockets"]["lure"]["opened"] = False
    elif mutation == "wrong_pet_spawn":
        evidence["lure_pet_start"][0] += 64
    elif mutation == "short_replan_horizon":
        evidence["post_run_replan_horizon_ms"] = 480
    elif mutation == "short_crossing_horizon":
        evidence["crossing_horizon_ms"] = 640
    elif mutation == "ai_step_rejected":
        evidence["controlled_source_ai_step"]["status"] = 409
    elif mutation == "ai_step_duplicated":
        evidence["controlled_source_ai_step"]["ordinary_ai_passes"] = 2
    elif mutation == "ai_step_claims_natural_timer":
        evidence["controlled_source_ai_step"]["natural_timer_proof"] = True
    elif mutation == "ai_step_advanced_clock":
        evidence["controlled_source_ai_step"]["logical_clock_advanced_ms"] = 1_000
    elif mutation == "zero_replan_advance":
        evidence["post_run_replan_advance_ms"] = 0
    elif mutation == "wrong_blocker_waypoint":
        evidence["source_path"]["waypoints"][5] = [9184, 9328]
    elif mutation == "non_source_actor":
        evidence["standing_actor"]["id"] = "invented/debug-npc"
    elif mutation == "running_before_block":
        evidence["standing_actor"]["state"] = 2
    elif mutation == "no_block":
        evidence["blocked_stop"]["reason"] = "arrived"
    elif mutation == "actor_runs_before_stop":
        evidence["blocked_actor"]["state"] = 2
    elif mutation == "wrong_initial_path":
        evidence["initial_plan"]["waypoint_count"] -= 1
    elif mutation == "changed_id":
        evidence["running_actor"]["id"] = "entity/npc-spawn/replacement"
    elif mutation == "relocated_actor":
        evidence["running_actor"]["world_x"] += 64
    elif mutation == "changed_hp":
        evidence["running_actor"]["hp"] -= 1
    elif mutation == "still_standing":
        evidence["running_actor"]["state"] = 1
    elif mutation == "missing_run_event":
        evidence["run_change"]["state"] = 1
    elif mutation == "wrong_npc_route_origin":
        evidence["npc_run_plan"]["from"][0] += 2
    elif mutation == "missing_npc_route":
        evidence["transport_events"].remove(evidence["npc_run_plan"])
    elif mutation == "run_before_block":
        evidence["run_change"]["seq"] = 9
    elif mutation == "npc_replaced":
        evidence["transport_events"].append({
            "event": "npc_despawned", "id": SUBJECT.ACTOR_ID, "seq": 12,
        })
    elif mutation == "not_engaged_after_block":
        evidence["engage_command_sent_after_block"] = False
    elif mutation == "new_assistant_run":
        evidence["run_id_after"] = 8
    elif mutation == "replanned_before_run":
        evidence["transport_events"].append({
            "event": "motion_plan", "id": "entity/player/VacRun", "seq": 11.5,
        })
    elif mutation == "route_avoids_cell":
        evidence["replanned_source_path"]["waypoints"][0] = [9056, 9328]
    elif mutation == "waypoint_count_mismatch":
        evidence["replanned_plan"]["waypoint_count"] -= 1
    elif mutation == "crossed_after_npc_left_cell":
        evidence["crossing"]["npc_cell"] = [132, 247]
    elif mutation == "crossed_while_npc_stand":
        evidence["crossing"]["npc_state"] = 1
    elif mutation == "server_npc_left_cell":
        evidence["crossing"]["server_npc_cell"][0] += 1
    elif mutation == "server_npc_position_left_cell":
        evidence["crossing"]["server"]["actor_position"][0] += 64
    elif mutation == "server_runner_missed_cell":
        evidence["crossing"]["server_runner_cell"][0] += 1
    elif mutation == "server_runner_position_missed_cell":
        evidence["crossing"]["server"]["runner_position"][0] += 64
    elif mutation == "server_actor_stand_during_crossing":
        evidence["crossing"]["server"]["actor_state"] = 1
    elif mutation == "server_position_stale":
        evidence["crossing"]["server"]["movement_pass_ms"] -= 40
    elif mutation == "client_predicted_stuck_before_cell":
        evidence["crossing"]["runner_position"] = list(evidence["blocked_stop"]["position"])
        evidence["crossing"]["runner_cell"] = list(
            SUBJECT.LIVE.cell(evidence["crossing"]["runner_position"])
        )
    elif mutation == "server_actor_reluctant_to_run":
        evidence["server_run_position"]["actor_state"] = 1
    elif mutation == "server_runner_moved_before_run":
        evidence["server_run_position"]["runner_position"][0] -= 64
    elif mutation == "wrong_route_origin":
        evidence["replanned_plan"]["from"] = [8992, 9328]
    elif mutation == "manual_override":
        evidence["transport_events"].append({"reason": "manual_override"})
    elif mutation == "transport_gap":
        evidence["transport_gap"] = True

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(evidence)
    assert error.value.args[0][failed] is False


def test_geometry_fixture_can_reach_pet_and_vacancy_cell() -> None:
    # Arrange: source .obs grid and the ordinary NPC pet-pursuit band.
    grid = SUBJECT.LIVE.source_map()

    # Act
    points = [SUBJECT.RUNNER_POINT, SUBJECT.LURE_POINT, SUBJECT.BLOCKED_POINT]
    passable = [SUBJECT.LIVE.passable(grid, point) for point in points]

    # Assert
    assert passable == [True, True, True]
    assert 300 < abs(SUBJECT.PET_POINT[0] - SUBJECT.BLOCKED_POINT[0]) < 400
    assert abs(SUBJECT.PET_POINT[1] - SUBJECT.BLOCKED_POINT[1]) < 200
    assert SUBJECT.LIVE.cell(SUBJECT.RUNNER_POINT) != SUBJECT.LIVE.cell(
        SUBJECT.BLOCKED_POINT
    )


def test_source_gate_pins_real_pet_spawn_offset_and_stand_to_run_vacancy() -> None:
    if not SUBJECT.ORIGINAL_SOURCE_ROOT.is_dir():
        pytest.skip("set XLQY_ORIGINAL_SOURCE to a local original-source checkout")
    # Arrange / Act
    source = SUBJECT.source_gate()

    # Assert
    assert source["stand_to_run_obstacle_clear"] == "KmNpc.cpp:242-279"
    assert len(source["kmnpc_cpp_sha256"]) == 64
    assert len(source["server_pet_spawn_offset_sha256"]) == 64
    assert len(source["one_second_main_loop_clock_sha256"]) == 64
