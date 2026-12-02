"""Unit tests for the 宝石镶嵌 close proof's assessment."""

from __future__ import annotations

import copy
import importlib.util
import sys
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("equipment-inlay-pwright.py")
sys.path.insert(0, str(PATH.parent))
SPEC = importlib.util.spec_from_file_location("equipment_inlay_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def closed(control: str, before: list[str], after: list[str]) -> dict:
    return {"control": control, "windows_before": before, "windows_after": after}


def evidence() -> dict:
    both = ["Inventory", "LifeSkill"]
    return {
        "paths": {
            "cursor": {"visible": True},
            "title_close": closed("inlay.title-close", both, both),
            "after_inlay": {**closed("inlay.title-close", both, both), "gems_before": 20, "gems_after": 19},
            "close_button": closed("inlay.close", both, both),
            "gem_short": {"fire_attack": "disabled", "life": "typed_ui_event"},
            "life_skill_x": closed("window.LifeSkill.close", both, ["Inventory"]),
            "life_skill_toggle": closed("hud.action.crafting", both, ["Inventory"]),
            "escape": {"windows_after": []},
            "reconnect": {
                "lost_seen": True,
                "open_after_reconnect": True,
                "life_after_reconnect": "typed_ui_event",
            },
            "refusal": {"rows": {"inlay.row.1": "disabled"}, **closed("inlay.close", both, both)},
        }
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
        ("cursor-hidden", "a_cursor_is_visible_over_the_panel"),
        ("no-bag", "header_x_closes_over_the_bag"),
        ("no-inlay", "x_closes_after_an_inlay"),
        ("fire-enabled", "gem_short_row_is_disabled"),
        ("life-skill-left-open", "closing_life_skill_closes_the_panel"),
        ("escape-left-open", "escape_closes_the_panel"),
        ("stuck-after-reconnect", "reconnect_keeps_the_panel_usable_and_closable"),
        ("refusal-enabled", "refusal_disables_every_row_and_closes"),
    ],
)
def test_each_missing_behaviour_fails_its_check(mutation: str, failed: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    paths = proof["paths"]
    if mutation == "cursor-hidden":
        paths["cursor"]["visible"] = False
    elif mutation == "no-bag":
        paths["title_close"]["windows_before"] = ["LifeSkill"]
    elif mutation == "no-inlay":
        paths["after_inlay"]["gems_after"] = 20
    elif mutation == "fire-enabled":
        paths["gem_short"]["fire_attack"] = "typed_ui_event"
    elif mutation == "life-skill-left-open":
        paths["life_skill_toggle"]["windows_after"] = ["Inventory", "LifeSkill"]
    elif mutation == "escape-left-open":
        paths["escape"]["windows_after"] = ["LifeSkill"]
    elif mutation == "stuck-after-reconnect":
        paths["reconnect"]["life_after_reconnect"] = "disabled"
    elif mutation == "refusal-enabled":
        paths["refusal"]["rows"]["inlay.row.1"] = "typed_ui_event"

    # Act
    with pytest.raises(AssertionError) as raised:
        SUBJECT.assess(proof)

    # Assert
    assert raised.value.args[0][failed] is False
