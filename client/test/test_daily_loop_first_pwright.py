"""AAA contracts for the shared Pwright helpers."""

from __future__ import annotations

import importlib.util
from pathlib import Path

import pytest

MODULE_PATH = Path(__file__).with_name("daily-loop-first-pwright.py")
SPEC = importlib.util.spec_from_file_location("daily_loop_first_pwright", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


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


def test_combat_batch_uses_a_unique_source_identity_for_every_kill() -> None:
    # Arrange
    target = "影狼"

    # Act
    identities = [SUBJECT.showcase_enemy_id(target, index) for index in range(18)]

    # Assert
    assert len(set(identities)) == 18
    assert identities[0].endswith("/影狼/000")
    assert identities[-1].endswith("/影狼/017")
