"""Offline AAA false-green checks for the lost-resource Chrome evidence."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest


PATH = Path(__file__).with_name("assistant-resource-lost-target-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_resource_lost_target_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def complete_report() -> dict:
    cases = {}
    for case in SUBJECT.CASES:
        identifier = SUBJECT.target_id(case)
        cast = {"cast_id": 42, "skill_id": case["skill"],
                "actor_action": case["action"], "duration_ms": 5_000,
                "elapsed_ms": 100}
        accepted = {"seq": 1, "target_id": identifier,
                    "skill_id": case["skill"], "kind_code": 3,
                    "result_code": 1, "reason": "preparing"}
        cancelled = {"seq": 2, "target_id": identifier,
                     "skill_id": case["skill"], "kind_code": 3,
                     "result_code": 2, "reason": "interrupted-by-action",
                     "item_name": "", "quantity": 0}
        cases[case["kind"]] = {
            "source_gate": {
                "target": {"id": identifier, "name": case["name"],
                           "interaction": case["interaction"],
                           "kind": "corpse" if case["kind"] == "skin" else "resource",
                           "hp": 0, "state": 8 if case["kind"] == "skin" else 0,
                           "has_sprite": True, "rendered_as": "sprite",
                           "frame_url": "/sprite/source"},
                "player_drawn": True, "player_frame_url": "/player/source",
                "map_ready": True,
                "map_background": {"ready": True, "failed": 0},
                "map_textures": {"failed": 0},
                "actor_count": 2,
                "actor_sprites": {"loaded": 2, "loading": 0,
                                  "failed": 0, "not_loaded": 0},
                "unavailable": [],
            },
            "preparing": {
                "timeline": {"seconds": 1.2},
                "assistant": {"running": True, "target_entity_id": identifier},
                "cast": cast, "player": {"action_phase": "resource-loop"},
                "inventory": {}, "last_action_seq": 1,
            },
            "cleared": {
                "timeline": {"seconds": 1.2}, "target_ids": [],
                "cast": cast.copy(), "inventory": {}, "last_action_seq": 1,
            },
            "cancelled": {
                "timeline": {"seconds": 2.2}, "cast": None,
                "player": {"action": "站立", "action_phase": None},
                "assistant": {"target_entity_id": ""}, "inventory": {},
            },
            "after_deadline": {
                "timeline": {"seconds": 7.2}, "cast": None, "inventory": {},
            },
            "accepted_events": [accepted], "events": [accepted, cancelled],
            "all_events": [accepted, cancelled],
        }
    return {"cases": cases}


def test_source_catalogue_index_zero_is_current_and_five_seconds() -> None:
    # Arrange
    expected = {"gather", "mine", "skin"}

    # Act
    fixture = SUBJECT.validate_source_cases()

    # Assert
    assert {case["kind"] for case in fixture["cases"]} == expected
    assert fixture["ready_seconds"] == 5 and fixture["index"] == 0


def test_assessment_accepts_all_three_authoritative_cancellations() -> None:
    # Arrange
    report = complete_report()

    # Act
    checks = SUBJECT.assess(report)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "failed_check"),
    (
        ("missing_mode", "all_source_modes"),
        ("wrong_source", "gather_source_and_images"),
        ("broken_sprite", "gather_source_and_images"),
        ("living_skin_target", "skin_source_and_images"),
        ("wrong_skill", "mine_assistant_started_source_bar"),
        ("not_selected", "mine_assistant_started_source_bar"),
        ("target_remains", "skin_clear_only_removes_target"),
        ("clear_directly_cancels", "skin_clear_only_removes_target"),
        ("too_near_ready", "skin_clear_only_removes_target"),
        ("no_stand", "gather_next_callback_cancels_and_stands"),
        ("late_callback", "gather_next_callback_cancels_and_stands"),
        ("attack_before_cancel", "mine_no_prior_counterattack"),
        ("resource_reward", "mine_no_reward_even_after_deadline"),
        ("inventory_growth", "skin_no_reward_even_after_deadline"),
        ("too_short_observation", "skin_no_reward_even_after_deadline"),
    ),
)
def test_assessment_rejects_false_green(mutation: str, failed_check: str) -> None:
    # Arrange
    report = copy.deepcopy(complete_report())
    gather, mine, skin = (report["cases"][kind] for kind in ("gather", "mine", "skin"))
    if mutation == "missing_mode":
        report["cases"].pop("skin")
    elif mutation == "wrong_source":
        gather["source_gate"]["target"]["name"] = "任意莲花"
    elif mutation == "broken_sprite":
        gather["source_gate"]["actor_sprites"]["failed"] = 1
    elif mutation == "living_skin_target":
        skin["source_gate"]["target"]["hp"] = 84
    elif mutation == "wrong_skill":
        mine["preparing"]["cast"]["skill_id"] = "生活/采集"
    elif mutation == "not_selected":
        mine["preparing"]["assistant"]["target_entity_id"] = ""
    elif mutation == "target_remains":
        skin["cleared"]["target_ids"] = [SUBJECT.target_id(SUBJECT.CASES[2])]
    elif mutation == "clear_directly_cancels":
        skin["cleared"]["cast"] = None
    elif mutation == "too_near_ready":
        skin["cleared"]["cast"]["elapsed_ms"] = 4_200
    elif mutation == "no_stand":
        gather["cancelled"]["player"]["action"] = "采集"
    elif mutation == "late_callback":
        gather["cancelled"]["timeline"]["seconds"] = 3.2
    elif mutation == "attack_before_cancel":
        mine["events"].insert(1, {"seq": 2, "kind_code": 2,
                                  "target_id": "entity/monster/attacker"})
    elif mutation == "resource_reward":
        mine["all_events"].append({"seq": 3, "target_id": SUBJECT.target_id(SUBJECT.CASES[1]),
                                   "result_code": 3})
    elif mutation == "inventory_growth":
        skin["after_deadline"]["inventory"] = {"兔毛": 1}
    elif mutation == "too_short_observation":
        skin["after_deadline"]["timeline"]["seconds"] = 4.2

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(report)
    assert error.value.args[0][failed_check] is False


def test_url_gate_rejects_a_public_or_old_backend_before_process_probes() -> None:
    # Arrange
    url = (
        f"http://{SUBJECT.HOST}:9391/xlqy-assistant-exchange-20261010a/?"
        "server-port=14823&debug-simulation=1&asset-base=http%3A%2F%2Fexample.invalid"
    )

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.validate_isolated_backend(
            url, f"http://{SUBJECT.HOST}:14823", 28427, Path("/missing/server"),
            "0" * 64, "xlqy3_assistant_resource_20261010z",
        )
