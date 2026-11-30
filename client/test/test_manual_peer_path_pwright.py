"""Offline false-green guards for the source-style manual peer proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


PATH = Path(__file__).with_name("manual-peer-path-pwright.py")
SPEC = importlib.util.spec_from_file_location("manual_peer_path_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)
ACTOR = "entity/player/ArOwner01"


def sprite(state: int, x: float, y: float) -> dict:
    return {
        "map_name": SUBJECT.CITY.MAP_NAME, "map_ready": True,
        "background_ready": True, "background_failed": 0, "texture_failed": 0,
        "local_player_drawn": True, "local_player_frame_url": "/sprite/local",
        "remote_player_sprites_visible": 1, "remote_sprite_key_visible": True,
        "remote": {
            "id": ACTOR, "kind": "player", "has_sprite": True,
            "rendered_as": "sprite", "frame_url": "/sprite/remote",
            "texture_url": "/sheet/remote", "screen_x": -64, "screen_y": 32,
            "world_x": x, "world_y": y,
            "render_intent": {
                "state": state, "action": "跑步" if state == 2 else "站立",
                "requested_url": "/sprite/remote",
                "world_position": [x, y],
            },
        },
    }


def evidence() -> dict:
    first = [224, 80]
    second = [96, 144]
    third = first
    events = []
    for index, target in enumerate((first, second, third), start=1):
        events.extend((
            {"event": "pose", "seq": index * 2, "id": ACTOR,
             "pose": "run", "raw_dest": target, "speed": 4},
            {"event": "pose_applied", "seq": index * 2 + 1,
             "id": ACTOR, "entity_found": True},
        ))
    return {
        "actor_id": ACTOR,
        "accounts": {"owner": "a", "peer": "b"},
        "websockets": {"owner": {"opened": True}, "peer": {"opened": True}},
        "peer_events": events,
        "peer_transport_gap": False,
        "targets": {"first": first, "second": second, "third": third},
        "routes": {"first": {
            "path": {"waypoints": [[96, 16], [160, 16], first]},
            "gap": 14, "route_mid": [60, 16], "direct_mid": [60, 30],
        }},
        "snapshots": {
            "baseline": sprite(1, 32, 16),
            "initial_route": sprite(2, 32, 16),
            "initial_mid": sprite(2, 60, 16),
            "before_boundary": sprite(2, 60, 16),
            "replan_boundary": sprite(2, 96, 16),
            "second_mid": sprite(2, 96, 30),
            "held_before": sprite(1, 96, 48),
            "held_after": sprite(1, 96, 48),
        },
        "path_calls": [
            {"url": "http://example/path?strict_source=true", "status": 200,
             "injected": False},
            {"url": "http://example/path?strict_source=true", "status": 200,
             "injected": False},
            {"url": "http://example/path?strict_source=true", "status": 422,
             "injected": True},
        ],
        "before_boundary_call_count": 1,
        "second_route_mid": [96, 30],
        "same_cell_strict_status": 422,
        "owner_before_hold": [40, 16],
        "owner_after_hold": [60, 16],
    }


def test_complete_peer_manual_route_and_failure_evidence_passes() -> None:
    # Arrange
    report = evidence()

    # Act
    checks = SUBJECT.assess(report)

    # Assert
    assert len(checks) == 6 and all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "failed"),
    (
        ("straight_line", "strict_typed_route_not_a_straight_segment_or_snap"),
        ("teleport", "strict_typed_route_not_a_straight_segment_or_snap"),
        ("no_second_packet", "raw_manual_runs_without_invented_motion_plan"),
        ("fabricated_plan", "raw_manual_runs_without_invented_motion_plan"),
        ("early_replan", "repeated_run_turns_only_at_next_nonterminal_waypoint"),
        ("missing_real_422", "strict_422_holds_peer_despite_authoritative_motion"),
        ("hold_teleport", "strict_422_holds_peer_despite_authoritative_motion"),
        ("not_strict", "all_peer_queries_strict_and_only_expected_requests"),
        ("missing_sprite", "two_real_accounts_and_visible_sprites"),
    ),
)
def test_evidence_rejects_false_green(mutation: str, failed: str) -> None:
    # Arrange
    report = copy.deepcopy(evidence())
    if mutation == "straight_line":
        report["snapshots"]["initial_mid"]["remote"]["render_intent"]["world_position"][1] = 30
    elif mutation == "teleport":
        report["snapshots"]["initial_mid"]["remote"]["render_intent"]["world_position"] = [224, 80]
    elif mutation == "no_second_packet":
        report["peer_events"] = [event for event in report["peer_events"]
                                 if event.get("raw_dest") != [96, 144]]
    elif mutation == "fabricated_plan":
        report["peer_events"].append({"event": "motion_plan", "id": ACTOR})
    elif mutation == "early_replan":
        report["before_boundary_call_count"] = 2
    elif mutation == "missing_real_422":
        report["same_cell_strict_status"] = 200
    elif mutation == "hold_teleport":
        report["snapshots"]["held_after"]["remote"]["render_intent"]["world_position"][0] = 130
    elif mutation == "not_strict":
        report["path_calls"][1]["url"] = "http://example/path?mounted=false"
    elif mutation == "missing_sprite":
        report["snapshots"]["second_mid"]["remote"]["frame_url"] = ""

    # Act
    with pytest.raises(AssertionError) as failure:
        SUBJECT.assess(report)

    # Assert
    assert failure.value.args[0][failed] is False


def test_source_axis_prediction_distinguishes_first_bend_from_raw_destination() -> None:
    # Arrange
    start, waypoint, raw = [32, 16], [96, 16], [224, 80]

    # Act
    routed = SUBJECT.source_step(start, waypoint, 4, 140)
    direct = SUBJECT.source_step(start, raw, 4, 140)

    # Assert
    assert routed == [60, 16]
    assert direct == [60, 30]
    assert SUBJECT.distance(routed, direct) == 14


def test_position_evidence_reads_drawn_pose_instead_of_authoritative_snapshot() -> None:
    # Arrange
    snapshot = sprite(2, 32, 16)
    snapshot["remote"]["render_intent"]["world_position"] = [60, 30]

    # Act
    observed = SUBJECT.position(snapshot)

    # Assert
    assert observed == [60, 30]
    assert [snapshot["remote"]["world_x"], snapshot["remote"]["world_y"]] == [32, 16]


def test_transport_cursor_rejects_an_old_matching_run() -> None:
    # Arrange
    stale = {"seq": 2, "event": "pose", "id": ACTOR,
             "pose": "run", "raw_dest": [224, 80]}
    fresh = {"seq": 3, "event": "pose", "id": ACTOR,
             "pose": "run", "raw_dest": [96, 144]}
    batch = {"gap": False, "latest": 3, "events": [stale, fresh]}

    # Act
    observed = SUBJECT.fresh_transport_events(batch, 2)

    # Assert
    assert observed == [fresh]


def test_transport_cursor_refuses_a_lost_history_window() -> None:
    # Arrange
    batch = {"gap": True, "latest": 131, "events": []}

    # Act
    with pytest.raises(AssertionError) as failure:
        SUBJECT.fresh_transport_events(batch, 2)

    # Assert
    assert "lost packet evidence" in str(failure.value)
