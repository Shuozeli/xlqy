"""AAA false-green contracts for the complete Assistant Pwright proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("assistant-complete-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_complete_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def evidence() -> dict:
    target_profile = {
        "pickup": True,
        "skin": True,
        "gather": True,
        "mine": False,
        "combat": True,
    }
    filters = {
        kind: {"enabled": True, "names": names}
        for kind, _, names in SUBJECT.FILTERS
    }
    skills = {
        group: SUBJECT.expected_skills(group) for group, _ in SUBJECT.SKILL_GROUPS
    }
    gate = {
        "player": True,
        "map": True,
        "map_failed": 0,
        "actors": {"failed": 0},
        "unavailable": [],
    }
    return {
        "tabs": list(SUBJECT.TABS),
        "activity_transitions": [kind for kind, _ in SUBJECT.ACTIVITIES],
        "saved_filters": copy.deepcopy(filters),
        "saved_skills": copy.deepcopy(skills),
        "revisions": [1, 2, 3],
        "conflict": {"visible": True, "recovered": True},
        "combat": {
            "target": True,
            "motion": True,
            "skill": True,
            "corpse": True,
            "statistics": True,
        },
        "combat_binding": {
            "quick_slot": 0,
            "skill_id": "道家/符术/001",
        },
        "combat_released_skill_ids": ["道家/符术/001"],
        "combat_authority": {
            "player_id": "entity/player/助手甲",
            "target_id": "entity/npc/花蝴蝶",
            "skill_id": "道家/符术/001",
            "accepted": True,
            "resolved": True,
            "result_codes": [1, 5],
        },
        "duplicate_start_reason": "already-running",
        "user_stop_reason": "user_requested",
        "gather": {"target": True, "reward": True},
        "restored_profile": copy.deepcopy(target_profile),
        "manual_run": {
            "before": {
                "running": True,
                "run_id": 7,
                "runtime_revision": 3,
                "stop_reason": "none",
            },
            "after": {
                "running": True,
                "run_id": 7,
                "runtime_revision": 3,
                "stop_reason": "none",
            },
        },
        "manual_stop_reason": "user_requested",
        "closed": True,
        "reloaded": {
            "revision": 3,
            "activities": copy.deepcopy(target_profile),
            "filters": copy.deepcopy(filters),
            "skills": copy.deepcopy(skills),
        },
        "actions": [{"driver": "real-pointer", "target": "assistant.start"}],
        "source_footer_geometry": {
            "source_exact": True,
            "source_relative_positions": True,
        },
        "sprite_gates": [gate],
        "checkpoints": [{"id": "complete", "overflow_free": True}],
    }


def test_complete_assessment_accepts_every_original_lifecycle_boundary() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


def test_source_fixture_identity_accepts_the_declared_quick_skill_bindings() -> None:
    # Arrange
    view = {
        "player": {"name": SUBJECT.CHARACTER},
        "hud": {"quick_skill_ids": [*SUBJECT.SOURCE_FIXTURE_QUICK_SKILLS, ""]},
    }

    # Act
    identity = SUBJECT.validate_source_fixture(view)

    # Assert
    assert identity == {
        "player_name": SUBJECT.CHARACTER,
        "quick_skill_ids": SUBJECT.SOURCE_FIXTURE_QUICK_SKILLS,
    }


def test_source_fixture_identity_rejects_a_shared_world_with_empty_f1() -> None:
    # Arrange
    view = {
        "player": {"name": SUBJECT.CHARACTER},
        "hud": {"quick_skill_ids": ["", "", ""]},
    }

    # Act / Assert
    with pytest.raises(AssertionError, match="source_fixture"):
        SUBJECT.validate_source_fixture(view)


class _ClockBrowser:
    def __init__(self) -> None:
        self.events: list[tuple[str, object]] = []

    def activate(self) -> None:
        self.events.append(("activate", None))

    def ev(self, expression: str):
        self.events.append(("eval", expression))
        if expression == SUBJECT.R + ".timeline.seconds":
            return 6.1096
        return True

    def wait(self, expression: str) -> None:
        self.events.append(("wait", expression))


def test_controlled_clock_reactivates_its_task_tab(monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    browser = _ClockBrowser()
    monkeypatch.setattr(SUBJECT, "post", lambda _url: 204)

    # Act
    SUBJECT.clock(browser, "http://example.invalid", "advance", 100)

    # Assert
    command_index = next(
        index
        for index, event in enumerate(browser.events)
        if event[0] == "eval" and "window.xlqy_time" in str(event[1])
    )
    assert browser.events[command_index - 1] == ("activate", None)
    assert browser.events[-1] == ("activate", None)
    assert (
        "wait",
        "Math.abs(JSON.parse(window.xlqy_render()).timeline.seconds-6.2096)<0.0005",
    ) in browser.events


@pytest.mark.parametrize(
    ("mutation", "field"),
    [
        ("missing-tab", "all_eight_tabs_real_pointer"),
        ("missing-activity", "all_five_activities_independent"),
        ("bad-filter", "four_original_filters_saved"),
        ("bad-skill", "ten_original_skill_rows_saved"),
        ("unbound-skill-release", "selected_quick_slot_binding_released"),
        (
            "released-without-authoritative-hit",
            "selected_quick_slot_binding_authoritative_hit",
        ),
        ("no-conflict", "stale_config_rejected_and_reloaded"),
        ("no-skill-release", "combat_target_motion_skill_and_kill"),
        ("no-gather-reward", "gather_target_and_reward"),
        ("manual-walk-stops-assistant", "manual_ground_run_preserved"),
        ("bad-restore", "reload_recovered_complete_config"),
        ("internal-input", "real_inputs_only_for_visible_controls"),
        ("asset-failure", "render_and_layout_gates"),
        ("footer-drift", "assistant_footer_matches_original_declaration"),
    ],
)
def test_complete_assessment_rejects_false_green(mutation: str, field: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    if mutation == "missing-tab":
        proof["tabs"].pop()
    elif mutation == "missing-activity":
        proof["activity_transitions"].remove("skin")
    elif mutation == "bad-filter":
        proof["saved_filters"]["gather"]["names"] = ["铁矿"]
    elif mutation == "bad-skill":
        proof["saved_skills"]["attack"][0]["quick_slot"] = 9
    elif mutation == "unbound-skill-release":
        proof["combat_binding"]["skill_id"] = "道家/符术/002"
    elif mutation == "released-without-authoritative-hit":
        proof["combat_authority"]["resolved"] = False
    elif mutation == "no-conflict":
        proof["conflict"]["visible"] = False
    elif mutation == "no-skill-release":
        proof["combat"]["skill"] = False
    elif mutation == "no-gather-reward":
        proof["gather"]["reward"] = False
    elif mutation == "manual-walk-stops-assistant":
        proof["manual_run"]["after"].update(
            running=False, stop_reason="manual_override"
        )
    elif mutation == "bad-restore":
        proof["reloaded"]["revision"] = 2
    elif mutation == "internal-input":
        proof["actions"][0]["driver"] = "semantic-ui"
    elif mutation == "asset-failure":
        proof["sprite_gates"][0]["actors"]["failed"] = 1
    elif mutation == "footer-drift":
        proof["source_footer_geometry"]["source_relative_positions"] = False

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(proof)
    assert error.value.args[0][field] is False
