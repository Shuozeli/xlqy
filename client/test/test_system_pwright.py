from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

SCRIPT = Path(__file__).with_name("system-pwright.py")
sys.path.insert(0, str(SCRIPT.parent))
SPEC = importlib.util.spec_from_file_location("system_pwright", SCRIPT)
MODULE = importlib.util.module_from_spec(SPEC)
assert SPEC and SPEC.loader
SPEC.loader.exec_module(MODULE)

# The redesigned 系统设置 tabs and the Option.cpp indices each one lists.
TAB_OPTIONS = {
    "display": [7, 5, 22, 15, 9, 8, 11, 10, 6, 24, 12, 13],
    "sound": [3, 4],
    # 25 = 发送错误报告 (SystemOption::ErrorReports), added by eee8fb5dd.
    "game": [2, 1, 16, 17, 21, 14, 18, 19, 20, 0, 23, 25],
    "language": [],
}


def tab_ids(tab: str, options: list[int]) -> list[str]:
    return [f"system.option.{index}" for index in options] + [
        "window.System",
        "window.System.close",
        "system.reset",
        *(f"system.section.{name}" for name in MODULE.TABS),
        *MODULE.SHEET_CONTROLS[tab],
    ]


def valid_inputs() -> tuple[list[dict], list[dict], dict, dict]:
    options = [{"checked": False} for _ in range(26)]
    options[0]["checked"] = True
    options[24]["checked"] = True
    # 发送错误报告 defaults on (eee8fb5dd).
    options[25]["checked"] = True
    checkpoints = [
        {
            "id": f"00-tab-{tab}",
            "system": {"options": options},
            "semantic_ids": tab_ids(tab, indices),
            "overflow": [],
        }
        for tab, indices in TAB_OPTIONS.items()
    ] + [
        {
            "id": "01-minimap-entities-off",
            "effects": {"minimap_visible": True, "minimap_entity_count": 0},
            "semantic_ids": ["hud.minimap.player"],
            "overflow": [],
        },
        {
            "id": "02-minimap-off",
            "effects": {"minimap_visible": False},
            "semantic_ids": [],
            "overflow": [],
        },
        {
            "id": "03-player-overlays-off",
            "effects": {"local_name_visible": False, "local_life_visible": False},
            "overflow": [],
        },
        {"id": "04-move-close-disabled", "open": ["System"], "overflow": []},
        {
            "id": "05-move-closes-system",
            "open": [],
            "player": {"predicted": [20.0, 0.0]},
            "effects": {
                "minimap_visible": True,
                "local_name_visible": True,
                "local_life_visible": True,
            },
            "overflow": [],
        },
        {"id": "06-close-button", "open": [], "overflow": []},
    ]
    targets = [
        "hud.action.system",
        "system.section.sound",
        "system.option.4",
        "system.option.4",
        "system.section.game",
        "system.section.language",
        "system.locale.en",
        "system.locale.zh",
        "system.section.display",
        "system.option.13",
        "system.option.24",
        "system.option.9",
        "system.option.8",
        "system.screen.windowed",
        "system.screen.fullscreen",
        "system.option.8",
        "system.option.9",
        "system.option.24",
        "system.option.13",
        "system.section.game",
        "system.option.21",
        None,
        "system.option.21",
        None,
        "hud.action.system",
        "window.System.close",
    ]
    actions = [
        {
            "driver": "pwright-cdp",
            **({"target": target} if target else {"world_pointer": f"world-{index}"}),
        }
        for index, target in enumerate(targets)
    ]
    gate = {
        "player_sprite": True,
        "actor_failures": 0,
        "map_ready": True,
        "map_texture_failures": 0,
    }
    toggles = {tab: True for tab in MODULE.TABS}
    return checkpoints, actions, gate, toggles


def run(checkpoints, actions, gate, toggles) -> dict:
    return MODULE.assess(
        checkpoints,
        actions,
        gate,
        initial_marker_count=4,
        tab_toggles=toggles,
        moving_start=[0.0, 0.0],
    )


def test_assess_accepts_full_tabbed_system_pointer_journey() -> None:
    # Arrange
    checkpoints, actions, gate, toggles = valid_inputs()

    # Act
    result = run(checkpoints, actions, gate, toggles)

    # Assert
    assert result["passed"] is True
    assert all(result["checks"].values())


def test_assess_rejects_an_option_listed_on_two_tabs() -> None:
    # Arrange: 音效开关 (3) also appears on the 游戏 tab.
    checkpoints, actions, gate, toggles = valid_inputs()
    checkpoints[2]["semantic_ids"].append("system.option.3")

    # Act
    result = run(checkpoints, actions, gate, toggles)

    # Assert
    assert result["passed"] is False
    assert result["checks"]["every_option_on_exactly_one_tab"] is False


def test_assess_rejects_an_option_missing_from_every_tab() -> None:
    # Arrange: 显示小地图 (24) is not drawn anywhere.
    checkpoints, actions, gate, toggles = valid_inputs()
    checkpoints[0]["semantic_ids"].remove("system.option.24")

    # Act
    result = run(checkpoints, actions, gate, toggles)

    # Assert
    assert result["checks"]["every_option_on_exactly_one_tab"] is False


def test_assess_rejects_a_tab_without_a_real_toggle() -> None:
    # Arrange
    checkpoints, actions, gate, toggles = valid_inputs()
    toggles["sound"] = False

    # Act
    result = run(checkpoints, actions, gate, toggles)

    # Assert
    assert result["checks"]["one_option_toggled_on_each_tab"] is False


def test_assess_rejects_world_click_closing_while_move_close_is_disabled() -> None:
    # Arrange
    checkpoints, actions, gate, toggles = valid_inputs()
    next(row for row in checkpoints if row["id"] == "04-move-close-disabled")["open"] = []

    # Act
    result = run(checkpoints, actions, gate, toggles)

    # Assert
    assert result["passed"] is False
    assert result["checks"]["disabled_move_close_keeps_system_open"] is False
