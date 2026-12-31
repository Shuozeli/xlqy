"""AAA false-green contracts for the Pwright monster-siege gate."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("monster-siege-pwright.py")
SPEC = importlib.util.spec_from_file_location("monster_siege_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def evidence() -> dict:
    rewards = {
        name: {
            "delta": copy.deepcopy(expected),
            "expected": copy.deepcopy(expected),
            "enemy": {"name": name, "rendered_as": "sprite"},
        }
        for name, expected in SUBJECT.REWARDS.items()
    }
    proof = {
        "team": {
            "leader": {"members": 2, "leader": "攻城队长"},
            "member": {"members": 2, "leader": "攻城队长"},
        },
        "waves": [
            {
                "counts": {"鬼兵头目": 1, "鬼兵精锐": 9},
                "chat": ["『怪物攻城』活动开始", "杭州城北门出现大批鬼王精锐"],
            },
            {
                "counts": {"鬼兵头目": 1, "鬼兵精锐": 9},
                "chat": ["幽冥鬼王分身带领援兵出现在杭州城外"],
            },
        ],
        "rewards": rewards,
        "proxies": [
            {"dialogue": {"text": "幽冥鬼王！哪里跑！！"}},
            {"dialogue": {"text": "杀！！"}},
        ],
        "pointer_actions": [
            {"driver": "real-pointer", "target": f"control.{index}"}
            for index in range(6)
        ],
    }
    for name, reward in rewards.items():
        reward["chat"] = [f"打败{name}"]
    return proof


def test_assessment_accepts_complete_multiplayer_source_flow() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("position", "enemy", "expected"),
    [
        ([100, 100], {"authoritative_world_x": 163, "authoritative_world_y": 131}, True),
        ([100, 100], {"authoritative_world_x": 164, "authoritative_world_y": 131}, False),
        ([100, 100], {"authoritative_world_x": 163, "authoritative_world_y": 132}, False),
    ],
)
def test_source_basic_attack_approach_uses_strict_original_client_threshold(
    position: list[int], enemy: dict, expected: bool
) -> None:
    # Arrange / Act
    result = SUBJECT.inside_source_basic_attack_approach(position, enemy)

    # Assert
    assert result is expected


@pytest.mark.parametrize(
    ("mutation", "field"),
    [
        ("solo", "two_player_team"),
        ("first-wave-short", "first_wave_exact"),
        ("second-wave-short", "second_wave_exact"),
        ("scheduled-chat-missing", "scheduled_chat_exact"),
        ("reward-wrong", "three_rewards_exact"),
        ("reward-chat-missing", "three_reward_notices"),
        ("dialogue-wrong", "proxy_dialogues_exact"),
        ("sprite-missing", "all_combat_actors_sprites"),
        ("synthetic-ui", "real_pointer_social_and_dialogue"),
    ],
)
def test_assessment_rejects_false_green_evidence(mutation: str, field: str) -> None:
    # Arrange
    proof = evidence()
    if mutation == "solo":
        proof["team"]["member"]["members"] = 1
    elif mutation == "first-wave-short":
        proof["waves"][0]["counts"]["鬼兵精锐"] = 8
    elif mutation == "second-wave-short":
        proof["waves"][1]["counts"]["鬼兵头目"] = 0
    elif mutation == "scheduled-chat-missing":
        proof["waves"][1]["chat"] = []
    elif mutation == "reward-wrong":
        proof["rewards"]["鬼王分身"]["delta"]["leader"]["exp"] -= 1
    elif mutation == "reward-chat-missing":
        proof["rewards"]["鬼王分身"]["chat"] = []
    elif mutation == "dialogue-wrong":
        proof["proxies"][0]["dialogue"]["text"] = "错误台词"
    elif mutation == "sprite-missing":
        proof["rewards"]["鬼王刀兵"]["enemy"]["rendered_as"] = "fallback"
    elif mutation == "synthetic-ui":
        proof["pointer_actions"][0]["driver"] = "console"

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(proof)
    assert error.value.args[0][field] is False


@pytest.mark.parametrize(
    ("position", "enemy", "expected"),
    [
        ([20032, 5152], {"authoritative_world_x": 20042, "authoritative_world_y": 5192}, True),
        ([100, 100], {"authoritative_world_x": 228, "authoritative_world_y": 164}, True),
        ([100, 100], {"authoritative_world_x": 229, "authoritative_world_y": 164}, False),
        ([100, 100], {"authoritative_world_x": 228, "authoritative_world_y": 165}, False),
    ],
)
def test_stand_and_swing_attack_stays_inside_the_physical_hit_rectangle(
    position: list[int], enemy: dict, expected: bool
) -> None:
    # Arrange / Act
    result = SUBJECT.inside_source_physical_hit_range(position, enemy)

    # Assert
    assert result is expected


def test_recycled_numen_counts_only_the_piece_of_this_monster() -> None:
    # Arrange
    chat = [
        "【自动回收】击杀「鬼王刀兵」掉落装备已回收，获得 1 银 20 钱、10 元神。宝器及以下的装备默认自动回收",
        "【自动回收】击杀「鬼兵头目」掉落装备已回收，获得 120 钱、1 元神",
        "你得到了1002元神",
    ]

    # Act
    paid = {name: SUBJECT.recycled_numen(chat, name) for name in ("鬼王刀兵", "鬼兵头目", "鬼王分身")}

    # Assert
    assert paid == {"鬼王刀兵": 10, "鬼兵头目": 1, "鬼王分身": 0}
