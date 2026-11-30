"""AAA false-green contracts for the Pwright main-story kill gate."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("main-story-kill-pwright.py")
SPEC = importlib.util.spec_from_file_location("main_story_kill_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


def passing_evidence() -> dict:
    gate = {"actor_sprites": {"failed": 0}, "failed_textures": 0}
    return {
        "initial": {"task": {"step_index": 0}},
        "combat": [
            {
                "strict_source_approach": True,
                "source_hit_box_approach": True,
                "accepted": True,
                "accepted_seq": 1,
                "killed_seq": 2,
                "drop_item": "粉红色花粉",
            },
            {
                "strict_source_approach": True,
                "source_hit_box_approach": True,
                "accepted": True,
                "accepted_seq": 3,
                "killed_seq": 4,
                "drop_item": "三叶圣食",
            },
        ],
        "drop_trials": {"粉红色花粉": 1, "三叶圣食": 1},
        "pickups": [{"before": 0, "after": 1}, {"before": 0, "after": 1}],
        "after_pollen_turn_in": {
            "task": {"step_index": 1},
            "items": {"粉红色花粉": 0},
        },
        "before_food_combat": {"task": {"step_index": 2}},
        "final": {
            "task": {"status": "已完成"},
            "next_task": {"status": "进行中", "step_index": 0},
            "items": {"三叶圣食": 0},
        },
        "dialogue_actions": [{"driver": "real-pointer"} for _ in range(3)],
        "npc_talks": [
            {
                "strict_source_range": True,
                "accepted": {"result": "accepted"},
                "opened": {"speaker": speaker},
            }
            for speaker in ("苦道人", "主角", "苦道人")
        ],
        "gates": [gate, gate],
    }


def test_assess_accepts_only_the_complete_source_story_slice() -> None:
    # Arrange
    evidence = passing_evidence()

    # Act
    checks = MODULE.assess(evidence)

    # Assert
    assert len(checks) == 12
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutate", "failed_check"),
    [
        (lambda value: value["combat"].pop(), "source_production_kills"),
        (
            lambda value: value["drop_trials"].update(三叶圣食=49),
            "source_drop_probabilities_observed",
        ),
        (
            lambda value: value["pickups"][0].update(after=0),
            "two_authoritative_pickups",
        ),
        (
            lambda value: value["final"]["next_task"].update(status="不存在"),
            "next_story_task_active",
        ),
        (
            lambda value: value["after_pollen_turn_in"]["task"].update(
                step_index=0
            ),
            "source_steps_advanced",
        ),
        (
            lambda value: value["gates"][0]["actor_sprites"].update(failed=1),
            "render_gates_healthy",
        ),
        (lambda value: value["npc_talks"].pop(), "three_authoritative_talks"),
    ],
)
def test_assess_rejects_each_material_false_green(mutate, failed_check: str) -> None:
    # Arrange
    evidence = copy.deepcopy(passing_evidence())
    mutate(evidence)

    # Act / Assert
    with pytest.raises(AssertionError) as failure:
        MODULE.assess(evidence)
    assert failure.value.args[0][failed_check] is False
