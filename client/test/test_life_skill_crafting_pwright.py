"""AAA false-green contracts for the Combined crafting Pwright proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("life-skill-crafting-pwright.py")
SPEC = importlib.util.spec_from_file_location("life_skill_crafting_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def checkpoint(identifier: str, *, remaining: int | None = None) -> dict:
    phase = None
    result = None
    if remaining is not None:
        phase = "completed" if remaining == 0 else "pending"
        result = {"remaining": remaining, "output": "止血散"}
    return {
        "id": identifier,
        "life_skill": {
            "phase": phase,
            "result": result,
            "selected_operation": 7,
            "slots": [None, None, None],
        },
        "inventory": {"bag": [], "cursor": None},
        "ui": {"open": ["Inventory", "LifeSkill"]},
        "modal": [],
        "overflow": [],
    }


def evidence() -> dict:
    rows = [
        checkpoint("00-material-hover"),
        checkpoint("01-quantity-modal"),
        checkpoint("01-quantity-cancelled"),
        checkpoint("02-pending-three", remaining=3),
        checkpoint("02-pending-input-locked", remaining=3),
        checkpoint("03-first-complete", remaining=2),
        checkpoint("04-second-complete", remaining=1),
        checkpoint("05-batch-complete", remaining=0),
        checkpoint("06-cursor-to-bag", remaining=0),
        # 8ec6b0b56: 销毁 confirms through KmMessageBox, then removes the item.
        checkpoint("07-destroy-confirm", remaining=0),
        checkpoint("08-destroyed", remaining=0),
    ]
    next(row for row in rows if row["id"] == "07-destroy-confirm")["modal"] = [
        {"id": "modal", "hit_rect": {"x": 24000, "y": 18000, "width": 31700, "height": 15700}},
        {"id": "modal.prompt"},
        {"id": "modal.confirm"},
        {"id": "modal.cancel"},
    ]
    next(row for row in rows if row["id"] == "01-quantity-modal")["modal"] = [
        {"id": "modal.input"},
        {"id": "modal.confirm"},
        {"id": "modal.cancel"},
    ]
    next(row for row in rows if row["id"] == "06-cursor-to-bag")["inventory"] = {
        "bag": [{"name": "止血散", "quantity": 3}],
        "cursor": None,
    }
    targets = [
        "hud.action.inventory",
        "inventory.bag.0",
        "hud.action.crafting",
        "life-skill.slot.0",
        "life-skill.slot.0",
        "life-skill.operation.7",
        "life-skill.recipe.0",
        "life-skill.execute",
        "modal.input",
        "modal.cancel",
        "life-skill.execute",
        "modal.input",
        "modal.confirm",
        "window.LifeSkill.close",
        "life-skill.operation.0",
        "inventory.bag.10",
    ]
    actions = [
        {
            "driver": "pwright-cdp",
            "kind": "semantic-pointer",
            "target": target,
            "action": "hover" if index == 4 else "click",
        }
        for index, target in enumerate(targets)
    ]
    actions.extend(
        {
            "driver": "pwright-cdp",
            "kind": "keyboard",
            "target": "modal.input",
            "typed": "3",
        }
        for _ in range(2)
    )
    return {
        "checkpoints": rows,
        "actions": actions,
        "hover_observations": [
            {
                "target": "life-skill.slot.0",
                "lines": ["止血草", "数量 6", "生活材料"],
            }
        ],
        "sprite_gates": [
            {
                "player": True,
                "map": True,
                "map_failed": 0,
                "actors": {"failed": 0},
                "unavailable": [],
            }
        ],
    }


def test_assessment_accepts_complete_crafting_proof() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "field"),
    [
        ("wrong-source-path", "material_moved_through_original_controls"),
        ("missing-hover-quantity", "material_hover_attributes"),
        ("missing-modal", "source_quantity_modal"),
        ("cancel-started", "cancel_starts_no_craft"),
        ("no-batch", "batch_requested"),
        ("unlocked", "pending_input_is_locked"),
        ("skipped-timer", "three_authoritative_timer_phases"),
        ("material-left", "materials_consumed"),
        ("cursor-not-moved", "completed_cursor_output_moved_to_bag"),
        ("internal-input", "real_pointer_and_keyboard_only"),
        ("asset-failure", "assets_and_layout_healthy"),
        ("destroy-input-box", "destroy_uses_message_box"),
        ("destroy-left-item", "destroy_removes_the_item"),
    ],
)
def test_assessment_rejects_false_green(mutation: str, field: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    by_id = {row["id"]: row for row in proof["checkpoints"]}
    if mutation == "wrong-source-path":
        proof["actions"][0]["target"] = "debug.inventory"
    elif mutation == "missing-hover-quantity":
        proof["hover_observations"][0]["lines"].remove("数量 6")
    elif mutation == "missing-modal":
        by_id["01-quantity-modal"]["modal"] = []
    elif mutation == "cancel-started":
        by_id["01-quantity-cancelled"]["life_skill"]["phase"] = "pending"
    elif mutation == "no-batch":
        by_id["02-pending-three"]["life_skill"]["result"]["remaining"] = 2
    elif mutation == "unlocked":
        by_id["02-pending-input-locked"]["ui"]["open"] = ["Inventory"]
    elif mutation == "skipped-timer":
        by_id["04-second-complete"]["life_skill"]["result"]["remaining"] = 0
    elif mutation == "material-left":
        by_id["06-cursor-to-bag"]["life_skill"]["slots"][0] = {"name": "止血草"}
    elif mutation == "cursor-not-moved":
        by_id["06-cursor-to-bag"]["inventory"]["cursor"] = {"name": "止血散"}
    elif mutation == "internal-input":
        proof["actions"][0]["driver"] = "semantic-ui"
    elif mutation == "asset-failure":
        proof["sprite_gates"][0]["actors"]["failed"] = 1
    elif mutation == "destroy-input-box":
        by_id["07-destroy-confirm"]["modal"].append({"id": "modal.input"})
    elif mutation == "destroy-left-item":
        by_id["08-destroyed"]["inventory"]["bag"] = [{"name": "止血散", "quantity": 1}]

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(proof)
    assert error.value.args[0][field] is False
