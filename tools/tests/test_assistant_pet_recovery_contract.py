import importlib.util
import sys
from copy import deepcopy
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CLIENT_TEST = ROOT / "client/test"
sys.path.insert(0, str(CLIENT_TEST))
spec = importlib.util.spec_from_file_location(
    "assistant_pet_recovery_pwright",
    CLIENT_TEST / "assistant-pet-recovery-pwright.py",
)
assert spec is not None and spec.loader is not None
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
assess_recovery = module.assess_recovery


def row(phase: str, action: str, hp: int, *, moving: bool = False) -> dict:
    return {
        "visible": True,
        "map_ready": True,
        "player_sprite": True,
        "actor_failures": 0,
        "player_moving": moving,
        "phase": phase,
        "player_action": action,
        "player_frame_url": (
            "host/player/taoist-female?d=0&f=0&a=打坐"
            if action == "打坐"
            else "host/player/taoist-female?d=0&f=0"
        ),
        "inventory_pet_life": hp,
        "pet": {"hp": hp, "hp_max": 100, "rendered_as": "sprite"},
    }


def valid_rows() -> list[dict]:
    return [
        row("idle", "站立", 94),
        row("meditating", "打坐", 94),
        row("meditating", "打坐", 100),
        row("searching", "打坐", 100),
    ]


def test_pet_recovery_accepts_one_visible_source_tick():
    # Arrange
    rows = valid_rows()

    # Act
    result = assess_recovery(rows, initial_pet_hp=94, pet_max=100)

    # Assert
    assert result["passed"] is True
    assert result["expected_pet_hp_after_tick"] == 100


def test_pet_recovery_rejects_movement_during_the_act():
    # Arrange
    rows = valid_rows()
    rows[1]["player_moving"] = True

    # Act
    result = assess_recovery(rows, initial_pet_hp=94, pet_max=100)

    # Assert
    assert result["passed"] is False
    assert "player-moved-during-recovery" in result["errors"]


def test_pet_recovery_rejects_equipped_item_projection_drift():
    # Arrange
    rows = valid_rows()
    rows[2]["inventory_pet_life"] = 99

    # Act
    result = assess_recovery(rows, initial_pet_hp=94, pet_max=100)

    # Assert
    assert result["passed"] is False
    assert "rendered-pet-and-equipped-item-life-diverged" in result["errors"]


def test_pet_recovery_rejects_a_non_source_sit_frame():
    # Arrange
    rows = valid_rows()
    for sample in rows:
        sample["player_frame_url"] = "host/player/taoist-female?d=0&f=0"

    # Act
    result = assess_recovery(rows, initial_pet_hp=94, pet_max=100)

    # Assert
    assert result["passed"] is False
    assert "meditation-did-not-use-source-player-frame" in result["errors"]


def test_pet_recovery_rejects_wrong_timer_amount():
    # Arrange
    rows = valid_rows()
    for sample in rows[2:]:
        sample["pet"]["hp"] = 99
        sample["inventory_pet_life"] = 99

    # Act
    result = assess_recovery(rows, initial_pet_hp=94, pet_max=100)

    # Assert
    assert result["passed"] is False
    assert "pet-recovery-amount-does-not-match-source-timer" in result["errors"]
    assert "pet-did-not-reach-full-life" in result["errors"]


def test_pet_recovery_rejects_missing_exit_from_meditation():
    # Arrange
    rows = deepcopy(valid_rows())
    rows[-1]["phase"] = "meditating"

    # Act
    result = assess_recovery(rows, initial_pet_hp=94, pet_max=100)

    # Assert
    assert result["passed"] is False
    assert "assistant-did-not-leave-meditation-state" in result["errors"]
