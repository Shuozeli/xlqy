"""AAA guards for q7's drawn-pose synchronization gate."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


def load_contract(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.removesuffix(".py"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


OLD = load_contract("assistant-reaffirm-peer-contract.py")
Q7 = load_contract("assistant-peer-synchrony-contract.py")
ACTOR = "entity/player/ReaffirmOwner"


def evidence() -> dict:
    waypoints = [[96 + 64 * index, 48 + 32 * index] for index in range(8)]
    plan = {
        "event": "motion_plan", "seq": 1, "id": ACTOR, "map_id": "杭州城",
        "movement_id": 9, "from": [32, 16], "endpoint": waypoints[-1],
        "raw_dest": OLD.RAW_DESTINATION, "speed": 4, "mounted": False,
        "waypoint_count": 8, "server_time_ms": 1_000,
    }
    repeats = [{
        "event": "motion_reaffirmed", "seq": index + 1, "id": ACTOR,
        "map_id": "杭州城", "movement_id": 9, "reaffirm_seq": index,
        "position": [32 + 200 * index, 16 + 100 * index],
        "raw_dest": OLD.RAW_DESTINATION, "speed": 4,
        "server_time_ms": 1_000 + 1_000 * index,
    } for index in (1, 2)]
    samples = []
    for index in range(23):
        t_ms = index * 100
        point = [32 + 20 * index, 16 + 10 * index]
        samples.append({
            "t_ms": t_ms, "server_clock_ms": 1_000 + t_ms,
            "server_clock_basis": "read-only scheduler phase",
            "server_phase": {"sim_ms": 1_000 + t_ms},
            "owner_render_time_ms": 5_000 + t_ms,
            "peer_render_time_ms": 4_951 + t_ms,
            "both_render_clocks_paused": True,
            "owner": point.copy(), "peer": point.copy(),
            "peer_position_basis": "render_intent.world_position",
            "peer_authoritative": [0, 0],
            "owner_motion_id": 9, "owner_drawn": True,
            "peer_sprite": True, "peer_state": 2,
        })
    return {
        "actor_id": ACTOR, "accounts": {"owner": "owner", "peer": "peer"},
        "websockets": {"owner": {"opened": True}, "peer": {"opened": True}},
        "render_ready": True, "city_events": [], "start": [32, 16],
        "source_path": {"request_end": OLD.RAW_DESTINATION,
                        "effective_end": waypoints[-1], "waypoints": waypoints},
        "events": {role: copy.deepcopy([plan, *repeats]) for role in ("owner", "peer")},
        "run_id_before": 2, "run_id_after": 2,
        "transport_gap": {"owner": False, "peer": False},
        "transport_start": {"owner": 0, "peer": 0},
        "samples": samples,
    }


def test_q7_accepts_synchronized_drawn_poses_with_distinct_authority() -> None:
    # Arrange
    report = evidence()

    # Act
    old_checks = OLD.assess(report)
    q7_checks = Q7.assess(report)

    # Assert
    assert len(old_checks) == 6 and all(old_checks.values())
    assert q7_checks == {"synchronized_drawn_pose_at_shared_server_time": True}


def test_q7_rejects_a_one_second_owner_lag_that_six_old_gates_allow() -> None:
    # Arrange: each actor follows the same route smoothly, but the owner does
    # not begin its draw until the peer has already advanced for 1 second.
    report = evidence()
    for index, row in enumerate(report["samples"]):
        owner_index = max(index - 10, 0)
        row["owner"] = [32 + 20 * owner_index, 16 + 10 * owner_index]

    # Act
    old_checks = OLD.assess(report)
    with pytest.raises(AssertionError) as failure:
        Q7.assess(report)

    # Assert: the old independent per-role route checks really are false-green.
    assert len(old_checks) == 6 and all(old_checks.values())
    assert failure.value.args[0] == {
        "synchronized_drawn_pose_at_shared_server_time": False,
    }


def test_q7_rejects_authoritative_snapshot_substitution() -> None:
    # Arrange
    report = evidence()
    for row in report["samples"]:
        row["peer_position_basis"] = "world_x/world_y"

    # Act
    with pytest.raises(AssertionError) as failure:
        Q7.assess(report)

    # Assert
    assert failure.value.args[0]["synchronized_drawn_pose_at_shared_server_time"] is False


def test_q7_rejects_mismatched_client_phase_even_when_poses_match() -> None:
    # Arrange
    report = evidence()
    report["samples"][10]["peer_render_time_ms"] += 1_000

    # Act
    old_checks = OLD.assess(report)
    with pytest.raises(AssertionError) as failure:
        Q7.assess(report)

    # Assert
    assert len(old_checks) == 6 and all(old_checks.values())
    assert failure.value.args[0]["synchronized_drawn_pose_at_shared_server_time"] is False
