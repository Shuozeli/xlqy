"""AAA false-green contracts for the 144-case resource actor matrix."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("resource-actor-direction-pwright.py")
SPEC = importlib.util.spec_from_file_location("resource_actor_direction_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def evidence() -> dict:
    rows = []
    actions = []
    fixture_resets = []
    for variant, _, character in SUBJECT.VARIANTS:
        for mode, contract in SUBJECT.MODES.items():
            for direction, _, dx, dy in SUBJECT.DIRECTIONS:
                reward = f"{variant}-{mode}-{direction}"
                rows.append(
                    {
                        "variant": variant,
                        "character": character,
                        "mode": mode,
                        "direction": direction,
                        "expected_vector": [dx, dy],
                        "target": {
                            "screen_x": dx,
                            "screen_y": dy,
                            "has_sprite": True,
                            "rendered_as": "sprite",
                        },
                        "preparing": {
                            "skill_id": contract["skill"],
                            "actor_action": contract["action"],
                            "duration_ms": 5000,
                        },
                        "mid_fraction": 0.32,
                        "action_frame": 2,
                        "actor_asset": f"player/{variant}",
                        "player_direction": direction,
                        "frame_direction": direction,
                        "player_sprite_drawn": True,
                        "asset_gate": {"failed": 0, "loading": 0, "not_loaded": 0},
                        "terminal_action": {
                            "result_code": 3,
                            "item_name": reward,
                            "quantity": 1,
                        },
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
                        "variant": variant,
                        "mode": mode,
                        "direction": direction,
                    }
                )
                fixture_resets.append(
                    {
                        "variant": variant,
                        "mode": mode,
                        "direction": direction,
                        "confirmed_absent": True,
                    }
                )
    return {
        "observations": rows,
        "actions": actions,
        "fixture_resets": fixture_resets,
    }


def test_assessment_accepts_complete_actor_direction_matrix() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "field"),
    [
        ("missing-combination", "all_144_combinations"),
        ("duplicate-combination", "six_actors_three_modes_eight_directions"),
        ("wrong-vector", "target_vectors_match_source_directions"),
        ("wrong-direction", "player_direction_and_frame_url_match"),
        ("wrong-action", "source_actions_and_read_bars"),
        ("asset-failure", "all_actor_and_target_assets_loaded"),
        ("reward-mismatch", "all_rewards_reconcile"),
        ("pose-stuck", "all_actions_retire_cleanly"),
        ("actor-collapsed", "distinct_actor_assets"),
        ("internal-input", "real_pointer_for_every_combination"),
        ("missing-reset", "isolated_fixture_for_every_combination"),
    ],
)
def test_assessment_rejects_false_green(mutation: str, field: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    if mutation == "missing-combination":
        proof["observations"].pop()
    elif mutation == "duplicate-combination":
        proof["observations"][-1]["direction"] = 6
    elif mutation == "wrong-vector":
        proof["observations"][0]["target"]["screen_y"] = 0
    elif mutation == "wrong-direction":
        proof["observations"][0]["frame_direction"] = 7
    elif mutation == "wrong-action":
        proof["observations"][0]["preparing"]["duration_ms"] = 3000
    elif mutation == "asset-failure":
        proof["observations"][0]["asset_gate"]["failed"] = 1
    elif mutation == "reward-mismatch":
        proof["observations"][0]["inventory_after"] = {}
    elif mutation == "pose-stuck":
        proof["observations"][0]["player_after"]["action_phase"] = "resource-loop"
    elif mutation == "actor-collapsed":
        for row in proof["observations"]:
            row["actor_asset"] = "player/same"
    elif mutation == "internal-input":
        proof["actions"][0]["driver"] = "semantic-ui"
    elif mutation == "missing-reset":
        proof["fixture_resets"].pop()

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(proof)
    assert error.value.args[0][field] is False
