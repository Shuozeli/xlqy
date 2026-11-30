from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

SCRIPT = Path(__file__).with_name("character-pwright.py")
sys.path.insert(0, str(SCRIPT.parent))
SPEC = importlib.util.spec_from_file_location("character_pwright", SCRIPT)
MODULE = importlib.util.module_from_spec(SPEC)
assert SPEC and SPEC.loader
SPEC.loader.exec_module(MODULE)


def checkpoint(identifier: str, opened: str) -> dict:
    return {
        "id": identifier,
        "open": [opened],
        "character": {} if opened == "Character" else None,
        "life_skill": {} if opened == "LifeSkill" else None,
        "overflow": [],
    }


def valid_inputs() -> tuple[list[dict], list[dict], dict]:
    checkpoints = [
        checkpoint("01-character-from-hud", "Character"),
        checkpoint("02-life-replaces-character", "LifeSkill"),
        checkpoint("03-character-replaces-life", "Character"),
    ]
    actions = [
        {"driver": "pwright-cdp", "target": target}
        for target in (
            "hud.action.status",
            "hud.action.crafting",
            "hud.action.status",
        )
    ]
    gate = {
        "player_sprite": True,
        "actor_failures": 0,
        "map_ready": True,
        "map_texture_failures": 0,
    }
    return checkpoints, actions, gate


def test_assess_accepts_real_pointer_left_dock_replacement() -> None:
    # Arrange
    checkpoints, actions, gate = valid_inputs()

    # Act
    result = MODULE.assess(checkpoints, actions, gate)

    # Assert
    assert result["passed"] is True
    assert all(result["checks"].values())


def test_assess_rejects_two_left_dock_panels_open_together() -> None:
    # Arrange
    checkpoints, actions, gate = valid_inputs()
    checkpoints[1]["open"] = ["Character", "LifeSkill"]

    # Act
    result = MODULE.assess(checkpoints, actions, gate)

    # Assert
    assert result["passed"] is False
    assert result["checks"]["left_dock_never_contains_both_panels"] is False
