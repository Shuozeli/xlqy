"""False-green regressions for the Assistant city-roaming browser proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-roaming-city-pwright.py")
    spec = importlib.util.spec_from_file_location(
        "assistant_roaming_city_pwright", path
    )
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def state(*, moving: bool, position: tuple[int, int], destination=None) -> dict:
    return {
        "map": {"name": SUBJECT.MAP_NAME},
        "player": {
            "confirmed": list(position),
            "moving": moving,
            "route_destination": destination,
        },
        "actors": {"failed": 0},
    }


def evidence() -> dict:
    event = {
        "event": "motion_plan",
        "id": SUBJECT.PLAYER,
        "endpoint": list(SUBJECT.NON_CITY_ENDPOINT),
    }
    return {
        "expected": {"city_contains": True, "non_city_contains": False},
        "initial": state(moving=False, position=SUBJECT.ORIGIN),
        "city_rejected": state(moving=False, position=SUBJECT.ORIGIN),
        "transport_after_city": {"gap": False, "events": []},
        "non_city_running": state(
            moving=True,
            position=SUBJECT.ORIGIN,
            destination=None,
        ),
        "transport_after_non_city": {"gap": False, "events": [event]},
    }


def test_complete_source_city_roaming_sequence_passes() -> None:
    # Arrange
    value = evidence()
    # Act
    checks = SUBJECT.assess(value)
    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("path", "replacement"),
    [
        (("initial", "map", "name"), "试炼幻境"),
        (("expected", "city_contains"), False),
        (("city_rejected", "player", "moving"), True),
        (
            ("transport_after_city", "events"),
            [{"event": "motion_plan", "id": SUBJECT.PLAYER}],
        ),
        (("non_city_running", "player", "moving"), False),
        (("transport_after_non_city", "events", 0, "endpoint"), [1, 2]),
        (("transport_after_non_city", "gap"), True),
        (("non_city_running", "actors", "failed"), 1),
    ],
)
def test_each_false_green_family_is_rejected(
    path: tuple[object, ...], replacement
) -> None:
    # Arrange
    value = copy.deepcopy(evidence())
    target = value
    for key in path[:-1]:
        target = target[key]
    target[path[-1]] = replacement
    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess(value)
