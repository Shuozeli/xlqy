"""AAA false-green guards for the natural two-account reaffirm proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


PATH = Path(__file__).with_name("assistant-reaffirm-peer-contract.py")
SPEC = importlib.util.spec_from_file_location("assistant_reaffirm_peer_contract", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)
ACTOR = "entity/player/ReaffirmOwner"


def evidence() -> dict:
    waypoints = [[96 + 64 * index, 48 + 32 * index] for index in range(8)]
    plan = {
        "event": "motion_plan", "seq": 1, "id": ACTOR, "map_id": "杭州城", "movement_id": 9,
        "from": [32, 16], "endpoint": waypoints[-1], "raw_dest": SUBJECT.RAW_DESTINATION,
        "speed": 4, "mounted": False, "waypoint_count": 8, "server_time_ms": 1000,
    }
    repeats = [{
        "event": "motion_reaffirmed", "seq": index + 1,
        "id": ACTOR, "map_id": "杭州城", "movement_id": 9,
        "reaffirm_seq": index, "position": [32 + 200 * index, 16 + 100 * index],
        "raw_dest": SUBJECT.RAW_DESTINATION, "speed": 4, "server_time_ms": 1000 + 1000 * index,
    } for index in (1, 2)]
    return {
        "actor_id": ACTOR, "accounts": {"owner": "owner", "peer": "peer"},
        "websockets": {"owner": {"opened": True}, "peer": {"opened": True}},
        "render_ready": True, "city_events": [], "start": [32, 16],
        "source_path": {"request_end": SUBJECT.RAW_DESTINATION,
                        "effective_end": waypoints[-1], "waypoints": waypoints},
        "events": {role: copy.deepcopy([plan, *repeats]) for role in ("owner", "peer")},
        "run_id_before": 2, "run_id_after": 2,
        "transport_gap": {"owner": False, "peer": False},
        "transport_start": {"owner": 0, "peer": 0},
        "samples": [{
            "t_ms": index * 100, "owner": [32 + 20 * index, 16 + 10 * index],
            "peer": [32 + 20 * index, 16 + 10 * index], "owner_motion_id": 9,
            "owner_drawn": True, "peer_sprite": True, "peer_state": 2,
        } for index in range(23)],
    }


def test_complete_natural_same_id_reaffirm_evidence_passes() -> None:
    # Arrange
    report = evidence()

    # Act
    checks = SUBJECT.assess(report)

    # Assert
    assert len(checks) == 6 and all(checks.values())


@pytest.mark.parametrize(("mutation", "failed"), (
    ("missing_second_peer_repeat", "two_natural_same_id_reaffirmations_on_both_accounts"),
    ("new_movement_id", "two_natural_same_id_reaffirmations_on_both_accounts"),
    ("snapped_raw_destination", "two_natural_same_id_reaffirmations_on_both_accounts"),
    ("fresh_plan", "one_identical_typed_source_route"),
    ("gap", "retained_route_without_transport_gap_or_stop"),
    ("stale_transport", "retained_route_without_transport_gap_or_stop"),
    ("hidden_peer", "visible_run_pose_and_source_frame_continuity"),
    ("peer_teleport", "visible_run_pose_and_source_frame_continuity"),
    ("stalled_peer", "both_presentations_follow_source_waypoints"),
))
def test_report_rejects_false_green(mutation: str, failed: str) -> None:
    # Arrange
    report = evidence()
    if mutation == "missing_second_peer_repeat":
        report["events"]["peer"].pop()
    elif mutation == "new_movement_id":
        report["events"]["peer"][-1]["movement_id"] = 10
    elif mutation == "snapped_raw_destination":
        report["events"]["peer"][-1]["raw_dest"] = report["source_path"]["effective_end"]
    elif mutation == "fresh_plan":
        report["events"]["peer"].append(copy.deepcopy(report["events"]["peer"][0]))
    elif mutation == "gap":
        report["transport_gap"]["peer"] = True
    elif mutation == "stale_transport":
        report["transport_start"]["peer"] = 3
    elif mutation == "hidden_peer":
        report["samples"][10]["peer_sprite"] = False
    elif mutation == "peer_teleport":
        report["samples"][10]["peer"] = [2000, 2000]
    elif mutation == "stalled_peer":
        for row in report["samples"]:
            row["peer"] = [32, 16]

    # Act
    with pytest.raises(AssertionError) as failure:
        SUBJECT.assess(report)

    # Assert
    assert failure.value.args[0][failed] is False
