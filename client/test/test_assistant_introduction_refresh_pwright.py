"""Offline AAA and false-green checks for uninterrupted NPC introduction proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-introduction-refresh-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_introduction_refresh", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()
ORIGIN = (17952, 7216)
ENDPOINT = (17952, 12976)
RUN = 7
PLAYER = "entity/player/RefreshTester"
PET = "entity/pet/RefreshTester"
TARGET_ID = SUBJECT.TARGET.target_id(SUBJECT.NPC_NAME)


def row(
    player: tuple[int | float, int | float], *,
    enemy: bool = False, target: bool = False,
    refresh: bool = False, hit: bool = False,
) -> dict:
    return {
        "visible": True, "map_name": SUBJECT.MAP_NAME,
        "map_ready": True, "background_ready": True,
        "player_sprite": True, "player_point": list(player),
        "player_predicted": list(player),
        "player_server_motion": {"source": "assistant", "run_id": RUN},
        "player_moving": True,
        "actors": {"loaded": 2, "loading": 0, "not_loaded": 0, "failed": 0},
        "actor_count": 2, "unrendered": [],
        "pet": {"id": PET, "hp": 100, "rendered_as": "sprite"},
        "enemy": ({"id": TARGET_ID, "name": SUBJECT.NPC_NAME,
                   "x": ENDPOINT[0], "y": ENDPOINT[1], "hp": 5000,
                   "rendered_as": "sprite"} if enemy else None),
        "running": True, "run_id": RUN,
        "assistant_target": TARGET_ID if target else "", "phase": "searching",
        "history": {"gap": False, "events": ([{
            "seq": 1, "actor_id": PET, "target_id": TARGET_ID,
            "kind_code": 1, "result_code": 5,
        }] if hit else [])},
        "transport": {"gap": False, "events": ([{
            "seq": 1, "event": "resync", "reason": "npc_visibility",
        }] if refresh else [])},
    }


def proof_rows() -> list[dict]:
    return [
        row(ORIGIN),
        row((17952, 7600)),  # Exactly 384 is still below strict refresh.
        row((17952, 7601), refresh=True),
        row((17952, 12400), enemy=True),
        row((17952, 12500), enemy=True, target=True, hit=True),
    ]


def test_source_boundary_actor_is_clear_and_enters_projected_refresh_view() -> None:
    # Arrange
    origin = (18184, 5944)
    current = (18024, 5844)

    # Act
    geometry = SUBJECT.source_boundary_fixture(origin, current)

    # Assert
    assert geometry["collision"] == 0
    assert geometry["exact_cell_centre"] is True
    assert geometry["clear_source_ray"] is True
    assert geometry["actor"] == (16864, 5104)
    assert geometry["first_candidate_x"] == geometry["actor"][0]
    assert not SUBJECT.TARGET.inside_source_view(origin, geometry["actor"])
    assert not SUBJECT.TARGET.inside_source_view(current, geometry["actor"])
    assert SUBJECT.TARGET.inside_source_view(
        geometry["projected_crossing"], geometry["actor"]
    )
    assert geometry["refresh_threshold"] == [512, 384]


@pytest.mark.parametrize(
    ("predicted", "running_ms", "source", "ready"),
    [
        ((10015, 11534), 0, "assistant", False),
        ((10035, 11534), 0, "assistant", False),
        ((10035, 11534), 1_000, "manual", False),
        ((10035, 11534), 1_000, "assistant", True),
    ],
)
def test_setup_requires_measured_motion_and_server_callback(
    predicted: tuple[int, int], running_ms: int, source: str, ready: bool,
) -> None:
    # Arrange
    origin = (10015, 11534)
    render = {
        "assistant_status_ui": {
            "running": True, "run_id": RUN,
            "statistics": {"running_ms": running_ms},
        },
        "player": {
            "confirmed": list(origin), "predicted": list(predicted),
            "server_motion": {"source": source, "run_id": RUN},
        },
    }

    # Act
    sample = SUBJECT.setup_motion_sample(render, origin, RUN)

    # Assert
    assert sample["ready"] is ready
    assert sample["point"] == predicted


def test_setup_rejects_visibility_crossing_before_actor_placement() -> None:
    # Arrange
    origin = (10015, 11534)
    render = {
        "assistant_status_ui": {
            "running": True, "run_id": RUN,
            "statistics": {"running_ms": 1_000},
        },
        "player": {
            "confirmed": list(origin), "predicted": [10528, 11534],
            "server_motion": {"source": "assistant", "run_id": RUN},
        },
    }

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.setup_motion_sample(render, origin, RUN)


def test_half_window_threshold_is_strict_on_both_axes() -> None:
    # Arrange
    x_edge = (ORIGIN[0] + 512, ORIGIN[1])
    y_edge = (ORIGIN[0], ORIGIN[1] + 384)

    # Act
    at_x = SUBJECT.displacement_crossed(ORIGIN, x_edge)
    at_y = SUBJECT.displacement_crossed(ORIGIN, y_edge)

    # Assert
    assert at_x is False and at_y is False
    assert SUBJECT.displacement_crossed(ORIGIN, (x_edge[0] + 1, x_edge[1])) is True
    assert SUBJECT.displacement_crossed(ORIGIN, (y_edge[0], y_edge[1] + 1)) is True


def test_same_run_refresh_introduces_actor_and_pet_hits() -> None:
    # Arrange
    rows = proof_rows()

    # Act
    result = SUBJECT.assess_uninterrupted(
        rows, origin=ORIGIN, endpoint=ENDPOINT,
        run_id=RUN, player_id=PLAYER, pet_id=PET,
    )

    # Assert
    assert result["run_id"] == RUN
    assert result["first_crossing_sample"] == 2
    assert result["first_refresh_sample"] == 2
    assert result["first_introduced_sample"] == 3
    assert result["first_pet_hit_seq"] == 1


@pytest.mark.parametrize(
    ("path", "replacement"),
    [
        ((0, "enemy"), row(ORIGIN, enemy=True)["enemy"]),
        ((0, "assistant_target"), TARGET_ID),
        ((0, "player_predicted"), [17952, 7601]),
        ((1, "map_ready"), False),
        ((1, "background_ready"), False),
        ((1, "player_sprite"), False),
        ((1, "actors", "loaded"), 1),
        ((1, "actors", "loading"), 1),
        ((1, "actors", "failed"), 1),
        ((1, "unrendered"), [TARGET_ID]),
        ((1, "pet", "rendered_as"), "dot"),
        ((1, "history", "gap"), True),
        ((1, "transport", "gap"), True),
        ((2, "transport", "events"), []),
        ((2, "player_predicted"), [17952, 7600]),
        ((2, "player_server_motion", "source"), "manual"),
        ((3, "run_id"), 8),
        ((3, "enemy", "x"), 1),
        ((3, "enemy", "rendered_as"), "dot"),
        ((4, "assistant_target"), ""),
        ((4, "history", "events"), []),
        ((4, "history", "events", 0, "actor_id"), PLAYER),
    ],
)
def test_false_green_is_rejected(path: tuple[object, ...], replacement) -> None:
    # Arrange
    rows = copy.deepcopy(proof_rows())
    leaf = rows
    for key in path[:-1]:
        leaf = leaf[key]
    leaf[path[-1]] = replacement

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess_uninterrupted(
            rows, origin=ORIGIN, endpoint=ENDPOINT,
            run_id=RUN, player_id=PLAYER, pet_id=PET,
        )


@pytest.mark.parametrize("current", [(18184, 5944), (17584, 5944)])
def test_fixture_rejects_no_motion_or_already_refreshed(current: tuple[int, int]) -> None:
    # Arrange
    origin = (18184, 5944)

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.source_boundary_fixture(origin, current)
