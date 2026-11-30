"""AAA false-green contracts for Assistant task navigation evidence."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("assistant-task-navigation-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_task_navigation_pwright", PATH)
assert SPEC is not None and SPEC.loader is not None
SUBJECT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SUBJECT)


def evidence() -> dict:
    return {
        "task_rows": 4,
        "npc_rows": 12,
        "refresh": {"navigate_disabled": True},
        "selection": {
            "row_id": "assistant.tasks.npc.0",
            "npc_name": "铁铺掌柜",
            "navigate_enabled": True,
        },
        "pointer_actions": [
            {"driver": "real-pointer", "target": "hud.assistant-toggle"},
            {"driver": "real-pointer", "target": "assistant.tab.任务助手"},
            {"driver": "real-pointer", "target": "assistant.tasks.npc.0"},
            {"driver": "real-pointer", "target": "assistant.tasks.refresh"},
            {"driver": "real-pointer", "target": "assistant.tasks.npc.0"},
            {"driver": "real-pointer", "target": "assistant.tasks.navigate"},
        ],
        "navigation": {
            "row_id": "assistant.tasks.npc.0",
            "npc_name": "铁铺掌柜",
            "start": [100, 100],
            "destination": [400, 100],
            "finish": [132, 100],
            "elapsed_ms": 500,
        },
        "sprite_gates": [
            {
                "player_sprite_drawn": True,
                "map_ready": True,
                "map_failed_textures": 0,
                "actor_sprites": {"failed": 0},
                "unavailable_actors": [],
            }
        ],
    }


def test_assessment_accepts_source_pointer_navigation_with_real_motion() -> None:
    # Arrange
    proof = evidence()

    # Act
    checks = SUBJECT.assess(proof)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutation", "field"),
    [
        ("no-tasks", "source_task_rows_present"),
        ("no-npcs", "source_npc_rows_present"),
        ("refresh-retains-selection", "refresh_clears_selection"),
        ("selection-disabled", "selection_enables_navigation"),
        ("console-click", "real_pointer_source_sequence"),
        ("wrong-sequence", "real_pointer_source_sequence"),
        ("blank-name", "selected_named_npc"),
        ("near-destination", "production_destination_distinct"),
        ("no-motion", "production_motion_progress"),
        ("broken-sprite", "render_gate_healthy"),
    ],
)
def test_assessment_rejects_false_green_evidence(mutation: str, field: str) -> None:
    # Arrange
    proof = copy.deepcopy(evidence())
    if mutation == "no-tasks":
        proof["task_rows"] = 0
    elif mutation == "no-npcs":
        proof["npc_rows"] = 0
    elif mutation == "refresh-retains-selection":
        proof["refresh"]["navigate_disabled"] = False
    elif mutation == "selection-disabled":
        proof["selection"]["navigate_enabled"] = False
    elif mutation == "console-click":
        proof["pointer_actions"][0]["driver"] = "console"
    elif mutation == "wrong-sequence":
        proof["pointer_actions"][3]["target"] = "assistant.tasks.navigate"
    elif mutation == "blank-name":
        proof["navigation"]["npc_name"] = "  "
    elif mutation == "near-destination":
        proof["navigation"]["destination"] = [150, 100]
    elif mutation == "no-motion":
        proof["navigation"]["finish"] = proof["navigation"]["start"]
    elif mutation == "broken-sprite":
        proof["sprite_gates"][0]["actor_sprites"]["failed"] = 1

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        SUBJECT.assess(proof)
    assert error.value.args[0][field] is False


def test_url_targets_isolated_fixture_and_dynamic_backend() -> None:
    # Arrange
    base = "http://macbook.tailnet:9394/game"

    # Act
    url = SUBJECT.build_url(
        base,
        "http://macbook.tailnet:15123",
        "ws://macbook.tailnet:15123/ws",
    )

    # Assert
    assert "account=assistant-task-account" in url
    assert "password=dev" in url
    assert "asset-base=http%3A%2F%2Fmacbook.tailnet%3A15123" in url
    assert "ws-url=ws%3A%2F%2Fmacbook.tailnet%3A15123%2Fws" in url
