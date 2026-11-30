"""AAA false-green contracts for resource movement interruption evidence."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("resource-interruption-pwright.py")
SPEC = importlib.util.spec_from_file_location("resource_interruption_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def evidence() -> dict:
    cases = []
    actions = []
    for mode in SUBJECT.MODES:
        reward = {"dig": "铁矿", "gather": "草药", "peel": "毛皮"}[mode["id"]]
        before = {reward: 1}
        after = {reward: 2}
        cases.append(
            {
                "mode": mode["id"],
                "expected_rewards": [reward],
                "interruption": {
                    "inventory_before": before,
                    "preparing": {
                        "cast": {
                            "skill_id": mode["skill"],
                            "actor_action": mode["action"],
                        }
                    },
                    "interrupted": {
                        "last_action": {
                            "result_code": 2,
                            "reason": "interrupted-by-movement",
                        }
                    },
                    "after_deadline": {
                        "cast": None,
                        "player": {"action_phase": None},
                        "inventory": before,
                    },
                },
                "completion": {
                    "preparing": {"duration_ms": 5000},
                    "mid_fraction": 0.36,
                    "last_action": {
                        "result_code": 3,
                        "item_name": reward,
                        "quantity": 1,
                    },
                    "inventory_before": before,
                    "inventory_after": after,
                    "cast_after": None,
                    "player_after": {"action_phase": None},
                },
            }
        )
        actions.extend(
            [
                {
                    "driver": "pwright-cdp",
                    "kind": "resource-pointer",
                    "mode": mode["id"],
                },
                {
                    "driver": "pwright-cdp",
                    "kind": "map-ground-pointer",
                    "mode": mode["id"],
                },
                {
                    "driver": "pwright-cdp",
                    "kind": "resource-pointer",
                    "mode": mode["id"],
                },
            ]
        )
    gates = [
        {
            "player": True,
            "map": True,
            "map_failed": 0,
            "actors": {"failed": 0},
            "unavailable": [],
        }
        for _ in range(6)
    ]
    return {"cases": cases, "actions": actions, "sprite_gates": gates}


def test_assessment_accepts_complete_resource_interruption_proof() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


def test_inventory_counts_reads_render_snapshot_inventory_shape() -> None:
    # Arrange
    snapshot = {
        "inventory": {
            "bag": [
                {"name": "铁矿石", "quantity": 1},
                {"name": "铁矿石", "quantity": 2},
            ]
        }
    }

    # Act
    counts = SUBJECT.inventory_counts(snapshot)

    # Assert
    assert counts == {"铁矿石": 3}


@pytest.mark.parametrize(
    ("mutation", "field"),
    [
        ("missing-mode", "all_three_resource_modes"),
        ("wrong-action", "source_actor_actions"),
        ("not-interrupted", "movement_interrupts_all_modes"),
        ("bar-stuck", "interruption_clears_pose_and_bar"),
        ("interrupt-reward", "interruption_awards_nothing"),
        ("wrong-duration", "completion_uses_five_second_source_bar"),
        ("reward-mismatch", "completion_reward_matches_backpack"),
        ("pose-stuck", "completion_clears_pose_and_bar"),
        ("internal-input", "real_pointer_only"),
        ("asset-failure", "assets_healthy"),
    ],
)
def test_assessment_rejects_false_green(mutation: str, field: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    if mutation == "missing-mode":
        proof["cases"].pop()
    elif mutation == "wrong-action":
        proof["cases"][0]["interruption"]["preparing"]["cast"]["actor_action"] = "采集"
    elif mutation == "not-interrupted":
        proof["cases"][0]["interruption"]["interrupted"]["last_action"]["reason"] = ""
    elif mutation == "bar-stuck":
        proof["cases"][0]["interruption"]["after_deadline"]["cast"] = {"fraction": 1}
    elif mutation == "interrupt-reward":
        proof["cases"][0]["interruption"]["after_deadline"]["inventory"] = {"铁矿": 2}
    elif mutation == "wrong-duration":
        proof["cases"][0]["completion"]["preparing"]["duration_ms"] = 3000
    elif mutation == "reward-mismatch":
        proof["cases"][0]["completion"]["inventory_after"] = {"铁矿": 1}
    elif mutation == "pose-stuck":
        proof["cases"][0]["completion"]["player_after"]["action_phase"] = "resource-loop"
    elif mutation == "internal-input":
        proof["actions"][0]["driver"] = "semantic-ui"
    elif mutation == "asset-failure":
        proof["sprite_gates"][0]["actors"]["failed"] = 1

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(proof)
    assert error.value.args[0][field] is False
