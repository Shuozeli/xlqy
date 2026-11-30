"""AAA regressions for source shared-counter browser evidence, without Chrome."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("assistant-shared-counter-e2e-contract.py")
SPEC = importlib.util.spec_from_file_location("assistant_shared_counter_contract", PATH)
assert SPEC is not None and SPEC.loader is not None
CONTRACT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CONTRACT)


def snapshot(target: str, running_ms: int, *, enemy: bool = False) -> dict:
    return {
        "running": True,
        "run_id": 7,
        "map_name": "杭州城",
        "map_ready": True,
        "background_ready": True,
        "player_sprite": True,
        "actors": {"loaded": 3, "loading": 0, "not_loaded": 0, "failed": 0},
        "actor_count": 3,
        "unrendered": [],
        "herb": {"id": CONTRACT.HERB_ID, "name": CONTRACT.HERB_NAME,
                 "rendered_as": "sprite", "hp": 1, "point": [10208, 11376]},
        "enemy": ({"id": CONTRACT.ENEMY_ID, "rendered_as": "sprite",
                   "point": [10080, 11376], "hp": 19990}
                  if enemy else None),
        "pet_rendered_as": "sprite",
        "player_point": [10088, 11376],
        "statistics": {"running_ms": running_ms, "gather_attempts": 0},
        "history_gap": False,
        "transport_gap": False,
        "target_entity_id": target,
    }


def passed_report() -> dict:
    herb = CONTRACT.HERB_ID
    enemy = CONTRACT.ENEMY_ID
    pre = [snapshot(herb, step * 1000, enemy=True) for step in range(1, 5)]
    for row in pre:
        row["enemy"]["point"] = [10432, 11376]
    return {
        "source_sha256": CONTRACT.SOURCE_SHA256,
        "server_binary_sha256": "a" * 64,
        "debug_simulation": True,
        "dedicated_chrome_cdp": True,
        "run_id": 7,
        "identity": {"player_id": "entity/player/SharedCounter"},
        "seed_attack": {
            "actor_id": "entity/player/SharedCounter", "target_id": enemy,
            "kind_code": 1, "result_code": 3,
            "server_authoritative": True, "hp_before": 20000,
            "hp_after": 19990,
        },
        "herb_point": [10208, 11376],
        "config": {
            "enabled_activities": ["gather", "combat"],
            "filters": {"gather": [CONTRACT.HERB_NAME],
                        "combat": [CONTRACT.ENEMY_NAME]},
            "other_masters_disabled": True,
            "attack_slot_zero_enabled": True,
            "attack_slot_zero_interval_ms": 1000,
            "other_attack_and_support_slots_disabled": True,
            "f1_before_fallback": "",
            "f1_after_assign": CONTRACT.SKILL_ID,
        },
        "fallback_gate": {"second_dorun_running_ms": 6000},
        "snapshots": {
            "pre": pre,
            "fallback": snapshot(enemy, 5000, enemy=True),
            "combat": snapshot(enemy, 6000, enemy=True),
            "resume": [snapshot(herb, step * 1000) for step in range(7, 10)],
            "exhausted": snapshot("", 10000),
        },
        "warnings": [
            *({"stage": "pre", "target_id": herb, "navigation_id": index,
                "reason": "navigation-unreachable"} for index in range(1, 5)),
            {"stage": "fallback", "target_id": enemy, "navigation_id": 5,
             "reason": "navigation-unreachable"},
            {"stage": "combat", "target_id": enemy, "navigation_id": 6,
             "reason": "navigation-unreachable"},
            *({"stage": "resume", "target_id": herb, "navigation_id": index,
                "reason": "navigation-unreachable"} for index in range(7, 10)),
        ],
        "actions": [
            {"seq": 10, "stage": "fallback", "actor_id": enemy,
             "target_id": "entity/player/SharedCounter", "kind_code": 1,
             "result_code": 3, "skill_id": ""},
            {"seq": 11, "stage": "combat", "actor_id": "entity/player/SharedCounter",
             "target_id": enemy, "kind_code": 2, "result_code": 1,
             "skill_id": CONTRACT.SKILL_ID},
            {"seq": 12, "stage": "combat", "actor_id": "entity/player/SharedCounter",
             "target_id": enemy, "kind_code": 2, "result_code": 3,
             "skill_id": CONTRACT.SKILL_ID},
        ],
    }


def test_complete_shared_counter_proof_passes() -> None:
    # Arrange
    report = passed_report()

    # Act
    checks = CONTRACT.assess(report)

    # Assert
    assert all(checks.values()) and len(checks) == 10


@pytest.mark.parametrize(
    ("mutate", "failed_check"),
    (
        (lambda row: row.update(source_sha256="0" * 64),
         "source_and_isolated_runtime_bound"),
        (lambda row: row["config"].update(f1_before_fallback=CONTRACT.SKILL_ID),
         "saved_source_ui_configuration"),
        (lambda row: row["config"].update(attack_slot_zero_interval_ms=3000),
         "saved_source_ui_configuration"),
        (lambda row: row["seed_attack"].update(hp_after=0),
         "ordinary_nonlethal_aggro_seed"),
        (lambda row: row["seed_attack"].update(server_authoritative=False),
         "ordinary_nonlethal_aggro_seed"),
        (lambda row: row["snapshots"]["resume"][0].update(run_id=8),
         "one_uninterrupted_loaded_world"),
        (lambda row: row["snapshots"]["pre"][0]["actors"].update(failed=1),
         "one_uninterrupted_loaded_world"),
        (lambda row: row["warnings"].pop(3),
         "four_cached_gather_rejections_before_combat"),
        (lambda row: row["snapshots"]["pre"][1]["enemy"].update(point=[10488, 11376]),
         "four_cached_gather_rejections_before_combat"),
        (lambda row: row["warnings"].pop(4),
         "real_player_targeting_and_one_fallback"),
        (lambda row: row["snapshots"]["fallback"]["enemy"].update(point=[10152, 11376]),
         "real_player_targeting_and_one_fallback"),
        (lambda row: row["actions"].pop(0),
         "real_player_targeting_and_one_fallback"),
        (lambda row: row["actions"][0].update(stage="arrange"),
         "real_player_targeting_and_one_fallback"),
        (lambda row: row["actions"].pop(1),
         "one_authoritative_player_skill"),
        (lambda row: row["actions"][1].update(stage="fallback"),
         "one_authoritative_player_skill"),
        (lambda row: row["warnings"].pop(5),
         "second_dorun_in_counterattack_callback"),
        (lambda row: row["fallback_gate"].update(second_dorun_running_ms=7000),
         "second_dorun_in_counterattack_callback"),
        (lambda row: row["snapshots"]["resume"][1].update(target_entity_id=""),
         "cached_gather_resumes_beyond_separate_count_limit"),
        (lambda row: row["warnings"].append(
            {"stage": "exhausted", "target_id": CONTRACT.HERB_ID,
             "navigation_id": 10, "reason": "navigation-unreachable"}),
         "source_limit_exhausts_only_after_shared_count_five"),
        (lambda row: row["snapshots"]["exhausted"].update(
            target_entity_id=CONTRACT.HERB_ID),
         "source_limit_exhausts_only_after_shared_count_five"),
        (lambda row: row["snapshots"]["resume"][0]["herb"].update(
            point=[10272, 11376]),
         "one_uninterrupted_loaded_world"),
    ),
)
def test_missing_or_misleading_evidence_fails_closed(mutate, failed_check: str) -> None:
    # Arrange
    report = copy.deepcopy(passed_report())
    mutate(report)

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        CONTRACT.assess(report)
    assert error.value.args[0][failed_check] is False


def test_log_parser_scopes_identity_and_strips_ansi() -> None:
    # Arrange
    source = ("\x1b[33mWARN\x1b[0m player=SharedCounter "
              f"target={CONTRACT.HERB_ID} navigation_id=42 "
              "error=navigation-unreachable assistant navigation plan rejected\n"
              "WARN player=SomebodyElse target=irrelevant navigation_id=43 "
              "error=navigation-unreachable assistant navigation plan rejected\n")

    # Act
    rows = CONTRACT.parse_rejections(
        source, player="SharedCounter", target=CONTRACT.HERB_ID, stage="pre"
    )

    # Assert
    assert rows == [{"stage": "pre", "target_id": CONTRACT.HERB_ID,
                     "navigation_id": 42, "reason": "navigation-unreachable"}]


def test_log_parser_rejects_unverifiable_matching_warning() -> None:
    # Arrange
    source = (f"player=SharedCounter target={CONTRACT.HERB_ID} "
              "error=movement-disabled assistant navigation plan rejected")

    # Act / Assert
    with pytest.raises(ValueError, match="unverifiable"):
        CONTRACT.parse_rejections(
            source, player="SharedCounter", target=CONTRACT.HERB_ID,
            stage="pre",
        )


def test_log_parser_does_not_accept_substring_identity() -> None:
    # Arrange
    source = (
        f"WARN player=SharedCounter2 target={CONTRACT.HERB_ID}/other "
        "navigation_id=42 error=navigation-unreachable "
        "assistant navigation plan rejected\n"
    )

    # Act
    rows = CONTRACT.parse_rejections(
        source, player="SharedCounter", target=CONTRACT.HERB_ID, stage="pre"
    )

    # Assert
    assert rows == []
