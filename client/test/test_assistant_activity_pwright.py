"""AAA false-green contracts for the Assistant activity Pwright proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("assistant-activity-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_activity_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def render_view(states: dict[str, bool]) -> dict:
    return {
        "assistant_config_ui": {
            "draft_activities": [
                {"kind": kind, "enabled": enabled} for kind, enabled in states.items()
            ]
        }
    }


def evidence() -> dict:
    healthy_gate = {
        "player_sprite_drawn": True,
        "map_ready": True,
        "map_failed_textures": 0,
        "actor_sprites": {"failed": 0},
        "unavailable_actors": [],
    }
    return {
        "initial": dict(SUBJECT.SOURCE_DEFAULT),
        "independent_transitions": list(SUBJECT.KIND_IDS),
        "saved": dict(SUBJECT.SAVED_TARGET),
        "server_revision": 1,
        "reconnected": dict(SUBJECT.SAVED_TARGET),
        "skill_transitions": [
            {"group": group, "index": index, "state": expected[index]}
            for group, expected in (
                ("attack", SUBJECT.EXPECTED_ATTACK_SKILLS),
                ("buff", SUBJECT.EXPECTED_SUPPORT_SKILLS),
            )
            for index in range(len(expected))
        ],
        "saved_skills": {
            "attack": copy.deepcopy(SUBJECT.EXPECTED_ATTACK_SKILLS),
            "buff": copy.deepcopy(SUBJECT.EXPECTED_SUPPORT_SKILLS),
        },
        "reconnected_skills": {
            "attack": copy.deepcopy(SUBJECT.EXPECTED_ATTACK_SKILLS),
            "buff": copy.deepcopy(SUBJECT.EXPECTED_SUPPORT_SKILLS),
        },
        "pointer_actions": [
            {"driver": "real-pointer", "target": f"control-{index}"}
            for index in range(SUBJECT.EXPECTED_POINTER_ACTIONS)
        ],
        "sprite_gates": [healthy_gate],
    }


def test_activity_states_uses_kind_identity_not_wire_order() -> None:
    # Arrange
    shuffled = {
        "combat": True,
        "mine": False,
        "pickup": True,
        "skin": True,
        "gather": True,
    }

    # Act
    states = SUBJECT.activity_states(render_view(shuffled))

    # Assert
    assert states == shuffled


def test_only_named_activity_may_change() -> None:
    # Arrange
    before = dict(SUBJECT.SOURCE_DEFAULT)
    after = {**before, "mine": False}

    # Act / Assert
    SUBJECT.assert_only_activity_changed(before, after, "mine")


def test_named_activity_guard_rejects_collateral_toggle() -> None:
    # Arrange
    before = dict(SUBJECT.SOURCE_DEFAULT)
    after = {**before, "mine": False, "gather": False}

    # Act / Assert
    with pytest.raises(AssertionError):
        SUBJECT.assert_only_activity_changed(before, after, "mine")


def test_assessment_accepts_complete_source_activity_proof() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "field"),
    [
        ("wrong-default", "source_defaults_observed"),
        ("missing-kind", "all_five_toggled_independently"),
        ("wrong-target", "target_saved"),
        ("no-ack", "server_acknowledged"),
        ("lost-reconnect", "reconnect_recovered"),
        ("missing-skill-row", "all_ten_skill_rows_exercised"),
        ("wrong-saved-skill", "source_skill_profile_saved"),
        ("lost-skill-reconnect", "source_skill_profile_recovered"),
        ("console-input", "real_pointer_only"),
        ("broken-actor", "render_gates_healthy"),
    ],
)
def test_assessment_rejects_false_green_evidence(mutation: str, field: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    if mutation == "wrong-default":
        proof["initial"]["mine"] = False
    elif mutation == "missing-kind":
        proof["independent_transitions"].remove("skin")
    elif mutation == "wrong-target":
        proof["saved"]["mine"] = True
    elif mutation == "no-ack":
        proof["server_revision"] = 0
    elif mutation == "lost-reconnect":
        proof["reconnected"]["combat"] = False
    elif mutation == "missing-skill-row":
        proof["skill_transitions"].pop()
    elif mutation == "wrong-saved-skill":
        proof["saved_skills"]["attack"][0]["quick_slot"] = 9
    elif mutation == "lost-skill-reconnect":
        proof["reconnected_skills"]["buff"][0]["min_interval_ms"] = 1
    elif mutation == "console-input":
        proof["pointer_actions"][0]["driver"] = "console"
    elif mutation == "broken-actor":
        proof["sprite_gates"][0]["actor_sprites"]["failed"] = 1

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(proof)
    assert error.value.args[0][field] is False
