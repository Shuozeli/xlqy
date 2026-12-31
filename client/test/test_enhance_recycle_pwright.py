"""Unit tests for the enhance/recycle browser proof's assessment."""

from __future__ import annotations

import copy
import importlib.util
import sys
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("enhance-recycle-pwright.py")
sys.path.insert(0, str(PATH.parent))
SPEC = importlib.util.spec_from_file_location("enhance_recycle_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def evidence() -> dict:
    return {
        "ouyezi": {"workshop": True, "box": "虎影刀", "dialogue_after": None},
        "open": {"gems_before": 60, "gems_after": 60, "star": 0},
        "cursor_workshop": {"visible": True},
        "cursor_recycle": {"visible": True},
        "cast_rows": [],
        "auto_to_one": {
            "summary": "自动强化结束（达到目标）：共强化1次，成功1次，消耗强化宝石1颗，金鳞刀 +0 → +1",
            "final_star": 1,
            "gems": 59,
            "samples": 12,
            "cast_samples": 0,
        },
        "stop": {
            "summary": "自动强化结束（手动停止）：共强化0次，成功0次，消耗强化宝石0颗，金鳞刀 +1 → +1",
            "gems": 59,
            "gems_two_seconds_later": 59,
            "running_after_stop": False,
            "cast_samples": 0,
        },
        "pet": {
            "star_before": 0,
            "star_after": 1,
            "gems_before": 59,
            "gems_after": 58,
            "in_bag_after_close": 0,
        },
        "workshop_after_esc": False,
        "decompose": {
            "plain_blades_before": 1,
            "plain_blades_after": 0,
            "enhanced_blades_after": 1,
            "materials_before": {"兔毛": 0, "孔雀石": 0},
            "materials_after": {"兔毛": 1, "孔雀石": 0},
        },
        "auto_recycle": {
            "lines": ["自动回收：已分解 1 件装备，获得材料：兔毛×1"],
            "plain_blades_after": 0,
            "materials_before": {"兔毛": 1, "孔雀石": 0},
            "materials_after": {"兔毛": 2, "孔雀石": 0},
        },
        "workshop_run": {
            "gems_at_start": 58,
            "running_before_close": True,
            "gems_after_close": 55,
            "gems_later": 55,
            "gems_after_reopening": 55,
        },
    }


def test_complete_evidence_passes() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "failed"),
    [
        ("cursor-hidden", "a_cursor_is_visible_over_the_workshop_and_recycle"),
        ("still-a-menu", "one_click_opens_the_workshop"),
        ("cast-bar", "no_enhance_cast_bar"),
        ("stopped-short", "auto_enhance_ends_itself_at_plus_one"),
        ("still-running", "stop_ends_the_run"),
        ("window-left-open", "esc_closes_the_workshop"),
        ("blade-kept", "one_click_decompose_takes_the_plain_fan_qi"),
        ("no-auto-line", "auto_recycle_decomposes_picked_up_equipment"),
        ("run-goes-on", "closing_the_workshop_ends_its_run"),
    ],
)
def test_each_missing_behaviour_fails_its_check(mutation: str, failed: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    if mutation == "cursor-hidden":
        proof["cursor_recycle"]["visible"] = False
    elif mutation == "still-a-menu":
        proof["ouyezi"]["workshop"] = False
    elif mutation == "cast-bar":
        proof["auto_to_one"]["cast_samples"] = 3
    elif mutation == "stopped-short":
        proof["auto_to_one"]["final_star"] = 0
    elif mutation == "still-running":
        proof["stop"]["running_after_stop"] = True
    elif mutation == "window-left-open":
        proof["workshop_after_esc"] = True
    elif mutation == "blade-kept":
        proof["decompose"]["plain_blades_after"] = 1
    elif mutation == "no-auto-line":
        proof["auto_recycle"]["lines"] = []
    elif mutation == "run-goes-on":
        proof["workshop_run"]["gems_later"] = 52

    # Act
    with pytest.raises(AssertionError) as raised:
        SUBJECT.assess(proof)

    # Assert
    assert raised.value.args[0][failed] is False


@pytest.mark.parametrize("script", ["equipment-inlay-pwright.py", "ui-scale-pwright.py"])
def test_other_proofs_only_use_helpers_this_module_defines(script: str) -> None:
    # Arrange: the inlay and UI-scale proofs load this module as `ER`.
    import re

    source = PATH.with_name(script).read_text(encoding="utf-8")

    # Act
    missing = sorted(
        {name for name in re.findall(r"\bER\.([A-Za-z_]\w*)", source) if not hasattr(SUBJECT, name)}
    )

    # Assert
    assert missing == [], f"{script} calls helpers this module no longer has: {missing}"
