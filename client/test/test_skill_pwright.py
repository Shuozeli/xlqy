"""AAA false-green contracts for the three-profession skill Pwright proof."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("skill-pwright.py")
SPEC = importlib.util.spec_from_file_location("skill_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def evidence() -> dict:
    ids = (
        "00-buddhist-wudao",
        "00-scholar-fire",
        "00-scholar-point-from-zero",
        "00-page-a-initial",
        "01-page-b",
        "02-page-c",
        "03-page-life",
        "04-max-level-hover",
        "04-max-level-rejected",
        "05-unlearned-hover",
        "05-unlearned-rejected",
        "05-unlearned-notice",
        "06-attack-hover",
        "06-upgrade-authoritative",
        "06-picked-skill",
        "06-assigned-quick-slot",
        "07-enhance-hover",
        "07-cast-preparing",
        "08-cast-released",
        "09-reconnected-durable-only",
    )
    controls = [
        "skills.tabs",
        "skills.tab.0",
        "skills.tab.1",
        "skills.tab.2",
        "skills.tab.3",
        "skills.fight-points",
        "skills.life-points",
        "window.Skill.close",
    ]
    rows = [
        {"id": identifier, "semantic_ids": controls, "overflow": []}
        for identifier in ids
    ]
    reconnect = next(row for row in rows if row["id"] == "09-reconnected-durable-only")
    reconnect["skill"] = {
        "fight_points": 9,
        "skills": [{"skill_id": SUBJECT.UPGRADE_SKILL, "level": 2}],
    }
    reconnect["presentations"] = []
    targets = [
        "hud.action.skill",
        "window.Skill.close",
        "skills.tab.0",
        "skills.tab.1",
        "skills.tab.2",
        "skills.tab.3",
        "skills.icon.儒家/火系/015",
        "hud.quick-skill.2",
    ]
    actions = [
        {"driver": "real-pointer", "target": target, "action": "click"}
        for target in targets
    ]
    # 67d30f2b7: the assigned quick skill is cast with F2 (KmGame::OnKeyDown);
    # a click on the slot picks the skill up instead.
    actions.append(
        {"driver": "real-keyboard", "session": "primary", "target": "F2", "action": "press"}
    )
    actions.extend(
        {"driver": "real-pointer", "target": "hud.action.skill", "action": "click"}
        for _ in range(3)
    )
    actions.extend(
        {"driver": "real-pointer", "target": "window.Skill.close", "action": "click"}
        for _ in range(3)
    )
    next(row for row in actions if row["target"] == "skills.icon.儒家/火系/015")[
        "action"
    ] = "right-click"
    return {
        "checkpoints": rows,
        "actions": actions,
        # 6a8835dca: tab captions carry KmMySkill::TotalPoint and the upgraded
        # icon plays 间隔进度.Img frames 31.. once.
        "tab_counts_initial": {
            "tab_points": [2, 3, 12, 0],
            "captions": ["咒术(2)", "符术(3)", "剑术(12)", "生活(0)"],
        },
        "tab_counts_upgraded": {
            "tab_points": [2, 3, 13, 0],
            "captions": ["咒术(2)", "符术(3)", "剑术(13)", "生活(0)"],
        },
        "upgrade_flash_frames": [31, 33, 36, 40, 44, 49, 54, None],
        # 8ec6b0b56: the unlearned-skill notice is a KmMessageBox, not an input box.
        "unlearned_notice_modal": [
            {"id": "modal", "rect": {"x": 24000, "y": 18000, "width": 31700, "height": 15700}},
            {"id": "modal.prompt", "rect": {"x": 26000, "y": 20000, "width": 27000, "height": 6000}},
            {"id": "modal.confirm", "rect": {"x": 36000, "y": 29000, "width": 7000, "height": 2400}},
        ],
        "sprite_gates": [
            {
                "player": True,
                "map": True,
                "map_failed": 0,
                "actors": {"failed": 0},
                "unavailable": [],
            }
        ],
    }


def test_skill_assessment_accepts_complete_three_profession_proof() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "field"),
    [
        ("missing-profession", "all_three_professions"),
        ("missing-tab", "all_four_taoist_tabs"),
        ("no-zero-upgrade", "learned_level_zero_allocation"),
        ("no-rejection", "max_and_unlearned_rejections"),
        ("no-quick-assign", "upgrade_pick_and_quick_assign"),
        ("no-release", "cast_prepare_and_release"),
        ("lost-reconnect", "reconnect_durable_only"),
        ("internal-input", "real_pointer_only"),
        ("asset-failure", "assets_and_layout_healthy"),
        ("stale-tab-count", "tab_counts_follow_upgrade"),
        ("frozen-flash", "upgrade_flash_advances"),
        ("notice-input-box", "unlearned_click_notice_in_message_box"),
        ("quick-slot-click", "buff_uses_quickbar"),
    ],
)
def test_skill_assessment_rejects_false_green(mutation: str, field: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    if mutation == "missing-profession":
        proof["checkpoints"] = [
            row for row in proof["checkpoints"] if row["id"] != "00-buddhist-wudao"
        ]
    elif mutation == "missing-tab":
        proof["checkpoints"] = [
            row for row in proof["checkpoints"] if row["id"] != "03-page-life"
        ]
    elif mutation == "no-zero-upgrade":
        proof["actions"] = [
            row
            for row in proof["actions"]
            if row["target"] != "skills.icon.儒家/火系/015"
        ]
    elif mutation == "no-rejection":
        proof["checkpoints"] = [
            row for row in proof["checkpoints"] if row["id"] != "05-unlearned-rejected"
        ]
    elif mutation == "no-quick-assign":
        proof["actions"] = [row for row in proof["actions"] if row["target"] != "hud.quick-skill.2"]
    elif mutation == "no-release":
        proof["checkpoints"] = [
            row for row in proof["checkpoints"] if row["id"] != "08-cast-released"
        ]
    elif mutation == "lost-reconnect":
        reconnect = next(
            row for row in proof["checkpoints"] if row["id"] == "09-reconnected-durable-only"
        )
        reconnect["skill"]["fight_points"] = 10
    elif mutation == "internal-input":
        proof["actions"][0]["driver"] = "semantic-ui"
    elif mutation == "asset-failure":
        proof["sprite_gates"][0]["actors"]["failed"] = 1
    elif mutation == "stale-tab-count":
        proof["tab_counts_upgraded"]["captions"][2] = "剑术(12)"
    elif mutation == "frozen-flash":
        proof["upgrade_flash_frames"] = [31, 31, 31, 31, 31, None]
    elif mutation == "notice-input-box":
        proof["unlearned_notice_modal"].append({"id": "modal.input", "rect": None})
    elif mutation == "quick-slot-click":
        proof["actions"] = [row for row in proof["actions"] if row["target"] != "F2"]

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(proof)
    assert error.value.args[0][field] is False
