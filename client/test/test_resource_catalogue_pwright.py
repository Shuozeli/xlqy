"""AAA false-green contracts for the complete resource catalogue proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("resource-catalogue-pwright.py")
SPEC = importlib.util.spec_from_file_location("resource_catalogue_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def evidence() -> dict:
    rows = []
    actions = []
    for mode, count in SUBJECT.EXPECTED_COUNTS.items():
        contract = SUBJECT.MODE_CONTRACTS[mode]
        for index in range(count):
            reward = f"{mode}-reward-{index}"
            target = {
                "has_sprite": True,
                "rendered_as": "sprite",
                "frame_url": f"sprite/{mode}/{index}",
                "kind": "corpse" if mode == "peel" else "task",
                "interaction": "passive_attack" if mode == "peel" else contract["interaction"],
            }
            rows.append(
                {
                    "mode": mode,
                    "name": f"{mode}-{index}",
                    "target": target,
                    "asset_gate": {"failed": 0, "loading": 0, "not_loaded": 0},
                    "preparing": {
                        "skill_id": contract["skill"],
                        "actor_action": contract["action"],
                        "duration_ms": 5000,
                    },
                    "mid_fraction": 0.36,
                    "terminal_action": {
                        "result_code": 3,
                        "item_name": reward,
                        "quantity": 1,
                    },
                    "expected_rewards": [reward],
                    "inventory_before": {},
                    "inventory_after": {reward: 1},
                    "cast_after": None,
                    "player_after": {"action_phase": None},
                }
            )
            actions.append(
                {
                    "driver": "pwright-cdp",
                    "kind": "resource-pointer",
                    "mode": mode,
                    "index": index,
                }
            )
    return {"resources": rows, "actions": actions}


def test_assessment_accepts_all_86_resources() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "field"),
    [
        ("missing-row", "all_86_source_rows"),
        ("duplicate-name", "unique_source_names_per_mode"),
        ("sprite-failed", "all_original_sprites_loaded"),
        ("wrong-interaction", "typed_interactions_match"),
        ("wrong-action", "all_five_second_source_actions"),
        ("reward-mismatch", "all_terminal_results_and_rewards_reconcile"),
        ("pose-stuck", "all_actions_retire_cleanly"),
        ("no-mode-reward", "at_least_one_reward_per_mode"),
        ("internal-input", "real_pointer_for_every_row"),
    ],
)
def test_assessment_rejects_false_green(mutation: str, field: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    if mutation == "missing-row":
        proof["resources"].pop()
    elif mutation == "duplicate-name":
        proof["resources"][1]["name"] = proof["resources"][0]["name"]
    elif mutation == "sprite-failed":
        proof["resources"][0]["asset_gate"]["failed"] = 1
    elif mutation == "wrong-interaction":
        proof["resources"][0]["target"]["interaction"] = "gather"
    elif mutation == "wrong-action":
        proof["resources"][0]["preparing"]["duration_ms"] = 3000
    elif mutation == "reward-mismatch":
        proof["resources"][0]["inventory_after"] = {}
    elif mutation == "pose-stuck":
        proof["resources"][0]["player_after"]["action_phase"] = "resource-loop"
    elif mutation == "no-mode-reward":
        for row in proof["resources"]:
            if row["mode"] == "peel":
                row["terminal_action"] = {
                    "result_code": 4,
                    "item_name": "",
                    "quantity": 0,
                }
                row["inventory_after"] = row["inventory_before"]
    elif mutation == "internal-input":
        proof["actions"][0]["driver"] = "semantic-ui"

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(proof)
    assert error.value.args[0][field] is False
