"""Offline AAA guards for RandomMove dynamic-NPC-occupancy Chrome evidence."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


PATH = Path(__file__).with_name("assistant-roam-live-occupancy-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_roam_live_occupancy_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def gate() -> dict:
    return {
        "player_drawn": True, "player_frame_url": "/player/frame",
        "map_ready": True,
        "background": {"ready": True, "failed": 0},
        "textures": {"failed": 0},
        "actor_count": 3,
        "sprites": {"loaded": 3, "loading": 0, "failed": 0, "not_loaded": 0},
        "unrendered": [],
    }


def report() -> dict:
    player = "entity/player/RoamOccupancyTester"
    waypoints = [[96, 16], [160, 16], [224, 16], [288, 16],
                 [352, 16], [416, 16], [480, 16], [544, 16]]
    initial = {
        "event": "motion_plan", "seq": 10, "id": player, "movement_id": 2,
        "from": [32, 16], "endpoint": [544, 16],
        "waypoint_count": len(waypoints), "mounted": False,
    }
    blocked = {
        "event": "motion_stopped", "seq": 12, "id": player,
        "movement_id": 2, "reason": "blocked", "position": [224, 16],
    }
    resumed = {
        "event": "motion_plan", "seq": 14, "id": player, "movement_id": 3,
        "from": [224, 16], "endpoint": [736, 48], "waypoint_count": 9,
    }
    motion = lambda identity: {
        "movement_id": identity, "source": "assistant", "run_id": 7,
        "actor_id": player, "map_id": SUBJECT.MAP,
    }
    return {
        "source": {
            "first_city_sample": list(SUBJECT.CITY.CITY_SAMPLE),
            "second_non_city_sample": list(SUBJECT.CITY.NON_CITY_SAMPLE),
        },
        "server": {"debug_random_seed": 0},
        "render_gates": [gate(), gate(), gate(), gate(), gate()],
        "start": [32, 16],
        "source_path": {
            "request_end": list(SUBJECT.CITY.NON_CITY_SAMPLE),
            "effective_end": [544, 16], "waypoints": waypoints,
        },
        "geometry": {
            "blocker": [288, 16], "preceding_waypoint": [224, 16],
            "blocker_index": 3, "vacate": [288, 176],
        },
        "player_id": player, "run_id": 7, "run_id_after": 7,
        "target_before_block": "", "target_after_vacate": "",
        "city_events": [],
        "initial_plan": initial, "blocked_stop": blocked,
        "resumed_plan": resumed,
        "initial_server_motion": motion(2),
        "resumed_server_motion": motion(3),
        "blocker": {
            "id": SUBJECT.BLOCKER_ID, "name": SUBJECT.BLOCKER,
            "kind": "enemy", "actor_class": "monster", "state": 1,
            "hp": 5000, "has_sprite": True, "frame_url": "/monster/frame",
            "rendered_as": "sprite", "world_x": 288, "world_y": 16,
        },
        "vacated_blocker": {
            "id": SUBJECT.BLOCKER_ID, "state": 1, "hp": 5000,
            "world_x": 288, "world_y": 176,
        },
        "vacated_npc_change": {
            "event": "npc_changed", "seq": 13,
            "id": SUBJECT.BLOCKER_ID, "state": 1,
        },
        "movement_events": [initial, blocked, resumed],
        "transport_gap": False,
    }


def test_source_geometry_uses_nonterminal_actor_free_waypoint() -> None:
    # Arrange: an observed source path prefix and original Hangzhou .obs.
    origin = [17218, 11741]
    waypoints = [[17312, 11760], [17376, 11792], [17440, 11824],
                 [17504, 11856], [17568, 11888], [17632, 11920],
                 [17696, 11952], [17760, 11984], [17824, 12016],
                 [17888, 12048]]
    path = {"request_end": list(SUBJECT.CITY.NON_CITY_SAMPLE),
            "waypoints": waypoints}

    # Act
    clear = SUBJECT.choose_geometry(origin, [], path)
    occupied = SUBJECT.choose_geometry(
        origin, [{"world_x": 17504, "world_y": 11856}], path
    )

    # Assert
    assert clear["blocker_index"] == 3
    assert clear["blocker"] == waypoints[3]
    assert clear["preceding_waypoint"] == waypoints[2]
    assert clear["vacate"] not in waypoints
    assert SUBJECT.LIVE.cell(clear["vacate"]) != SUBJECT.LIVE.cell(origin)
    assert occupied["blocker_index"] == 4
    assert occupied["blocker"] == waypoints[4]


def test_assessor_accepts_blocked_roam_then_new_sample() -> None:
    # Arrange
    evidence = report()

    # Act
    checks = SUBJECT.assess(evidence)

    # Assert
    assert all(checks.values())
    assert evidence["resumed_plan"]["endpoint"] != evidence["initial_plan"]["endpoint"]


@pytest.mark.parametrize(
    ("mutation", "failed"),
    (
        ("failed_player_frame", "source_seed_and_render_gate"),
        ("failed_npc_sprite", "source_seed_and_render_gate"),
        ("wrong_seed", "source_seed_and_render_gate"),
        ("city_sample_moved", "city_sample_then_source_random_route"),
        ("wrong_first_endpoint", "city_sample_then_source_random_route"),
        ("wrong_waypoint_count", "city_sample_then_source_random_route"),
        ("manual_initial_motion", "city_sample_then_source_random_route"),
        ("wrong_initial_target", "city_sample_then_source_random_route"),
        ("missing_enemy_image", "real_standing_npc_entered_planned_cell"),
        ("running_enemy", "real_standing_npc_entered_planned_cell"),
        ("wrong_blocker_cell", "real_standing_npc_entered_planned_cell"),
        ("route_arrived", "live_waypoint_block_stops_original_roam_motion"),
        ("wrong_stop_position", "live_waypoint_block_stops_original_roam_motion"),
        ("prior_replan", "live_waypoint_block_stops_original_roam_motion"),
        ("new_assistant_run", "relocation_then_new_roam_plan_in_same_run"),
        ("wrong_retry_target", "relocation_then_new_roam_plan_in_same_run"),
        ("missing_relocation_order", "relocation_then_new_roam_plan_in_same_run"),
        ("manual_retry_motion", "relocation_then_new_roam_plan_in_same_run"),
        ("transport_gap", "typed_transport_without_gap_or_manual_override"),
        ("manual_override", "typed_transport_without_gap_or_manual_override"),
    ),
)
def test_assessor_rejects_false_green(mutation: str, failed: str) -> None:
    # Arrange
    evidence = copy.deepcopy(report())
    if mutation == "failed_player_frame":
        evidence["render_gates"][0]["player_frame_url"] = ""
    elif mutation == "failed_npc_sprite":
        evidence["render_gates"][2]["sprites"]["failed"] = 1
    elif mutation == "wrong_seed":
        evidence["server"]["debug_random_seed"] = 1
    elif mutation == "city_sample_moved":
        evidence["city_events"] = [evidence["initial_plan"]]
    elif mutation == "wrong_first_endpoint":
        evidence["initial_plan"]["endpoint"] = [500, 16]
    elif mutation == "wrong_waypoint_count":
        evidence["initial_plan"]["waypoint_count"] = 7
    elif mutation == "manual_initial_motion":
        evidence["initial_server_motion"]["source"] = "manual"
    elif mutation == "wrong_initial_target":
        evidence["target_before_block"] = "entity/monster"
    elif mutation == "missing_enemy_image":
        evidence["blocker"]["frame_url"] = ""
    elif mutation == "running_enemy":
        evidence["blocker"]["state"] = 2
    elif mutation == "wrong_blocker_cell":
        evidence["blocker"]["world_x"] = 352
    elif mutation == "route_arrived":
        evidence["blocked_stop"]["reason"] = "arrived"
    elif mutation == "wrong_stop_position":
        evidence["blocked_stop"]["position"] = [288, 16]
    elif mutation == "prior_replan":
        evidence["resumed_plan"]["seq"] = 11
    elif mutation == "new_assistant_run":
        evidence["run_id_after"] = 8
    elif mutation == "wrong_retry_target":
        evidence["target_after_vacate"] = "entity/monster"
    elif mutation == "missing_relocation_order":
        evidence["vacated_npc_change"]["seq"] = 15
    elif mutation == "manual_retry_motion":
        evidence["resumed_server_motion"]["source"] = "manual"
    elif mutation == "transport_gap":
        evidence["transport_gap"] = True
    elif mutation == "manual_override":
        evidence["movement_events"].append({"reason": "manual_override"})

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(evidence)
    assert error.value.args[0][failed] is False
