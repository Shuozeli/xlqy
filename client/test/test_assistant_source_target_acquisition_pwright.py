"""Offline false-green checks for the source target-acquisition browser proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-source-target-acquisition-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_source_target_acquisition", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()
PET = "entity/pet/SourceTester"
PLAYER = "entity/player/SourceTester"
OBSERVED_PLAYER_POINT = (10015, 11534)
NEAR_POINT = (10272, 11536)
FAR_POINT = (11040, 11504)


def row(
    ms: int,
    *,
    name: str = SUBJECT.PLAIN_NAME,
    point: tuple[int, int] | None = NEAR_POINT,
    player_point: tuple[int, int] = OBSERVED_PLAYER_POINT,
    predicted_point: tuple[int | float, int | float] | None = None,
    server_motion: dict | None = None,
    running: bool = False,
    target: str = "",
    events: list[dict] | None = None,
) -> dict:
    enemy = None
    if point is not None:
        enemy = {
            "id": SUBJECT.target_id(name),
            "name": name,
            "interaction": "passive_attack" if name == SUBJECT.PLAIN_NAME else "active_attack",
            "grade": "white" if name == SUBJECT.PLAIN_NAME else "purple",
            "state": "stand",
            "x": point[0],
            "y": point[1],
            "hp": 5000,
            "hp_max": 5000,
            "rendered_as": "sprite",
        }
    return {
        "ms": ms,
        "visible": True,
        "map_name": SUBJECT.MAP_NAME,
        "map_ready": True,
        "background_ready": True,
        "player_sprite": True,
        "player_point": list(player_point),
        "player_predicted": list(predicted_point or player_point),
        "player_moving": server_motion is not None,
        "player_server_motion": server_motion,
        "actors": {"loaded": 2, "loading": 0, "not_loaded": 0, "failed": 0},
        "actor_count": 2,
        "unrendered": [],
        "running": running,
        "phase": "searching",
        "assistant_target": target,
        "enemy": enemy,
        "pet": {"id": PET, "hp": 100, "rendered_as": "sprite"},
        "history": {"gap": False, "latest": ms // 1000, "events": events or []},
    }


def hit(name: str, *, actor: str = PET) -> dict:
    return {
        "seq": 1,
        "actor_id": actor,
        "target_id": SUBJECT.target_id(name),
        "kind_code": 1,
        "result_code": 3,
    }


def acquired(name: str = SUBJECT.PLAIN_NAME) -> list[dict]:
    identifier = SUBJECT.target_id(name)
    return [
        row(0, name=name),
        row(1200, name=name, running=True, target=identifier, events=[hit(name)]),
    ]


def rejected(name: str, *, point: tuple[int, int], introduced: bool) -> list[dict]:
    return [
        row(0, name=name, point=point if introduced else None),
        row(4200, name=name, point=point if introduced else None, running=True),
    ]


@pytest.mark.parametrize(
    ("player", "expected_near", "expected_far", "overshoot", "origin"),
    [
        ((10015, 11534), (10272, 11536), (11040, 11504), 1, 11432),
        ((18184, 5944), (18464, 5936), (19232, 6128), 24, 19624),
        ((8142, 7777), (8416, 7792), (9184, 7792), 18, 9576),
        ((8416, 7792), (8672, 7792), (9440, 7792), 0, 9832),
    ],
)
def test_source_templates_and_passable_introduction_boundary(
    player: tuple[int, int], expected_near: tuple[int, int],
    expected_far: tuple[int, int], overshoot: int, origin: int,
) -> None:
    # Arrange
    plain = SUBJECT.PLAIN_NAME
    purple = SUBJECT.PURPLE_NAME

    # Act
    templates = (SUBJECT.source_template(plain, 0), SUBJECT.source_template(purple, 3))
    geometry = SUBJECT.source_geometry(player)

    # Assert
    assert templates[0]["source_action"] == 1
    assert templates[1]["source_action"] == 2
    assert templates[0]["source_class"] == 0
    assert templates[1]["source_class"] == 3
    assert geometry["player"] == player
    assert geometry["near"] == expected_near
    assert geometry["far"] == expected_far
    assert geometry["far_x_distance"] >= 1024
    assert geometry["far_boundary_overshoot"] == overshoot
    assert geometry["near_and_far_source_lines_clear"] is True
    assert geometry["near_and_far_ray_boxes_disjoint_from_all_city_traps"] is True
    assert geometry["far_cell_centre"] is True
    assert geometry["far_cell_collision"] == 0
    assert geometry["far_showcase_origin_x"] == origin
    assert geometry["far_first_candidate_x"] == expected_far[0]


def test_city_actor_is_acquired_and_pet_hits_authoritatively() -> None:
    # Arrange
    rows = acquired()
    rows[1]["player_point"] = [10123.400390625, 11535.25]

    # Act
    result = SUBJECT.assess_acquisition(
        rows, name=SUBJECT.PLAIN_NAME, point=NEAR_POINT,
        pet_id=PET, player_id=PLAYER, player_point=OBSERVED_PLAYER_POINT,
        start_stopped=True,
    )

    # Assert
    assert result["pet_hit_sequence"] == 1
    assert result["player_start"] == OBSERVED_PLAYER_POINT
    assert result["player_end"] == (10123.400390625, 11535.25)


def test_source_protocol_coordinate_rounds_fractional_motion_like_client() -> None:
    # Arrange
    authoritative_sample = (18389.400390625, 5936.5)

    # Act
    point = SUBJECT.source_protocol_point(authoritative_sample)

    # Assert
    assert point == (18389, 5937)
    assert SUBJECT.source_protocol_point((65535.9, -0.3)) == (65535, 0)


def test_unintroduced_actor_is_rejected_without_target_action() -> None:
    # Arrange
    rows = rejected(SUBJECT.PLAIN_NAME, point=FAR_POINT, introduced=False)
    rows[1]["player_point"] = [10016.4, 11534]

    # Act
    result = SUBJECT.assess_rejection(
        rows, name=SUBJECT.PLAIN_NAME, point=FAR_POINT, introduced=False,
        player_point=OBSERVED_PLAYER_POINT, minimum_ms=3500,
    )

    # Assert
    assert result["target_actions"] == 0
    assert result["elapsed_ms"] >= 3500
    assert result["initial_x_separation"] >= SUBJECT.SOURCE_VIEW_WIDTH
    assert result["source_view_outside_samples"] == len(rows)


def test_raw_purple_actor_is_rejected_with_master_off() -> None:
    # Arrange
    rows = rejected(SUBJECT.PURPLE_NAME, point=NEAR_POINT, introduced=True)

    # Act
    result = SUBJECT.assess_rejection(
        rows, name=SUBJECT.PURPLE_NAME, point=NEAR_POINT, introduced=True,
        player_point=OBSERVED_PLAYER_POINT, minimum_ms=3500,
    )

    # Assert
    assert result["target_actions"] == 0


def test_far_actor_absence_survives_motion_without_stale_confirmed_claim() -> None:
    # Arrange
    rows = rejected(SUBJECT.PLAIN_NAME, point=FAR_POINT, introduced=False)
    rows[1]["player_server_motion"] = {"source": "assistant", "movement_id": 1}
    rows[1]["player_predicted"] = [11000.25, 11504]

    # Act
    result = SUBJECT.assess_rejection(
        rows, name=SUBJECT.PLAIN_NAME, point=FAR_POINT, introduced=False,
        player_point=OBSERVED_PLAYER_POINT, minimum_ms=3500,
    )

    # Assert
    assert result["target_actions"] == 0
    assert result["server_motion_samples"] == 1
    assert result["source_view_outside_samples"] == 1


def test_unintroduced_fixture_must_start_outside_source_view() -> None:
    # Arrange
    rows = rejected(SUBJECT.PLAIN_NAME, point=NEAR_POINT, introduced=False)

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess_rejection(
            rows, name=SUBJECT.PLAIN_NAME, point=NEAR_POINT, introduced=False,
            player_point=OBSERVED_PLAYER_POINT, minimum_ms=3500,
        )


def test_visible_raw_class_rejection_cannot_hide_motion_out_of_range() -> None:
    # Arrange
    rows = rejected(SUBJECT.PURPLE_NAME, point=NEAR_POINT, introduced=True)
    rows[1]["player_server_motion"] = {"source": "assistant", "movement_id": 1}
    rows[1]["player_predicted"] = [13000.25, 11504]

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess_rejection(
            rows, name=SUBJECT.PURPLE_NAME, point=NEAR_POINT, introduced=True,
            player_point=OBSERVED_PLAYER_POINT, minimum_ms=3500,
        )


@pytest.mark.parametrize(
    ("path", "replacement"),
    [
        ((0, "visible"), False),
        ((0, "map_name"), "试炼幻境"),
        ((0, "map_ready"), False),
        ((0, "background_ready"), False),
        ((0, "player_sprite"), False),
        ((0, "player_point"), [1, 2]),
        ((1, "player_point"), [1, 2]),
        ((1, "player_point"), [float("nan"), 11534]),
        ((1, "player_point"), [float("inf"), 11534]),
        ((1, "player_point"), [True, 11534]),
        ((0, "actors", "failed"), 1),
        ((0, "actors", "loaded"), 1),
        ((0, "actors", "loading"), 1),
        ((0, "unrendered"), ["entity/npc/broken"]),
        ((0, "enemy", "rendered_as"), "dot"),
        ((0, "pet", "rendered_as"), "dot"),
        ((0, "history", "gap"), True),
        ((1, "assistant_target"), ""),
        ((1, "enemy", "x"), 1),
        ((1, "history", "events"), []),
        ((1, "history", "events", 0, "actor_id"), PLAYER),
    ],
)
def test_acquisition_false_green_is_rejected(path: tuple[object, ...], replacement) -> None:
    # Arrange
    rows = copy.deepcopy(acquired())
    leaf = rows
    for key in path[:-1]:
        leaf = leaf[key]
    leaf[path[-1]] = replacement

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess_acquisition(
            rows, name=SUBJECT.PLAIN_NAME, point=NEAR_POINT,
            pet_id=PET, player_id=PLAYER, player_point=OBSERVED_PLAYER_POINT,
            start_stopped=True,
        )


@pytest.mark.parametrize(
    ("name", "point", "introduced", "path", "replacement"),
    [
        (SUBJECT.PLAIN_NAME, FAR_POINT, False, (1, "assistant_target"), SUBJECT.target_id(SUBJECT.PLAIN_NAME)),
        (SUBJECT.PLAIN_NAME, FAR_POINT, False, (1, "history", "events"), [hit(SUBJECT.PLAIN_NAME)]),
        (SUBJECT.PLAIN_NAME, FAR_POINT, False, (1, "enemy"), {"id": SUBJECT.target_id(SUBJECT.PLAIN_NAME)}),
        (SUBJECT.PLAIN_NAME, FAR_POINT, False, (1, "ms"), 2000),
        (SUBJECT.PURPLE_NAME, NEAR_POINT, True, (1, "assistant_target"), SUBJECT.target_id(SUBJECT.PURPLE_NAME)),
        (SUBJECT.PURPLE_NAME, NEAR_POINT, True, (1, "history", "events"), [hit(SUBJECT.PURPLE_NAME)]),
        (SUBJECT.PURPLE_NAME, NEAR_POINT, True, (1, "enemy", "grade"), "white"),
        (SUBJECT.PURPLE_NAME, NEAR_POINT, True, (1, "enemy", "x"), 1),
        (SUBJECT.PURPLE_NAME, NEAR_POINT, True, (1, "player_point"), [13000, 11504]),
    ],
)
def test_rejection_false_green_is_rejected(
    name: str, point: tuple[int, int], introduced: bool,
    path: tuple[object, ...], replacement,
) -> None:
    # Arrange
    rows = copy.deepcopy(rejected(name, point=point, introduced=introduced))
    leaf = rows
    for key in path[:-1]:
        leaf = leaf[key]
    leaf[path[-1]] = replacement

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess_rejection(
            rows, name=name, point=point, introduced=introduced,
            player_point=OBSERVED_PLAYER_POINT, minimum_ms=3500,
        )
