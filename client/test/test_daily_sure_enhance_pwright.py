"""Unit tests for the 每日必成 browser proof's assessment."""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("daily-sure-enhance-pwright.py")
sys.path.insert(0, str(PATH.parent))
SPEC = importlib.util.spec_from_file_location("daily_sure_enhance_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def evidence() -> dict:
    return {
        "first": {
            "before": {
                "item": "霜冥刃",
                "star": 6,
                "rate": "成功率：100%（每日必成）  ·  风险：不掉星",
                "hint": SUBJECT.SURE_BEFORE,
                "can_enhance": True,
                "numen": 16_000,
            },
            "after": {
                "star": 7,
                "rate": "成功率：50%  ·  风险：不掉星",
                "hint": SUBJECT.SURE_AFTER,
                "numen": 13_900,
            },
            "lines": ["每日必成：恭喜，强化成功！"],
        },
        "ordinary": [
            {"before": {"star": 3}, "after": {"star": 4}, "lines": ["强化成功！"]},
            {"before": {"star": 4}, "after": {"star": 4}, "lines": ["对不起，强化失败！"]},
        ],
    }


def test_complete_evidence_passes() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("path", "value", "failed"),
    [
        (("first", "before", "hint"), "", "the_tab_says_before_the_click_that_it_is_sure"),
        (("first", "after", "numen"), 0, "the_new_price_unblocks_a_player_short_of_the_old_one"),
        (("first", "after", "star"), 6, "the_first_of_the_day_succeeds"),
        (("first", "lines"), ["强化成功！"], "a_line_names_the_sure_success_afterwards"),
        (("first", "after", "hint"), "", "the_tab_says_afterwards_that_it_is_used"),
        (("ordinary", 0, "lines"), ["每日必成"], "later_ones_are_ordinary"),
        (("ordinary", 1, "after", "star"), 2, "a_failure_below_seven_keeps_the_star"),
        (("ordinary",), [], "a_failure_below_seven_keeps_the_star"),
    ],
)
def test_each_missing_behaviour_fails_its_check(path: tuple, value: object, failed: str) -> None:
    # Arrange
    proof = evidence()
    target = proof
    for step in path[:-1]:
        target = target[step]
    target[path[-1]] = value

    # Act
    with pytest.raises(AssertionError) as raised:
        SUBJECT.assess(proof)

    # Assert
    assert raised.value.args[0][failed] is False
