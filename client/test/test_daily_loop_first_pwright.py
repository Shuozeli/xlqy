"""AAA contracts for the first daily-loop Pwright gate."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

MODULE_PATH = Path(__file__).with_name("daily-loop-first-pwright.py")
SPEC = importlib.util.spec_from_file_location("daily_loop_first_pwright", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def source_objective(progress: int, complete: bool) -> dict:
    return {
        "kind": "kill",
        "target": SUBJECT.TARGET,
        "progress": progress,
        "required": SUBJECT.REQUIRED,
        "complete": complete,
    }


def combat_actions(count: int) -> list[dict]:
    return [
        {
            "command": "clickid",
            "accepted": True,
            "strict_source_approach": True,
            "source_hit_box_approach": True,
            "accepted_seq": index * 2 + 1,
            "killed_seq": index * 2 + 2,
        }
        for index in range(count)
    ]


def evidence() -> dict:
    return {
        "initial_task": None,
        "accepted_task": source_objective(0, False),
        "objective_complete": source_objective(SUBJECT.REQUIRED, True),
        "killed_events": SUBJECT.REQUIRED,
        "combat_actions": combat_actions(SUBJECT.REQUIRED),
        "return_navigation": {
            "command": "walk",
            "destination": [16605, 6309],
            "elapsed_ms": 15_000,
            "provider_visible": True,
            "inside_talk_range": True,
        },
        "before_turn_in": {"gold": 10001, "exp": 31, "numen": 0, "fame": 0},
        "after_turn_in": {"gold": 10041, "exp": 481, "numen": 0, "fame": 0},
        "after_turn_in_task": None,
        "reconnected_task": None,
        "reconnected_currencies": {
            "gold": 10041,
            "exp": 481,
            "numen": 0,
            "fame": 0,
        },
        "dialogue_actions": [
            {"driver": "real-pointer", "target": f"dialogue.choice.{index}"}
            for index in range(7)
        ],
        "sprite_gates": [
            {
                "player_sprite_drawn": True,
                "actor_sprites": {"failed": 0},
                "map_ready": True,
                "failed_textures": 0,
            }
        ],
    }


def test_assessment_accepts_complete_source_lifecycle() -> None:
    # Arrange
    proof = evidence()

    # Act
    result = SUBJECT.assess_daily_loop(proof)

    # Assert
    assert result["passed"] is True
    assert result["reward_delta"] == SUBJECT.EXPECTED_REWARD
    assert all(result["checks"].values())


@pytest.mark.parametrize(
    ("mutation", "field"),
    [
        ("initial-active", "task_absent_initially"),
        ("accept-progress", "source_objectives_accepted_at_zero"),
        ("twenty-nine-kills", "required_real_kills"),
        ("attacknow-bypass", "production_click_path_for_every_kill"),
        ("outside-source-range", "production_click_path_for_every_kill"),
        ("uncorrelated-kill", "accepted_killed_sequence_for_every_kill"),
        ("return-teleport", "production_return_to_provider"),
        ("provider-not-visible", "production_return_to_provider"),
        ("provider-too-far", "production_return_to_provider"),
        ("objective-incomplete", "source_objectives_completed"),
        ("reward-wrong", "turn_in_reward_exact"),
        ("turn-in-retains-task", "task_cleared_after_turn_in"),
        ("reconnect-retains-task", "task_cleared_after_reconnect"),
        ("reconnect-loses-reward", "reward_persisted_after_reconnect"),
        ("synthetic-dialogue", "real_pointer_dialogue"),
        ("broken-sprite", "render_gate_healthy"),
    ],
)
def test_assessment_rejects_false_green_evidence(mutation: str, field: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    if mutation == "initial-active":
        proof["initial_task"] = {"title": SUBJECT.TASK}
    elif mutation == "accept-progress":
        proof["accepted_task"]["progress"] = 1
    elif mutation == "twenty-nine-kills":
        proof["killed_events"] = 29
    elif mutation == "attacknow-bypass":
        proof["combat_actions"][0]["command"] = "attacknow"
    elif mutation == "outside-source-range":
        proof["combat_actions"][0]["source_hit_box_approach"] = False
    elif mutation == "uncorrelated-kill":
        proof["combat_actions"][0]["killed_seq"] = proof["combat_actions"][0][
            "accepted_seq"
        ]
    elif mutation == "return-teleport":
        proof["return_navigation"]["command"] = "debug-relocate"
    elif mutation == "provider-not-visible":
        proof["return_navigation"]["provider_visible"] = False
    elif mutation == "provider-too-far":
        proof["return_navigation"]["inside_talk_range"] = False
    elif mutation == "objective-incomplete":
        proof["objective_complete"]["complete"] = False
    elif mutation == "reward-wrong":
        proof["after_turn_in"]["exp"] -= 1
    elif mutation == "turn-in-retains-task":
        proof["after_turn_in_task"] = {"title": SUBJECT.TASK}
    elif mutation == "reconnect-retains-task":
        proof["reconnected_task"] = {"title": SUBJECT.TASK}
    elif mutation == "reconnect-loses-reward":
        proof["reconnected_currencies"]["gold"] -= 1
    elif mutation == "synthetic-dialogue":
        proof["dialogue_actions"][0]["driver"] = "console"
    elif mutation == "broken-sprite":
        proof["sprite_gates"][0]["actor_sprites"]["failed"] = 1

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess_daily_loop(proof)
    assert error.value.args[0][field] is False


def test_url_targets_fixture_and_dynamic_server() -> None:
    # Arrange
    base = "http://macbook.tailnet:9394/game"

    # Act
    url = SUBJECT.build_url(
        base,
        "ws://macbook.tailnet:15123/ws",
        "http://macbook.tailnet:15123",
    )

    # Assert
    assert "account=daily-loop-account" in url
    assert "password=dev" in url
    assert "ws-url=ws%3A%2F%2Fmacbook.tailnet%3A15123%2Fws" in url
    assert "asset-base=http%3A%2F%2Fmacbook.tailnet%3A15123" in url


def test_land_scroll_waits_for_authoritative_dialogue_before_choosing_region(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    # Arrange
    events: list[tuple[str, str]] = []
    views = iter([{"map": {"name": "杭州城"}}, {"map": {"name": "天台山"}}])

    class Browser:
        def wait(self, expression: str) -> None:
            events.append(("wait", expression))

        def click(self, identifier: str, secondary: bool = False) -> None:
            events.append(("click", identifier))

        def ready(self) -> None:
            events.append(("ready", ""))

    monkeypatch.setattr(SUBJECT, "render", lambda _browser: next(views))
    monkeypatch.setattr(
        SUBJECT,
        "inventory_item",
        lambda _browser, _name: {"index": 1, "quantity": 1, "icon": "scroll-icon"},
    )
    monkeypatch.setattr(
        SUBJECT,
        "open_inventory",
        lambda _browser: events.append(("open", "inventory")),
    )
    monkeypatch.setattr(
        SUBJECT,
        "choose_option",
        lambda _browser, text, _actions: events.append(("choose", text)),
    )
    monkeypatch.setattr(SUBJECT, "sprite_gate", lambda _rendered: {"healthy": True})

    # Act
    result = SUBJECT.travel_with_land_scroll(Browser(), "天台山", [])

    # Assert
    dialogue_wait = next(
        index
        for index, event in enumerate(events)
        if event[0] == "wait" and ".dialogue?.requires_response===true" in event[1]
    )
    region_choice = events.index(("choose", "我要去华东"))
    assert dialogue_wait < region_choice
    assert result["from"] == "杭州城"
    assert result["to"] == "天台山"


@pytest.mark.parametrize(
    ("position", "enemy", "expected"),
    [
        ([100, 100], {"authoritative_world_x": 163, "authoritative_world_y": 131}, True),
        ([100, 100], {"authoritative_world_x": 164, "authoritative_world_y": 131}, False),
        ([100, 100], {"authoritative_world_x": 163, "authoritative_world_y": 132}, False),
    ],
)
def test_source_basic_attack_approach_is_strict(
    position: list[int], enemy: dict, expected: bool
) -> None:
    # Arrange / Act
    inside = SUBJECT.inside_source_basic_attack_approach(position, enemy)

    # Assert
    assert inside is expected


@pytest.mark.parametrize(
    ("position", "enemy", "expected"),
    [
        ([100, 100], {"authoritative_world_x": 166, "authoritative_world_y": 112}, True),
        ([100, 100], {"authoritative_world_x": 227, "authoritative_world_y": 163}, True),
        ([100, 100], {"authoritative_world_x": 228, "authoritative_world_y": 163}, False),
        ([100, 100], {"authoritative_world_x": 227, "authoritative_world_y": 164}, False),
    ],
)
def test_first_swing_is_judged_against_the_source_physical_hit_box(
    position: list[int], enemy: dict, expected: bool
) -> None:
    # Arrange / Act
    inside = SUBJECT.inside_source_physical_hit_box(position, enemy)

    # Assert
    assert inside is expected


@pytest.mark.parametrize(
    ("position", "provider", "expected"),
    [
        ([100, 100], {"authoritative_world_x": 299, "authoritative_world_y": 199}, True),
        ([100, 100], {"authoritative_world_x": 300, "authoritative_world_y": 199}, False),
        ([100, 100], {"authoritative_world_x": 299, "authoritative_world_y": 200}, False),
    ],
)
def test_npc_talk_range_is_strict(
    position: list[int], provider: dict, expected: bool
) -> None:
    # Arrange / Act
    inside = SUBJECT.inside_npc_talk_range(position, provider)

    # Assert
    assert inside is expected


def test_flower_demon_assessment_requires_four_objectives_and_source_travel() -> None:
    # Arrange
    SUBJECT.configure_scenario("flower-demons")
    proof = evidence()
    objectives = [
        {
            "kind": "kill",
            "target": target,
            "progress": 0,
            "required": required,
            "complete": False,
        }
        for target, required in SUBJECT.TARGET_REQUIREMENTS.items()
    ]
    proof["accepted_task"] = objectives
    proof["objective_complete"] = [
        {**entry, "progress": entry["required"], "complete": True}
        for entry in objectives
    ]
    proof["killed_events"] = SUBJECT.REQUIRED
    proof["combat_actions"] = combat_actions(SUBJECT.REQUIRED)
    proof["after_turn_in"]["exp"] = proof["before_turn_in"]["exp"] + 900
    proof["reconnected_currencies"] = proof["after_turn_in"].copy()
    proof["map_travel"] = [
        {
            "driver": "real-pointer",
            "item": "土地卷轴",
            "from": "杭州城",
            "to": "仙霞岭",
            "retained_quantity": 1,
        },
        {
            "driver": "real-pointer",
            "item": "土地卷轴",
            "from": "仙霞岭",
            "to": "杭州城",
            "retained_quantity": 1,
        },
    ]

    try:
        # Act
        result = SUBJECT.assess_daily_loop(proof)

        # Assert
        assert result["passed"] is True
        assert result["reward_delta"]["exp"] == 900
        assert result["checks"]["source_map_travel"] is True
    finally:
        SUBJECT.configure_scenario("blood-butterflies")


def test_flower_demon_assessment_rejects_missing_return_travel() -> None:
    # Arrange
    SUBJECT.configure_scenario("flower-demons")
    proof = evidence()
    objectives = [
        {
            "kind": "kill",
            "target": target,
            "progress": 0,
            "required": required,
            "complete": False,
        }
        for target, required in SUBJECT.TARGET_REQUIREMENTS.items()
    ]
    proof["accepted_task"] = objectives
    proof["objective_complete"] = [
        {**entry, "progress": entry["required"], "complete": True}
        for entry in objectives
    ]
    proof["killed_events"] = SUBJECT.REQUIRED
    proof["combat_actions"] = combat_actions(SUBJECT.REQUIRED)
    proof["after_turn_in"]["exp"] = proof["before_turn_in"]["exp"] + 900
    proof["reconnected_currencies"] = proof["after_turn_in"].copy()
    proof["map_travel"] = [
        {
            "driver": "real-pointer",
            "item": "土地卷轴",
            "from": "杭州城",
            "to": "仙霞岭",
            "retained_quantity": 1,
        }
    ]

    try:
        # Act / Assert
        with pytest.raises(AssertionError) as error:
            SUBJECT.assess_daily_loop(proof)
        assert error.value.args[0]["source_map_travel"] is False
    finally:
        SUBJECT.configure_scenario("blood-butterflies")


@pytest.mark.parametrize(
    ("scenario_name", "combat_map", "expected_reward"),
    [
        (
            "evil-bees",
            "天台山",
            {"gold": 50, "exp": 1350, "numen": 0, "fame": 0},
        ),
        (
            "ant-infestation",
            "天目山",
            {"gold": 50, "exp": 1800, "numen": 0, "fame": 0},
        ),
        (
            "ecological-balance",
            "雁荡山",
            {"gold": 60, "exp": 2250, "numen": 0, "fame": 0},
        ),
        (
            "bandit-eradication",
            "仙霞岭秘道",
            {"gold": 60, "exp": 4500, "numen": 0, "fame": 0},
        ),
    ],
)
def test_multi_target_assessment_requires_source_targets_and_exact_reward(
    scenario_name: str, combat_map: str, expected_reward: dict[str, int]
) -> None:
    # Arrange
    SUBJECT.configure_scenario(scenario_name)
    proof = evidence()
    objectives = [
        {
            "kind": "kill",
            "target": target,
            "progress": 0,
            "required": required,
            "complete": False,
        }
        for target, required in SUBJECT.TARGET_REQUIREMENTS.items()
    ]
    proof["accepted_task"] = objectives
    proof["objective_complete"] = [
        {**entry, "progress": entry["required"], "complete": True}
        for entry in objectives
    ]
    proof["killed_events"] = SUBJECT.REQUIRED
    proof["combat_actions"] = combat_actions(SUBJECT.REQUIRED)
    for currency, delta in SUBJECT.EXPECTED_REWARD.items():
        proof["after_turn_in"][currency] = proof["before_turn_in"][currency] + delta
    proof["reconnected_currencies"] = proof["after_turn_in"].copy()
    proof["map_travel"] = [
        {
            "driver": "real-pointer",
            "item": "土地卷轴",
            "from": "杭州城",
            "to": combat_map,
            "retained_quantity": 1,
        },
        {
            "driver": "real-pointer",
            "item": "土地卷轴",
            "from": combat_map,
            "to": "杭州城",
            "retained_quantity": 1,
        },
    ]

    try:
        # Act
        result = SUBJECT.assess_daily_loop(proof)

        # Assert
        assert result["passed"] is True
        assert result["reward_delta"] == expected_reward
        assert result["checks"]["source_map_travel"] is True
    finally:
        SUBJECT.configure_scenario("blood-butterflies")


def test_combat_batch_uses_a_unique_source_identity_for_every_kill() -> None:
    # Arrange
    target = "影狼"

    # Act
    identities = [SUBJECT.showcase_enemy_id(target, index) for index in range(18)]

    # Assert
    assert len(set(identities)) == 18
    assert identities[0].endswith("/影狼/000")
    assert identities[-1].endswith("/影狼/017")
