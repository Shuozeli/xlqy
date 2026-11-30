"""AAA contracts for the three-profession Assistant combat gate."""

from __future__ import annotations

import importlib.util
from pathlib import Path

import pytest

MODULE_PATH = Path(__file__).with_name("assistant-profession-combat-pwright.py")
SPEC = importlib.util.spec_from_file_location(
    "assistant_profession_combat_pwright", MODULE_PATH
)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def event(seq: int, kind: int, result: int, *, skill_id: str = "") -> dict:
    return {
        "seq": seq,
        "kind_code": kind,
        "result_code": result,
        "actor_id": "entity/player/Hero",
        "target_id": "enemy",
        "ability": "来源技能" if skill_id else "普通攻击",
        "skill_id": skill_id,
        "target_life": 900,
    }


def render() -> dict:
    return {
        "player": {"sprite_drawn": True},
        "actor_sprites": {"failed": 0},
        "entities": [{"id": "enemy", "rendered_as": "sprite"}],
        "skill_presentation_events": [
            {"skill_id": "skill", "kind": "preparing"},
            {"skill_id": "skill", "kind": "released"},
        ],
    }


def source_default_config() -> dict:
    return {
        "initialized": True,
        "dirty": False,
        "saved_attack_skills": [
            {
                "quick_slot": index,
                "disabled": False,
                "skill_id": "",
                "min_interval_ms": 3_000,
            }
            for index in range(6)
        ],
        "saved_support_skills": [
            {
                "quick_slot": index + 6,
                "disabled": False,
                "skill_id": "",
                "min_interval_ms": 30_000,
            }
            for index in range(4)
        ],
    }


def source_default_control_ids() -> list[str]:
    return [
        f"assistant.skill.{group}.{index}.{suffix}"
        for group, count in (("attack", 6), ("buff", 4))
        for index in range(count)
        for suffix in ("toggle", "select", "interval")
    ]


def test_source_default_assessment_accepts_original_six_plus_four_profile() -> None:
    # Arrange
    config = source_default_config()

    # Act
    result = SUBJECT.assess_source_defaults(config, source_default_control_ids())

    # Assert
    assert result["passed"] is True
    assert result["attack_quick_slots"] == list(range(6))
    assert result["support_quick_slots"] == list(range(6, 10))
    assert result["visible_source_controls"] == 30


@pytest.mark.parametrize(
    ("mutation", "field"),
    [
        ("unsynchronized", "synchronized_clean_profile"),
        ("dirty", "synchronized_clean_profile"),
        ("missing-attack", "six_source_attack_slots"),
        ("wrong-attack-key", "six_source_attack_slots"),
        ("disabled-attack", "six_source_attack_slots"),
        ("legacy-attack-id", "six_source_attack_slots"),
        ("wrong-attack-interval", "six_source_attack_slots"),
        ("missing-support", "four_source_support_slots"),
        ("wrong-support-key", "four_source_support_slots"),
        ("disabled-support", "four_source_support_slots"),
        ("wrong-support-interval", "four_source_support_slots"),
        ("missing-control", "all_thirty_source_controls_visible"),
    ],
)
def test_source_default_assessment_rejects_false_green(
    mutation: str, field: str
) -> None:
    # Arrange
    config = source_default_config()
    controls = source_default_control_ids()
    if mutation == "unsynchronized":
        config["initialized"] = False
    elif mutation == "dirty":
        config["dirty"] = True
    elif mutation == "missing-attack":
        config["saved_attack_skills"].pop()
    elif mutation == "wrong-attack-key":
        config["saved_attack_skills"][0]["quick_slot"] = 1
    elif mutation == "disabled-attack":
        config["saved_attack_skills"][0]["disabled"] = True
    elif mutation == "legacy-attack-id":
        config["saved_attack_skills"][0]["skill_id"] = "legacy/id"
    elif mutation == "wrong-attack-interval":
        config["saved_attack_skills"][0]["min_interval_ms"] = 3_001
    elif mutation == "missing-support":
        config["saved_support_skills"].pop()
    elif mutation == "wrong-support-key":
        config["saved_support_skills"][0]["quick_slot"] = 7
    elif mutation == "disabled-support":
        config["saved_support_skills"][0]["disabled"] = True
    elif mutation == "wrong-support-interval":
        config["saved_support_skills"][0]["min_interval_ms"] = 29_999
    elif mutation == "missing-control":
        controls.pop()

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess_source_defaults(config, controls)
    assert error.value.args[0][field] is False


def test_assessment_accepts_source_skill_as_first_player_offense() -> None:
    # Arrange
    history = {
        "events": [
            event(1, 2, 1, skill_id="skill"),
            event(2, 2, 3, skill_id="skill"),
        ]
    }

    # Act
    result = SUBJECT.assess_case(
        player_id="entity/player/Hero",
        target_id="enemy",
        skill_id="skill",
        skill_name="来源技能",
        history=history,
        render=render(),
    )

    # Assert
    assert result["passed"] is True
    assert result["player_basic_attack_absent_before_skill"] is True
    assert result["hit_seq"] == 2


@pytest.mark.parametrize(
    ("mutation", "message"),
    [
        ("basic-first", "basic attack"),
        ("missing-hit", "accepted -> hit"),
        ("wrong-target", "accepted -> hit"),
        ("missing-release", "released presentation"),
        ("broken-sprite", "rendered as a sprite"),
    ],
)
def test_assessment_rejects_false_green_combat_evidence(
    mutation: str, message: str
) -> None:
    # Arrange
    history = {
        "events": [
            event(1, 2, 1, skill_id="skill"),
            event(2, 2, 3, skill_id="skill"),
        ]
    }
    view = render()
    if mutation == "basic-first":
        history["events"].insert(0, event(0, 1, 1))
    elif mutation == "missing-hit":
        history["events"] = history["events"][:1]
    elif mutation == "wrong-target":
        history["events"][1]["target_id"] = "other"
    elif mutation == "missing-release":
        view["skill_presentation_events"] = []
    elif mutation == "broken-sprite":
        view["entities"][0]["rendered_as"] = "fallback"

    # Act / Assert
    with pytest.raises(AssertionError, match=message):
        SUBJECT.assess_case(
            player_id="entity/player/Hero",
            target_id="enemy",
            skill_id="skill",
            skill_name="来源技能",
            history=history,
            render=view,
        )


def test_case_matrix_covers_exactly_one_source_skill_per_profession() -> None:
    # Arrange / Act
    professions = [case[1] for case in SUBJECT.CASES]

    # Assert
    assert professions == ["释家", "儒家", "道家"]
    assert all(
        skill_id.startswith(profession + "/")
        for _, profession, skill_id, _ in SUBJECT.CASES
    )


def test_character_names_are_isolated_by_run_namespace() -> None:
    # Arrange
    first_prefix = "assistant-run-a"
    second_prefix = "assistant-run-b"

    # Act
    first = SUBJECT.character_name(first_prefix, 1)
    second = SUBJECT.character_name(second_prefix, 1)

    # Assert
    assert first != second
    assert first.startswith("Apc")
    assert len(first) == 10
    assert SUBJECT.character_name(first_prefix, 2) != first
