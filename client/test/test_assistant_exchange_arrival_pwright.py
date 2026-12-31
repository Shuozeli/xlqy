"""False-green guards for the dedicated Assistant exchange arrival replay."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


PATH = Path(__file__).with_name("assistant-exchange-arrival-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_exchange_arrival_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def phases() -> tuple[dict, dict, dict]:
    before = {
        "sim_ms": 2_000, "paused": 1, "mainloop_initialized": 1,
        "mainloop_counter": 4, "mainloop_last_ms": 1_100,
        "mainloop_next_due_ms": 2_100,
        "last_assistant_poll_ms": 2_000,
        "next_assistant_poll_due_ms": 2_100,
    }
    ordinary = {**before, "sim_ms": 2_100, "mainloop_counter": 5,
                "mainloop_last_ms": 2_100, "mainloop_next_due_ms": 3_100,
                "last_assistant_poll_ms": 2_100,
                "next_assistant_poll_due_ms": 2_200}
    navigation = {**ordinary, "sim_ms": 2_200, "last_assistant_poll_ms": 2_200,
                  "next_assistant_poll_due_ms": 2_300}
    return before, ordinary, navigation


def motion() -> tuple[list[dict], int, int]:
    plan_ms, arrival_ms = 2_100, 2_700
    plan = {
        "event": "motion_plan", "seq": 8, "id": SUBJECT.ACTOR,
        "map_id": SUBJECT.MAP, "from": SUBJECT.START,
        "raw_dest": SUBJECT.DESTINATION, "endpoint": [16_800, 9_104],
        "waypoint_count": 8, "speed": 4, "movement_id": 19,
        "server_time_ms": plan_ms, "mounted": False,
    }
    stop = {
        "event": "motion_stopped", "seq": 15, "id": SUBJECT.ACTOR,
        "map_id": SUBJECT.MAP, "position": [16_576, 9_072],
        "movement_id": 19, "server_time_ms": arrival_ms, "reason": "arrived",
    }
    return [plan, stop], plan_ms, arrival_ms


def snapshots() -> tuple[dict, dict]:
    before = {
        "quantity": 1,
        "character": {"exp": 0, "numen": 0, "gold": 0, "fame": 0},
        "status": {"running": True, "phase": "exchanging", "run_id": 3},
        "chat": [],
    }
    after = copy.deepcopy(before)
    after["quantity"] = 0
    after["character"]["exp"] = 1000
    return before, after


def test_existing_world_has_one_item_outside_the_strict_exchange_rectangle():
    # Arrange
    start, destination = SUBJECT.START, SUBJECT.DESTINATION

    # Act
    identity = SUBJECT.fixture_identity()

    # Assert
    assert identity["world_id"] == "assistant/exchange-browser"
    assert identity["start"] == start and identity["destination"] == destination
    assert abs(start[0] - destination[0]) >= 200


def test_review_route_requires_the_seeded_identity_and_binary_backend():
    # Arrange
    backend = "http://server.tail.example:48000"
    url = ("http://review.tail.example:49000/?asset-base=" + backend
           + "&server-http-base=" + backend + "&ws-url=ws%3A%2F%2Fserver.tail.example%3A48000%2Fws"
           + "&debug-simulation=1&account=exchange-browser-account&password=seed"
           + "&char=%E5%85%91%E6%8D%A2%E5%8A%A9%E6%89%8B%E5%81%9C%E6%AD%A2")

    # Act / Assert
    SUBJECT.validate_url(url, backend)
    with pytest.raises(AssertionError, match="wrong WebSocket endpoint"):
        SUBJECT.validate_url(url.replace("%2Fws", "%2Fwrong"), backend)
    with pytest.raises(AssertionError, match="invalid char"):
        SUBJECT.validate_url(url.replace("%E5%81%9C%E6%AD%A2", "other"), backend)


def test_server_phase_distinguishes_source_callback_from_navigation_tick():
    # Arrange
    before, callback, navigation = phases()

    # Act / Assert
    SUBJECT.check_phase_step(before, callback, 100)
    SUBJECT.check_phase_step(callback, navigation, 100)


@pytest.mark.parametrize("mutation", ("early_callback", "missing_callback", "clock_jump",
                                      "poll_pending", "unpaused"))
def test_server_phase_rejects_false_cadence_evidence(mutation):
    # Arrange
    before, callback, _ = phases()
    callback = copy.deepcopy(callback)
    if mutation == "early_callback":
        before["mainloop_next_due_ms"] = 2_200
    elif mutation == "missing_callback":
        callback["mainloop_counter"] = 4
    elif mutation == "clock_jump":
        callback["sim_ms"] = 2_300
    elif mutation == "poll_pending":
        callback["next_assistant_poll_due_ms"] = callback["sim_ms"]
    else:
        callback["paused"] = 0

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.check_phase_step(before, callback, 100)


def test_typed_arrival_accepts_source_rectangle_instead_of_raw_destination():
    # Arrange
    events, plan_ms, arrival_ms = motion()

    # Act
    observed = SUBJECT.validate_motion(events, plan_ms, arrival_ms)

    # Assert
    assert observed["arrived"]["position"] != SUBJECT.DESTINATION
    assert observed["plan"]["movement_id"] == observed["arrived"]["movement_id"]


@pytest.mark.parametrize("mutation", ("missing_plan", "blocked", "wrong_movement",
                                      "outside_rectangle", "stop_before_plan",
                                      "wrong_plan_time", "early_stop", "duplicate_plan"))
def test_typed_arrival_rejects_false_positive_motion(mutation):
    # Arrange
    events, plan_ms, arrival_ms = motion()
    events = copy.deepcopy(events)
    if mutation == "missing_plan":
        events.pop(0)
    elif mutation == "blocked":
        events[1]["reason"] = "blocked"
    elif mutation == "wrong_movement":
        events[1]["movement_id"] = 20
    elif mutation == "outside_rectangle":
        events[1]["position"] = SUBJECT.START
    elif mutation == "stop_before_plan":
        events[1]["seq"] = 7
    elif mutation == "wrong_plan_time":
        events[0]["server_time_ms"] -= 100
    elif mutation == "early_stop":
        events[1]["server_time_ms"] = plan_ms
    else:
        events.insert(1, copy.deepcopy(events[0]))

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.validate_motion(events, plan_ms, arrival_ms)


def test_item_and_reward_gates_separate_arrival_from_exchange():
    # Arrange
    before, rewarded = snapshots()

    # Act
    SUBJECT.assert_quiet(before, before, 3)
    family = SUBJECT.assert_reward(before, rewarded, 3)

    # Assert
    assert family == "exp"


def test_the_experience_may_come_with_one_random_reward():
    # Arrange
    before, rewarded = snapshots()
    rewarded["character"]["numen"] = 1

    # Act
    family = SUBJECT.assert_reward(before, rewarded, 3)

    # Assert
    assert family == "numen"


@pytest.mark.parametrize("mutation", ("early_item", "early_reward", "early_exhaustion",
                                      "new_run_id", "two_random_rewards", "no_experience",
                                      "fame_only"))
def test_item_and_reward_gates_reject_false_green(mutation):
    # Arrange
    before, rewarded = snapshots()
    quiet = copy.deepcopy(before)
    if mutation == "early_item":
        quiet["quantity"] = 0
    elif mutation == "early_reward":
        quiet["character"]["gold"] = 1
    elif mutation == "early_exhaustion":
        quiet["chat"] = [{"text": SUBJECT.EXHAUSTED}]
    elif mutation == "new_run_id":
        quiet["status"]["run_id"] = 4
    elif mutation == "two_random_rewards":
        rewarded["character"].update(numen=1, gold=1)
    elif mutation == "no_experience":
        rewarded["character"].update(exp=0, gold=1)
    else:
        rewarded["character"]["exp"] = 0
        rewarded["character"]["fame"] = 1

    # Act / Assert
    with pytest.raises(AssertionError):
        if mutation in ("two_random_rewards", "no_experience", "fame_only"):
            SUBJECT.assert_reward(before, rewarded, 3)
        else:
            SUBJECT.assert_quiet(before, quiet, 3)


class HistoryBrowser:
    def __init__(self, batch):
        self.batch = batch

    def ev(self, expression):
        assert "xlqy_transport_history(4)" in expression
        return self.batch


def test_transport_reader_rejects_gap_and_reconnect():
    # Arrange
    batch = {"schema_version": 1, "epoch": 2, "after": 4, "latest": 5,
             "gap": False, "events": [{"seq": 5, "event": "motion_plan"}]}

    # Act / Assert
    assert SUBJECT.history(HistoryBrowser(batch), 4, 2)[0] == 5
    for field, value in (("gap", True), ("epoch", 3), ("latest", 6)):
        changed = {**batch, field: value}
        with pytest.raises(AssertionError):
            SUBJECT.history(HistoryBrowser(changed), 4, 2)
