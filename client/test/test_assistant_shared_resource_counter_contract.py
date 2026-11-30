"""AAA for source-specific dig/peel browser evidence, without Chrome."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


def sidecar(filename: str):
    path = Path(__file__).with_name(filename)
    spec = importlib.util.spec_from_file_location(filename.replace("-", "_"), path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CONTRACT = sidecar("assistant-shared-resource-counter-contract.py")
GATHER_TEST = sidecar("test_assistant_shared_counter_e2e_contract.py")
RUNNER = sidecar("assistant-shared-resource-counter-pwright.py")


def test_peel_fallback_samples_world_and_assistant_boundary_at_20ms() -> None:
    # Arrange
    skin = CONTRACT.CASES["skin"]
    mine = CONTRACT.CASES["mine"]

    # Act
    before_navigation = RUNNER.stage_step_ms(skin, "fallback", False, 10.9, None)
    early = RUNNER.stage_step_ms(skin, "fallback", True, 11.79, 11.0)
    boundary = RUNNER.stage_step_ms(skin, "fallback", True, 11.8, 11.0)
    mine_fallback = RUNNER.stage_step_ms(mine, "fallback", True, 11.8, 11.0)
    combat = RUNNER.stage_step_ms(skin, "combat", True, 11.8, 11.0)

    # Assert
    assert (before_navigation, early, boundary, mine_fallback, combat) == (
        1000, 100, 20, 100, 500
    )


def report_for(kind: str) -> dict:
    """Arrange a minimal complete source event trace for one resource kind."""
    case = CONTRACT.CASES[kind]
    report = copy.deepcopy(GATHER_TEST.passed_report())
    resource = case["id"]
    enemy = CONTRACT.ENEMY_ID
    report["case"] = kind
    report["fixture_both_actors_preserved"] = True
    if kind == "skin":
        report["pre_run_cooldown_warmup_ms"] = 1000
    report["resource_point"] = report.pop("herb_point")
    report["config"]["enabled_activities"] = [kind, "combat"]
    report["config"]["filters"] = {
        kind: [case["name"]] if kind == "mine" else [],
        "combat": [CONTRACT.ENEMY_NAME],
    }

    def row(target: str, millis: int, *, far_enemy: bool = False) -> dict:
        result = GATHER_TEST.snapshot(target, millis, enemy=far_enemy or target == enemy)
        original = result.pop("herb")
        result["resource"] = {
            **original, "id": resource, "name": case["name"],
            "kind": case["actor_kind"], "interaction": case["interaction"],
            "hp": 1 if case["hp"] == "living" else 0,
        }
        result["statistics"] = {"running_ms": millis, case["stat"]: 0}
        if far_enemy:
            result["enemy"]["point"] = [10432, 11376]
        return result

    pre = [row(resource, index * 1000, far_enemy=True)
           for index in range(1, case["pre"] + 1)]
    fallback = row(enemy, (case["pre"] + 1) * 1000)
    combat = row(enemy, (case["pre"] + (3 if kind == "skin" else 2)) * 1000)
    resume = [row(resource, (case["pre"] + 2 + index) * 1000)
              for index in range(1, case["resume"] + 1)]
    exhausted = row("", (case["pre"] + case["resume"] + (4 if kind == "skin" else 3)) * 1000)
    report["snapshots"] = {"pre": pre, "fallback": fallback,
                           "combat": combat, "resume": resume,
                           "exhausted": exhausted}
    report["fallback_gate"]["second_dorun_running_ms"] = combat["statistics"]["running_ms"]
    if kind == "skin":
        report["fallback_gate"].update(
            second_dorun_running_ms=fallback["statistics"]["running_ms"] + 1000,
            hit_running_ms=fallback["statistics"]["running_ms"],
            hit_step_new_navigation_ids=[],
            second_dorun_clock_seconds=3.0,
            f1_assignment_clock_seconds=3.5,
            skill_callback_dorun_running_ms=4000,
            skill_callback_accepted_seqs=[11],
            pre_assignment_skill_seqs=[],
        )
    report["warnings"] = [
        *({"stage": "pre", "target_id": resource, "navigation_id": index,
           "reason": "navigation-unreachable"} for index in range(1, case["pre"] + 1)),
        {"stage": "fallback", "target_id": enemy, "navigation_id": case["pre"] + 1,
         "reason": "navigation-unreachable"},
        {"stage": "combat", "target_id": enemy, "navigation_id": case["pre"] + 2,
         "reason": "navigation-unreachable"},
        *([{"stage": "combat", "target_id": enemy, "navigation_id": case["pre"] + 3,
            "reason": "navigation-unreachable"}] if kind == "skin" else []),
        *({"stage": "resume", "target_id": resource, "navigation_id": case["pre"] + 2 + index,
           "reason": "navigation-unreachable"} for index in range(1, case["resume"] + 1)),
    ]
    return report


@pytest.mark.parametrize("kind", ("mine", "skin"))
def test_complete_source_specific_chain_passes(kind: str) -> None:
    # Arrange
    report = report_for(kind)

    # Act
    checks = CONTRACT.assess(report)

    # Assert
    assert all(checks.values()) and len(checks) == 9


@pytest.mark.parametrize("kind", ("mine", "skin"))
def test_missing_same_callback_second_dorun_fails_closed(kind: str) -> None:
    # Arrange
    report = report_for(kind)
    report["warnings"] = [row for row in report["warnings"] if row["stage"] != "combat"]

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        CONTRACT.assess(report)
    assert error.value.args[0]["second_dorun_and_authoritative_skill"] is False


def test_mine_separate_pre_combat_resource_counter_cannot_pass() -> None:
    # Arrange: an incorrect separate count would stop after two, not four,
    # post-combat mine rejections when the old four mine failures survive.
    report = report_for("mine")
    report["warnings"] = [row for row in report["warnings"]
                          if row["stage"] != "resume" or row["navigation_id"] <= 8]

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        CONTRACT.assess(report)
    assert error.value.args[0]["source_shared_counter_resume"] is False


def test_peel_immediately_exhausts_after_two_combat_failures() -> None:
    # Arrange: a falsely independent peel count would admit another corpse
    # pursuit after combat despite AutoPeel's source limit of one.
    report = report_for("skin")
    report["warnings"].append({"stage": "exhausted", "target_id": CONTRACT.CASES["skin"]["id"],
                               "navigation_id": 4, "reason": "navigation-unreachable"})

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        CONTRACT.assess(report)
    assert error.value.args[0]["exact_source_limit_then_local_exhaustion"] is False


def test_peel_delayed_authoritative_hit_still_requires_next_callback_dorun() -> None:
    # Arrange: a one-second world hit can arrive after an additional blank-F1
    # combat callback. The first callback AFTER the hit must still DoRun.
    report = report_for("skin")
    enemy = CONTRACT.ENEMY_ID
    report["warnings"].insert(2, {"stage": "fallback", "target_id": enemy,
                                  "navigation_id": 3, "reason": "navigation-unreachable"})
    next_runs = [row for row in report["warnings"] if row["stage"] == "combat"]
    assert len(next_runs) == 2
    next_runs[0]["navigation_id"] = 4
    next_runs[1]["navigation_id"] = 5
    report["fallback_gate"].update(hit_running_ms=3000,
                                   second_dorun_running_ms=4000,
                                   hit_step_new_navigation_ids=[],
                                   second_dorun_clock_seconds=4.0,
                                   f1_assignment_clock_seconds=4.5,
                                   skill_callback_dorun_running_ms=5000)
    report["snapshots"]["fallback"]["statistics"]["running_ms"] = 3000
    report["snapshots"]["combat"]["statistics"]["running_ms"] = 5000
    report["snapshots"]["exhausted"]["statistics"]["running_ms"] = 6000

    # Act
    checks = CONTRACT.assess(report)

    # Assert
    assert all(checks.values()) and len(checks) == 9


def test_peel_hit_and_navigation_same_observation_is_not_causal_proof() -> None:
    # Arrange: simultaneous observations cannot prove DoRun followed Hit.
    report = report_for("skin")
    report["fallback_gate"]["hit_step_new_navigation_ids"] = [2]

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        CONTRACT.assess(report)
    assert error.value.args[0]["second_dorun_and_authoritative_skill"] is False


def test_peel_skill_assigned_before_post_hit_dorun_cannot_pass() -> None:
    # Arrange: the empty F1 slot must survive until the source's second DoRun.
    report = report_for("skin")
    report["fallback_gate"]["f1_assignment_clock_seconds"] = 2.5

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        CONTRACT.assess(report)
    assert error.value.args[0]["second_dorun_and_authoritative_skill"] is False


def test_peel_skill_callback_requires_its_own_live_dorun() -> None:
    # Arrange: AutoPeel's first Magic still falls through AutoAttack in the
    # same OnNormal callback; missing that second live DoRun is not parity.
    report = report_for("skin")
    report["warnings"] = [row for row in report["warnings"]
                          if row["stage"] != "combat" or row["navigation_id"] != 4]

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        CONTRACT.assess(report)
    assert error.value.args[0]["second_dorun_and_authoritative_skill"] is False


def test_peel_skill_callback_dorun_without_same_callback_magic_cannot_pass() -> None:
    # Arrange: a later unrelated spell cannot be credited to this DoRun.
    report = report_for("skin")
    report["fallback_gate"]["skill_callback_accepted_seqs"] = []

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        CONTRACT.assess(report)
    assert error.value.args[0]["second_dorun_and_authoritative_skill"] is False


def test_peel_gap_in_extra_combat_navigation_cannot_pass() -> None:
    # Arrange: the extra source DoRun must keep the original run's ID chain.
    report = report_for("skin")
    last = [row for row in report["warnings"] if row["stage"] == "combat"][-1]
    last["navigation_id"] = 7

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        CONTRACT.assess(report)
    assert error.value.args[0]["second_dorun_and_authoritative_skill"] is False
    assert error.value.args[0]["exact_source_limit_then_local_exhaustion"] is False


@pytest.mark.parametrize("kind", ("mine", "skin"))
def test_missing_sprite_fails_closed(kind: str) -> None:
    # Arrange
    report = report_for(kind)
    report["snapshots"]["pre"][0]["actors"]["failed"] = 1

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        CONTRACT.assess(report)
    assert error.value.args[0]["one_uninterrupted_loaded_world"] is False
