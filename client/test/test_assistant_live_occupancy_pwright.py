"""Offline AAA guards against false-green live-occupancy Chrome reports."""

from __future__ import annotations

import copy
import importlib.util
import struct
from pathlib import Path

import pytest


PATH = Path(__file__).with_name("assistant-live-occupancy-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_live_occupancy_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def path_frame(*, blocked: bool = False) -> bytes:
    """Tiny size-prefixed FlatBuffers S2cPathResponse with two coordinates."""
    frame = bytearray(100)
    struct.pack_into("<II", frame, 0, 96, 20)
    struct.pack_into("<HHHH", frame, 12, 8, 12, 4, 8)
    struct.pack_into("<i", frame, 24, 12)
    frame[28] = 65
    struct.pack_into("<I", frame, 32, 16)
    struct.pack_into("<HHHHHH", frame, 36, 12, 28, 4, 12,
                     20 if blocked else 0, 24)
    struct.pack_into("<i", frame, 48, 12)
    struct.pack_into("<iiii", frame, 52, 96, 16, 96, 16)
    frame[68] = 1 if blocked else 0
    struct.pack_into("<I", frame, 72, 8)
    struct.pack_into("<Iiiii", frame, 80, 2, 32, 16, 96, 16)
    return bytes(frame)


def gate() -> dict:
    return {"player_drawn": True, "player_frame_url": "/player/frame",
            "map_ready": True, "background": {"ready": True, "failed": 0},
            "textures": {"failed": 0}, "actor_count": 2,
            "sprites": {"loaded": 2, "loading": 0, "failed": 0, "not_loaded": 0},
            "unrendered": []}


def report() -> dict:
    player = "entity/player/OccupancyTester"
    path = [[96, 16], [160, 16], [224, 16], [288, 16],
            [352, 16], [416, 16], [480, 16], [544, 16]]
    initial = {"seq": 11, "event": "motion_plan", "id": player,
               "movement_id": 12, "waypoint_count": 8, "mounted": False,
               "endpoint": [544, 16]}
    blocked = {"seq": 20, "event": "motion_stopped", "id": player,
               "movement_id": 12, "position": [160, 16], "reason": "blocked"}
    resumed = {"seq": 22, "event": "motion_plan", "id": player,
               "movement_id": 13, "from": [160, 16], "waypoint_count": 6,
               "endpoint": [544, 16]}
    motion = lambda movement_id: {"movement_id": movement_id, "source": "assistant",
                                   "run_id": 4, "actor_id": player, "map_id": SUBJECT.MAP}
    return {
        "source": {"herb": SUBJECT.HERB, "blocker": SUBJECT.BLOCKER},
        "render_gates": [gate(), gate(), gate(), gate(), gate()],
        "geometry": {"blocker": [224, 16], "vacate": [224, 176],
                     "target": [544, 16], "static_path": {"waypoints": path}},
        "herb": {"id": SUBJECT.HERB_ID, "name": SUBJECT.HERB,
                 "kind": "task", "actor_class": "task", "interaction": "gather",
                 "has_sprite": True, "frame_url": "/herb.png", "rendered_as": "sprite"},
        "blocker": {"id": SUBJECT.BLOCKER_ID, "name": SUBJECT.BLOCKER,
                    "has_sprite": True, "frame_url": "/blocker.png",
                    "rendered_as": "sprite", "kind": "enemy", "state": 1, "hp": 100,
                    "world_x": 224, "world_y": 16},
        "vacated_blocker": {"id": SUBJECT.BLOCKER_ID, "world_x": 224, "world_y": 176,
                            "state": 1, "hp": 100},
        "vacated_npc_change": {"seq": 21, "event": "npc_changed",
                               "id": SUBJECT.BLOCKER_ID, "state": 1},
        "npc_events": [{"seq": 21, "event": "npc_changed",
                        "id": SUBJECT.BLOCKER_ID, "state": 1}],
        "player_id": player, "run_id": 4, "run_id_after": 4,
        "target_before_block": SUBJECT.HERB_ID,
        "target_after_vacate": SUBJECT.HERB_ID,
        "initial_plan": initial, "blocked_stop": blocked, "resumed_plan": resumed,
        "initial_server_motion": motion(12), "resumed_server_motion": motion(13),
        "movement_events": [initial, blocked, resumed], "transport_gap": False,
    }


def test_flatbuffers_source_path_decodes_defaults_and_occupied_target() -> None:
    # Arrange
    clear, blocked = path_frame(), path_frame(blocked=True)

    # Act
    first = SUBJECT.decode_source_path(clear)
    second = SUBJECT.decode_source_path(blocked)

    # Assert
    assert first == {"request_end": [96, 16], "effective_end": [96, 16],
                     "target_was_blocked": False, "waypoints": [[32, 16], [96, 16]]}
    assert second["target_was_blocked"] is True


@pytest.mark.parametrize("mutation", ("bad_prefix", "wrong_kind", "no_end", "truncated"))
def test_flatbuffers_source_path_rejects_wrong_or_truncated_frames(mutation: str) -> None:
    # Arrange
    frame = bytearray(path_frame())
    if mutation == "bad_prefix":
        struct.pack_into("<I", frame, 0, 1)
    elif mutation == "wrong_kind":
        frame[28] = 64
    elif mutation == "no_end":
        struct.pack_into("<H", frame, 42, 0)
    else:
        frame = frame[:-1]

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.decode_source_path(bytes(frame))


def test_url_preflight_accepts_only_separate_tailnet_origins() -> None:
    # Arrange
    page = "http://dev.example.com:9391/xlqy-proof/?debug-simulation=1&server-port=14883"
    backend = "http://dev.example.com:14883"

    # Act / Assert
    assert SUBJECT.checked_url(page, backend, "/xlqy-proof/") == (backend, 14883)
    with pytest.raises(AssertionError):
        SUBJECT.checked_url(page.replace("server-port=14883", "server-port=7003"),
                            backend, "/xlqy-proof/")
    with pytest.raises(AssertionError):
        SUBJECT.checked_url(page.replace(":9391", ":14883"), backend, "/xlqy-proof/")
    with pytest.raises(AssertionError):
        SUBJECT.checked_url(page.replace("dev.example.com", "localhost"),
                            backend, "/xlqy-proof/")


def test_geometry_uses_real_source_cells_and_avoids_existing_actor(monkeypatch) -> None:
    # Arrange: the original obstacle grid has clear east and west corridors.
    start = [18184, 5944]

    def source_straight_path(_backend: str, origin: list[int], end: list[int]) -> dict:
        dx = 1 if end[0] > origin[0] else -1
        col, line = SUBJECT.cell(origin)
        points = [[(col + step * dx) * 64 + 32, line * 32 + 16]
                  for step in range(1, 9)]
        return {"request_end": end, "effective_end": end,
                "target_was_blocked": False, "waypoints": points}

    monkeypatch.setattr(SUBJECT, "path_request", source_straight_path)

    # Act
    clear = SUBJECT.select_geometry(start, [], "unused")
    occupied_east = SUBJECT.select_geometry(
        start, [{"world_x": 18400, "world_y": 5936}], "unused"
    )

    # Assert
    assert clear["direction"] == [1, 0]
    assert clear["blocker"] == [18400, 5936]
    assert clear["target"] == [18720, 5936]
    assert clear["vacate"] not in clear["static_path"]["waypoints"]
    assert occupied_east["direction"] == [-1, 0]
    assert occupied_east["blocker"] != clear["blocker"]


def test_assessment_accepts_authoritative_block_and_same_run_retry() -> None:
    # Arrange
    evidence = report()

    # Act
    checks = SUBJECT.assess(evidence)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "failed"),
    (
        ("broken_player_image", "source_and_full_render_gate"),
        ("missing_render_gate", "source_and_full_render_gate"),
        ("broken_enemy_image", "real_source_actors"),
        ("wrong_enemy_name", "real_source_actors"),
        ("wrong_herb_class", "real_source_actors"),
        ("wrong_herb_interaction", "real_source_actors"),
        ("running_enemy", "real_source_actors"),
        ("blocker_moved_early", "real_source_actors"),
        ("path_count_mismatch", "initial_assistant_motion"),
        ("manual_initial_motion", "initial_assistant_motion"),
        ("wrong_initial_target", "initial_assistant_motion"),
        ("arrived_not_blocked", "standing_npc_blocks_live_waypoint"),
        ("wrong_stop_id", "standing_npc_blocks_live_waypoint"),
        ("player_entered_blocker", "standing_npc_blocks_live_waypoint"),
        ("new_run", "vacated_cell_replans_same_resource"),
        ("wrong_retry_target", "vacated_cell_replans_same_resource"),
        ("missing_relocation_event", "vacated_cell_replans_same_resource"),
        ("late_relocation_event", "vacated_cell_replans_same_resource"),
        ("retry_from_wrong_point", "vacated_cell_replans_same_resource"),
        ("manual_retry_motion", "vacated_cell_replans_same_resource"),
        ("transport_gap", "transport_no_gap_and_no_manual_motion"),
        ("manual_override", "transport_no_gap_and_no_manual_motion"),
        ("missing_stop_trace", "transport_no_gap_and_no_manual_motion"),
    ),
)
def test_assessment_rejects_false_green(mutation: str, failed: str) -> None:
    # Arrange
    evidence = copy.deepcopy(report())
    if mutation == "broken_player_image":
        evidence["render_gates"][2]["player_frame_url"] = ""
    elif mutation == "missing_render_gate":
        evidence["render_gates"] = []
    elif mutation == "broken_enemy_image":
        evidence["blocker"]["frame_url"] = ""
    elif mutation == "wrong_enemy_name":
        evidence["blocker"]["name"] = "伪怪"
    elif mutation == "wrong_herb_class":
        evidence["herb"]["actor_class"] = "monster"
    elif mutation == "wrong_herb_interaction":
        evidence["herb"]["interaction"] = "dig"
    elif mutation == "running_enemy":
        evidence["blocker"]["state"] = 2
    elif mutation == "blocker_moved_early":
        evidence["blocker"]["world_x"] = 288
    elif mutation == "path_count_mismatch":
        evidence["initial_plan"]["waypoint_count"] = 7
    elif mutation == "manual_initial_motion":
        evidence["initial_server_motion"]["source"] = "manual"
    elif mutation == "wrong_initial_target":
        evidence["target_before_block"] = ""
    elif mutation == "arrived_not_blocked":
        evidence["blocked_stop"]["reason"] = "arrived"
    elif mutation == "wrong_stop_id":
        evidence["blocked_stop"]["movement_id"] = 99
    elif mutation == "player_entered_blocker":
        evidence["blocked_stop"]["position"] = [224, 16]
    elif mutation == "new_run":
        evidence["run_id_after"] = 5
    elif mutation == "wrong_retry_target":
        evidence["target_after_vacate"] = ""
    elif mutation == "missing_relocation_event":
        evidence["npc_events"] = []
    elif mutation == "late_relocation_event":
        evidence["vacated_npc_change"]["seq"] = 23
    elif mutation == "retry_from_wrong_point":
        evidence["resumed_plan"]["from"] = [32, 16]
    elif mutation == "manual_retry_motion":
        evidence["resumed_server_motion"]["source"] = "manual"
    elif mutation == "transport_gap":
        evidence["transport_gap"] = True
    elif mutation == "missing_stop_trace":
        evidence["movement_events"] = [event for event in evidence["movement_events"]
                                       if event["event"] != "motion_stopped"]
    else:
        evidence["movement_events"].append({"event": "motion_stopped",
                                            "id": evidence["player_id"],
                                            "reason": "manual_override"})

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(evidence)
    assert str(error.value) and failed in str(error.value)
