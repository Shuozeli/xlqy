"""Offline false-green guards for the two-account Chrome motion proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


PATH = Path(__file__).with_name("assistant-peer-motion-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_peer_motion_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)

ACTOR = "entity/player/ArOwner01"
MAP = SUBJECT.CITY.MAP_NAME


def sprite(state: int, x: int, y: int) -> dict:
    return {
        "map_name": MAP, "map_ready": True, "background_ready": True,
        "background_failed": 0, "texture_failed": 0,
        "local_player_drawn": True,
        "local_player_frame_url": "/sprite/peer-local",
        "remote_player_sprites_visible": 1,
        "remote_sprite_key_visible": True,
        "remote": {
            "id": ACTOR, "kind": "player", "has_sprite": True,
            "rendered_as": "sprite", "frame_url": "/sprite/owner",
            "texture_url": "/sheet/owner", "screen_x": -64,
            "screen_y": 32, "state": 1, "world_x": x, "world_y": y,
            "render_intent": {
                "state": state, "action": "跑步" if state == 2 else "站立",
                "requested_url": "/sprite/owner",
            },
        },
    }


def plan(seq: int, movement_id: int, start: list[int], end: list[int]) -> dict:
    return {
        "event": "motion_plan", "seq": seq, "id": ACTOR,
        "map_id": MAP, "from": start, "endpoint": end,
        "waypoint_count": 6 if movement_id == 7 else 8,
        "speed": 4, "movement_id": movement_id,
        "server_time_ms": 2_000 if movement_id == 7 else 6_000,
        "mounted": False,
    }


def stopped(seq: int) -> dict:
    return {
        "event": "motion_stopped", "seq": seq, "id": ACTOR,
        "map_id": MAP, "position": [224, 16], "movement_id": 7,
        "server_time_ms": 5_000, "reason": "blocked",
    }


def evidence() -> dict:
    first = plan(10, 7, [32, 16], [544, 16])
    stop = stopped(12)
    second = plan(14, 8, [224, 16], [736, 48])
    peer_first = {**first, "seq": 30}
    peer_stop = {**stop, "seq": 34}
    peer_second = {**second, "seq": 36}
    return {
        "accounts": {"owner": "apmo123", "peer": "apmp123"},
        "characters": {"owner": "ArOwner01", "peer": "ArPeer001"},
        "fixture": {"players": {
            "owner": {"account": "apmo123", "name": "ArOwner01", "point": [32, 16]},
            "peer": {"account": "apmp123", "name": "ArPeer001", "point": [96, 16]},
        }},
        "websockets": {"owner": {"opened": True}, "peer": {"opened": True}},
        "initial_owner_map": MAP, "initial_peer_map": MAP,
        "owner_start": [32, 16], "peer_start": [96, 16],
        "actor_id": ACTOR,
        "source": {
            "first_city_sample": list(SUBJECT.CITY.CITY_SAMPLE),
            "second_non_city_sample": list(SUBJECT.CITY.NON_CITY_SAMPLE),
        },
        "server": {"debug_random_seed": 0},
        "source_path": {
            "request_end": list(SUBJECT.CITY.NON_CITY_SAMPLE),
            "effective_end": [544, 16],
            "waypoints": [[96, 16], [160, 16], [224, 16], [288, 16],
                          [416, 16], [544, 16]],
        },
        "geometry": {"blocker_index": 3, "blocker": [288, 16],
                     "preceding_waypoint": [224, 16]},
        "peer_snapshots": [
            sprite(1, 32, 16), sprite(2, 32, 16),
            sprite(1, 224, 16), sprite(2, 224, 16),
        ],
        "owner_events": [first, stop, second],
        "peer_events": [peer_first, peer_stop, peer_second],
        "owner_transport_gap": False, "peer_transport_gap": False,
        "assistant_run_id": 3, "assistant_run_id_after": 3,
    }


def test_complete_peer_typed_transport_and_sprite_evidence_passes() -> None:
    # Arrange
    report = evidence()

    # Act
    checks = SUBJECT.assess(report)

    # Assert
    assert len(checks) == 6 and all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "failed"),
    (
        ("same_account", "two_independent_nearby_accounts"),
        ("same_character", "two_independent_nearby_accounts"),
        ("peer_socket_closed", "two_independent_nearby_accounts"),
        ("peer_far_away", "two_independent_nearby_accounts"),
        ("missing_remote_sprite", "peer_sprite_loaded_at_each_motion_boundary"),
        ("missing_remote_texture", "peer_sprite_loaded_at_each_motion_boundary"),
        ("missing_visual_key", "peer_sprite_loaded_at_each_motion_boundary"),
        ("remote_offscreen", "peer_sprite_loaded_at_each_motion_boundary"),
        ("peer_stays_stand", "peer_sprite_loaded_at_each_motion_boundary"),
        ("peer_stale_stand_action", "peer_sprite_loaded_at_each_motion_boundary"),
        ("peer_never_stops", "peer_sprite_loaded_at_each_motion_boundary"),
        ("wrong_seed", "source_roam_path_and_initial_typed_plan"),
        ("wrong_path", "source_roam_path_and_initial_typed_plan"),
        ("npc_changed_only", "source_roam_path_and_initial_typed_plan"),
        ("wrong_peer_first_id", "source_roam_path_and_initial_typed_plan"),
        ("wrong_peer_first_endpoint", "source_roam_path_and_initial_typed_plan"),
        ("missing_peer_stop", "peer_received_terminal_blocked_stop_before_new_plan"),
        ("peer_stop_arrived", "peer_received_terminal_blocked_stop_before_new_plan"),
        ("peer_stop_before_plan", "peer_received_terminal_blocked_stop_before_new_plan"),
        ("peer_teleported_at_stop", "peer_received_terminal_blocked_stop_before_new_plan"),
        ("missing_peer_new_plan", "peer_received_replanned_motion_in_order"),
        ("peer_new_id_not_incremented", "peer_received_replanned_motion_in_order"),
        ("peer_replan_before_stop", "peer_received_replanned_motion_in_order"),
        ("new_assistant_run", "peer_received_replanned_motion_in_order"),
        ("peer_transport_gap", "no_npc_changed_only_false_green_or_transport_gap"),
        ("manual_override", "no_npc_changed_only_false_green_or_transport_gap"),
    ),
)
def test_false_green_mutations_fail(mutation: str, failed: str) -> None:
    # Arrange
    report = copy.deepcopy(evidence())
    if mutation == "same_account":
        report["accounts"]["peer"] = report["accounts"]["owner"]
    elif mutation == "same_character":
        report["characters"]["peer"] = report["characters"]["owner"]
    elif mutation == "peer_socket_closed":
        report["websockets"]["peer"]["opened"] = False
    elif mutation == "peer_far_away":
        report["peer_start"] = [800, 800]
    elif mutation == "missing_remote_sprite":
        report["peer_snapshots"][1]["remote"]["rendered_as"] = "dot"
    elif mutation == "missing_remote_texture":
        report["peer_snapshots"][1]["remote"]["texture_url"] = None
    elif mutation == "missing_visual_key":
        report["peer_snapshots"][1]["remote_sprite_key_visible"] = False
    elif mutation == "remote_offscreen":
        report["peer_snapshots"][1]["remote"]["screen_x"] = 600
    elif mutation == "peer_stays_stand":
        report["peer_snapshots"][1]["remote"]["render_intent"]["state"] = 1
    elif mutation == "peer_stale_stand_action":
        report["peer_snapshots"][1]["remote"]["render_intent"]["action"] = "站立"
    elif mutation == "peer_never_stops":
        report["peer_snapshots"][2]["remote"]["render_intent"]["state"] = 2
    elif mutation == "wrong_seed":
        report["server"]["debug_random_seed"] = 1
    elif mutation == "wrong_path":
        report["source_path"]["effective_end"] = [800, 16]
    elif mutation == "npc_changed_only":
        report["peer_events"] = [
            {"event": "npc_changed", "seq": 30, "id": ACTOR, "state": 2}
        ]
    elif mutation == "wrong_peer_first_id":
        report["peer_events"][0]["movement_id"] = 33
    elif mutation == "wrong_peer_first_endpoint":
        report["peer_events"][0]["endpoint"] = [800, 16]
    elif mutation == "missing_peer_stop":
        report["peer_events"].pop(1)
    elif mutation == "peer_stop_arrived":
        report["peer_events"][1]["reason"] = "arrived"
    elif mutation == "peer_stop_before_plan":
        report["peer_events"][1]["seq"] = 29
    elif mutation == "peer_teleported_at_stop":
        report["peer_snapshots"][2]["remote"]["world_x"] = 999
    elif mutation == "missing_peer_new_plan":
        report["peer_events"].pop(2)
    elif mutation == "peer_new_id_not_incremented":
        report["owner_events"][2]["movement_id"] = 7
        report["peer_events"][2]["movement_id"] = 7
    elif mutation == "peer_replan_before_stop":
        report["peer_events"][2]["seq"] = 33
    elif mutation == "new_assistant_run":
        report["assistant_run_id_after"] = 4
    elif mutation == "peer_transport_gap":
        report["peer_transport_gap"] = True
    elif mutation == "manual_override":
        report["peer_events"].append({
            "event": "motion_stopped", "seq": 37, "id": ACTOR,
            "reason": "manual_override",
        })

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(report)
    assert error.value.args[0][failed] is False


def test_browser_claim_does_not_conflate_typed_peer_plan_with_npc_changed() -> None:
    # Arrange
    doc = SUBJECT.__doc__.lower()

    # Act / Assert
    assert "two-account" in doc
    assert "npcchanged" in doc
    assert "does not observe" in doc
    assert "dorun/sendspcrun" in doc
