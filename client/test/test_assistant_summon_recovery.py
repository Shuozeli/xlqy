import importlib.util
from copy import deepcopy
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("assistant-summon-recovery-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_summon_recovery", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()
SUMMON = "entity/summon/owner"


def damage_rows():
    baseline = {
        "visible": True,
        "map_ready": True,
        "player_sprite": True,
        "actor_failures": 0,
        "running": False,
        "enemy": {"hp": 1000, "hp_max": 1000, "rendered_as": "sprite"},
        "summon": {"hp": 100, "hp_max": 100, "rendered_as": "sprite"},
        "pets": [],
        "history": {"gap": False, "events": []},
    }
    damaged = deepcopy(baseline)
    damaged["running"] = True
    damaged["summon"]["hp"] = 90
    damaged["history"]["events"] = [
        {
            "seq": 1,
            "actor_id": SUMMON,
            "target_id": SUBJECT.TARGET_ID,
            "kind_code": 1,
            "result_code": 3,
            "target_life": 990,
        },
        {
            "seq": 2,
            "actor_id": SUBJECT.TARGET_ID,
            "target_id": SUMMON,
            "kind_code": 1,
            "result_code": 3,
            "target_life": 90,
        },
    ]
    return [baseline, damaged]


def recovery_rows():
    result = []
    for index, (action, life) in enumerate(
        [("站立", 84), ("打坐", 84), ("打坐", 90), ("打坐", 96), ("打坐", 100)]
    ):
        result.append(
            {
                "ms": index * 1000,
                "visible": True,
                "map_ready": True,
                "player_sprite": True,
                "actor_failures": 0,
                "assistant_running": False,
                "player_action": action,
                "player_frame_url": (
                    "host/player/taoist-female?a=打坐&f=0&cloth=1&weapon=0"
                    if action == "打坐"
                    else "host/player/taoist-female?a=站立&f=0&cloth=1&weapon=0"
                ),
                "player_moving": False,
                "pets": [],
                "summon": {
                    "hp": life,
                    "hp_max": 100,
                    "state": 0,
                    "rendered_as": "sprite",
                    "frame_url": "host/summon/frame.png",
                },
            }
        )
    return result


def test_natural_summon_damage_requires_ordered_outgoing_and_retaliation():
    # Arrange
    rows = damage_rows()

    # Act
    result = SUBJECT.assess_damage(rows, SUMMON, 100)

    # Assert
    assert result["passed"], result
    assert result["sequence"] == {"summon_hit": 1, "enemy_retaliation": 2}
    assert result["minimum_summon_hp"] == 90


@pytest.mark.parametrize(
    "fault",
    ["pet-present", "missing-retaliation", "reversed", "no-damage", "history-gap"],
)
def test_natural_summon_damage_rejects_contaminated_or_unproven_runs(fault):
    # Arrange
    rows = damage_rows()
    if fault == "pet-present":
        rows[1]["pets"] = ["entity/pet/owner"]
    elif fault == "missing-retaliation":
        rows[1]["history"]["events"].pop()
    elif fault == "reversed":
        rows[1]["history"]["events"][0]["seq"] = 3
    elif fault == "no-damage":
        rows[1]["summon"]["hp"] = 100
    else:
        rows[1]["history"]["gap"] = True

    # Act
    result = SUBJECT.assess_damage(rows, SUMMON, 100)

    # Assert
    assert not result["passed"], result


def test_visible_source_sit_recovers_the_summon_by_one_percent_plus_five():
    # Arrange
    rows = recovery_rows()

    # Act
    result = SUBJECT.assess_recovery(rows, 84, 100)

    # Assert
    assert result["passed"], result
    assert result["source_recovery_amount"] == 6
    assert result["observed_changes"] == [(84, 90), (90, 96), (96, 100)]


@pytest.mark.parametrize(
    "fault",
    [
        "assistant-running",
        "pet-present",
        "wrong-pose",
        "moving",
        "wrong-amount",
        "not-full",
        "life-decrease",
    ],
)
def test_summon_recovery_rejects_false_positive_or_non_source_sit(fault):
    # Arrange
    rows = recovery_rows()
    if fault == "assistant-running":
        rows[2]["assistant_running"] = True
    elif fault == "pet-present":
        rows[2]["pets"] = ["entity/pet/owner"]
    elif fault == "wrong-pose":
        for row in rows:
            row["player_action"] = "站立"
    elif fault == "moving":
        rows[2]["player_moving"] = True
    elif fault == "wrong-amount":
        rows[2]["summon"]["hp"] = 91
    elif fault == "not-full":
        rows[-1]["summon"]["hp"] = 99
    else:
        rows[3]["summon"]["hp"] = 89

    # Act
    result = SUBJECT.assess_recovery(rows, 84, 100)

    # Assert
    assert not result["passed"], result
