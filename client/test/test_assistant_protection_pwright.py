"""False-green regressions for the Assistant protection browser proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-protection-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_protection_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def state(phase: str, *, moving: bool, action: str = "站立") -> dict:
    return {
        "assistant": {"phase": phase},
        "player": {"moving": moving, "action": action},
        "actors": {"failed": 0},
    }


def transport() -> dict:
    return {
        "gap": False,
        "events": [{"event": "motion_plan", "id": SUBJECT.PLAYER, "seq": 1}],
    }


def evidence() -> dict:
    return {
        "escape": {
            "danger": {"monster_grade": "purple"},
            "entry": state("escaping", moving=False),
            "roaming": state("escaping", moving=True, action="跑步"),
            "transport": transport(),
            "recovery_callbacks": 4,
            "recovered": state("searching", moving=False),
        },
        "meditation": {
            "roaming": state("meditating", moving=True, action="跑步"),
            "transport": transport(),
            "seated": state("meditating", moving=False, action="打坐"),
        },
    }


def test_complete_source_protection_sequence_passes() -> None:
    # Arrange
    value = evidence()
    # Act
    checks = SUBJECT.assess(value)
    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("path", "replacement"),
    [
        (("escape", "danger", "monster_grade"), "blue"),
        (("escape", "entry", "player", "moving"), True),
        (("escape", "roaming", "player", "moving"), False),
        (("escape", "recovery_callbacks"), 5),
        (("meditation", "roaming", "player", "moving"), False),
        (("meditation", "seated", "player", "action"), "站立"),
        (("escape", "transport", "gap"), True),
        (("meditation", "seated", "actors", "failed"), 1),
    ],
)
def test_each_false_green_family_is_rejected(path: tuple[str, ...], replacement) -> None:
    # Arrange
    value = copy.deepcopy(evidence())
    target = value
    for key in path[:-1]:
        target = target[key]
    target[path[-1]] = replacement
    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assess(value)
