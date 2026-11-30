"""AAA contract tests for the eight-page Assistant Chrome gate."""

from __future__ import annotations

import importlib.util
from pathlib import Path
from urllib.parse import parse_qs, urlparse

import assistant_source_form as SOURCE_FORM
import pytest

MODULE_PATH = Path(__file__).with_name("assistant-page-matrix-pwright.py")
SPEC = importlib.util.spec_from_file_location(
    "assistant_page_matrix_pwright", MODULE_PATH
)
assert SPEC is not None and SPEC.loader is not None
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


def test_auto_login_url_matches_the_seeded_production_fixture() -> None:
    # Arrange
    base_url = "http://macbook.example:9391/build/"
    backend_url = "http://macbook.example:54321"
    ws_url = "ws://macbook.example:54321/ws"

    # Act
    url = MODULE.build_auto_login_url(
        base_url,
        backend_url,
        ws_url,
        "browser-hud-account",
        "dev",
        "助手甲",
    )
    parsed = urlparse(url)
    query = parse_qs(parsed.query)

    # Assert
    assert parsed.path == "/build/"
    assert query == {
        "asset-base": [backend_url],
        "account": ["browser-hud-account"],
        "password": ["dev"],
        "char": ["助手甲"],
        "debug-simulation": ["1"],
        "ws-url": [ws_url],
        "server-http-base": [backend_url],
    }


def node(
    identifier: str, *, visible: bool = True, interaction: str = "typed_ui_event"
) -> dict:
    return {
        "id": identifier,
        "visible": visible,
        "rect": {"x": 1, "y": 2, "width": 3, "height": 4},
        "interaction": interaction,
        "paint": [{"kind": "text", "value": identifier}],
    }


def test_validate_controls_returns_stable_evidence_for_enabled_and_source_disabled_rows() -> (
    None
):
    # Arrange
    nodes = [node("enabled"), node("source-noop", interaction="disabled")]

    # Act
    rows = MODULE.validate_controls(
        nodes, ("enabled", "source-noop"), frozenset({"source-noop"})
    )

    # Assert
    assert [row["id"] for row in rows] == ["enabled", "source-noop"]
    assert rows[0]["text"] == ["enabled"]


@pytest.mark.parametrize(
    ("nodes", "required", "message"),
    [
        ([], ("missing",), "expected exactly one"),
        ([node("duplicate"), node("duplicate")], ("duplicate",), "exactly one"),
        ([node("hidden", visible=False)], ("hidden",), "not visibly targetable"),
        (
            [node("disabled", interaction="disabled")],
            ("disabled",),
            "unexpectedly disabled",
        ),
    ],
)
def test_validate_controls_rejects_incomplete_or_inert_browser_evidence(
    nodes: list[dict], required: tuple[str, ...], message: str
) -> None:
    # Arrange / Act / Assert
    with pytest.raises(AssertionError, match=message):
        MODULE.validate_controls(nodes, required, frozenset())


def test_page_contract_keeps_all_eight_original_tabs() -> None:
    # Arrange / Act
    titles = [page[0] for page in MODULE.PAGES]

    # Assert
    assert titles == [
        "基本设置",
        "技能助手",
        "物品助手",
        "保护助手",
        "聊天助手",
        "任务助手",
        "过滤助手",
        "助手统计",
    ]


def skill_toggle(group: str, index: int, *, height: int = 1_700) -> dict:
    return {
        "id": f"assistant.skill.{group}.{index}.toggle",
        "rect": {
            "x": 2_400,
            "y": (2_300 if group == "attack" else 19_500) + index * 2_400,
            "width": 8_100,
            "height": height,
        },
    }


def test_skill_geometry_accepts_ten_non_overlapping_dfm_checkboxes() -> None:
    # Arrange
    controls = [skill_toggle("attack", index) for index in range(6)] + [
        skill_toggle("buff", index) for index in range(4)
    ]

    # Act
    evidence = MODULE.validate_skill_checkbox_geometry(controls)

    # Assert
    assert evidence == {
        "checkbox_count": 10,
        "dfm_size": {"width": 81, "height": 17},
        "non_overlapping": True,
    }


@pytest.mark.parametrize(
    ("fault", "message"),
    [("wrapped", "81x17"), ("overlap", "overlap"), ("missing", "ten source")],
)
def test_skill_geometry_rejects_wrapping_overlap_or_missing_rows(
    fault: str, message: str
) -> None:
    # Arrange
    controls = [skill_toggle("attack", index) for index in range(6)] + [
        skill_toggle("buff", index) for index in range(4)
    ]
    if fault == "wrapped":
        controls[0]["rect"]["height"] = 3_241
    elif fault == "overlap":
        controls[1]["rect"]["y"] = controls[0]["rect"]["y"] + 1_600
    else:
        controls.pop()

    # Act / Assert
    with pytest.raises(AssertionError, match=message):
        MODULE.validate_skill_checkbox_geometry(controls)


def test_fixed_checkbox_height_accepts_source_sized_controls() -> None:
    # Arrange
    controls = [
        {
            "id": "assistant.efficiency.enabled",
            "rect": {"height": 1_700, "width": 6_500},
        },
        {
            "id": "assistant.statistics.autosave",
            "rect": {"height": 1_700, "width": 13_700},
        },
        {
            "id": "assistant.activity.4.toggle",
            "rect": {"height": 1_700, "width": 8_100},
        },
    ]

    # Act
    evidence = MODULE.validate_fixed_checkbox_heights(controls)

    # Assert
    assert evidence == {
        "checkbox_count": 3,
        "source_height": 17,
        "source_width_count": 3,
    }


def test_fixed_checkbox_height_rejects_wrapped_source_control() -> None:
    # Arrange
    controls = [
        {
            "id": "assistant.efficiency.enabled",
            "rect": {"height": 3_241, "width": 6_500},
        }
    ]

    # Act / Assert
    with pytest.raises(AssertionError, match="fixed 17 px"):
        MODULE.validate_fixed_checkbox_heights(controls)


def test_fixed_checkbox_width_rejects_dfm_drift() -> None:
    # Arrange
    controls = [
        {
            "id": "assistant.escape.green.enabled",
            "rect": {"height": 1_700, "width": 9_700},
        }
    ]

    # Act / Assert
    with pytest.raises(AssertionError, match="fixed 92 px"):
        MODULE.validate_fixed_checkbox_heights(controls)


def test_fixed_selector_geometry_accepts_distinct_source_widths() -> None:
    # Arrange
    controls = [
        {
            "id": "assistant.skill.attack.0.select",
            "rect": {"width": 9_000, "height": 2_000},
        },
        {
            "id": "assistant.skill.buff.0.select",
            "rect": {"width": 8_900, "height": 2_000},
        },
        {
            "id": "assistant.items.container",
            "rect": {"width": 11_300, "height": 2_000},
        },
        {
            "id": "assistant.chat.channel",
            "rect": {"width": 8_100, "height": 2_000},
        },
    ]

    # Act
    evidence = MODULE.validate_fixed_selector_geometry(controls)

    # Assert
    assert evidence == {"selector_count": 4, "source_height": 20}


def test_fixed_selector_edge_gate_covers_every_dfm_selector_in_the_page_matrix() -> (
    None
):
    # Arrange / Act
    required = {
        identifier for _, controls, _ in MODULE.PAGES for identifier in controls
    }

    # Assert
    assert len(MODULE.FIXED_SELECTOR_CHOICES) == 15
    assert set(MODULE.FIXED_SELECTOR_CHOICES) <= required


def test_editable_selector_geometry_accepts_adjacent_source_editor_and_arrow() -> None:
    # Arrange
    nodes = [
        {
            "id": "assistant.medicine.life.item",
            "rect": {"x": 10_000, "y": 20_000, "width": 5_701, "height": 2_025},
        },
        {
            "id": "assistant.medicine.life.item.choices",
            "rect": {"x": 15_700, "y": 20_000, "width": 1_600, "height": 2_000},
        },
    ]

    # Act
    evidence = MODULE.validate_editable_selector_geometry(nodes)

    # Assert
    assert evidence == {
        "selector_count": 1,
        "source_height": 20,
        "arrow_width": 16,
    }


@pytest.mark.parametrize("fault", ["intrinsic-height", "missing-arrow", "gap"])
def test_editable_selector_geometry_rejects_inert_or_disconnected_arrow(
    fault: str,
) -> None:
    # Arrange
    nodes = [
        {
            "id": "assistant.chat.interval",
            "rect": {"x": 1_000, "y": 2_000, "width": 6_500, "height": 2_000},
        },
        {
            "id": "assistant.chat.interval.choices",
            "rect": {"x": 7_500, "y": 2_000, "width": 1_600, "height": 2_000},
        },
    ]
    if fault == "intrinsic-height":
        nodes[1]["rect"]["height"] = 1_823
    elif fault == "missing-arrow":
        nodes.pop()
    else:
        nodes[1]["rect"]["x"] += 100

    # Act / Assert
    with pytest.raises(AssertionError, match="editable selector|adjacent editor"):
        MODULE.validate_editable_selector_geometry(nodes)


def test_editable_selector_edge_gate_covers_every_deterministic_source_combo() -> None:
    # Arrange / Act
    required = {
        identifier for _, controls, _ in MODULE.PAGES for identifier in controls
    }

    # Assert
    assert len(MODULE.EDITABLE_SELECTOR_WIDTHS) == 28
    assert len(MODULE.EDITABLE_SELECTOR_CHOICES) == 24
    assert set(MODULE.EDITABLE_SELECTOR_WIDTHS) <= required
    assert set(MODULE.EDITABLE_SELECTOR_CHOICES) <= required


def test_browser_character_name_is_source_valid_and_account_specific() -> None:
    # Arrange / Act
    name = MODULE.source_character_name("pwfc2703")

    # Assert: two GBK source characters plus four ASCII bytes stay well inside
    # the source 16-byte limit and avoid an English word prefix.
    assert name == "矩阵2703"
    assert len(name.encode("gbk")) == 8


def test_all_deterministic_editable_catalogues_match_the_source_lists() -> None:
    # Arrange / Act
    catalogues = MODULE.EDITABLE_SELECTOR_CATALOGUES

    # Assert
    assert len(catalogues) == 24
    assert catalogues["assistant.skill.attack.0.interval"] == [
        str(value) for value in range(1, 11)
    ]
    assert catalogues["assistant.skill.buff.0.interval"] == [
        str(value) for value in range(100, 601, 100)
    ]
    assert catalogues["assistant.skill.buff.3.interval"] == [
        str(value) for value in range(100, 601, 100)
    ]
    assert catalogues["assistant.medicine.life.threshold"] == [
        str(value) for value in range(10, 91, 10)
    ]
    assert catalogues["assistant.medicine.life.interval"] == [
        str(value) for value in range(2, 11)
    ]
    assert catalogues["assistant.meditation.pet-life.threshold"] == [
        str(value) for value in range(10, 91, 10)
    ]
    assert catalogues["assistant.efficiency.interval"] == [
        str(value) for value in (10, 20, 30, 60, 90, 120, 180, 300)
    ]
    assert catalogues["assistant.chat.interval"] == [
        str(value) for value in (10, 20, 30, 40, 50, 60, 100, 200, 300, 500)
    ]
    assert set(catalogues) == set(MODULE.EDITABLE_SELECTOR_CHOICES)


@pytest.mark.parametrize(("dimension", "value"), [("height", 1_823), ("width", 9_000)])
def test_fixed_selector_geometry_rejects_intrinsic_or_wrong_group_size(
    dimension: str, value: int
) -> None:
    # Arrange
    rect = {"width": 8_900, "height": 2_000}
    rect[dimension] = value
    controls = [{"id": "assistant.skill.buff.0.select", "rect": rect}]

    # Act / Assert
    with pytest.raises(AssertionError, match="fixed 89x20"):
        MODULE.validate_fixed_selector_geometry(controls)


def test_footer_geometry_requires_full_dfm_hit_targets() -> None:
    # Arrange
    expected = SOURCE_FORM.load_source_footer_geometry()
    nodes = [
        {
            "id": identifier,
            "visible": True,
            "rect": geometry,
        }
        for identifier, geometry in expected.items()
    ]

    # Act
    result = MODULE.validate_footer_geometry(nodes)

    # Assert
    assert result["source_exact"] is True
    assert result["source_relative_positions"] is True
    nodes[0]["rect"]["width"] = 400
    with pytest.raises(AssertionError, match="expected DFM 75x25"):
        MODULE.validate_footer_geometry(nodes)


def test_footer_geometry_rejects_declarative_relative_position_drift() -> None:
    # Arrange
    nodes = [
        {"id": identifier, "visible": True, "rect": geometry.copy()}
        for identifier, geometry in SOURCE_FORM.load_source_footer_geometry().items()
    ]
    nodes[0]["rect"]["x"] += 100

    # Act / Assert
    with pytest.raises(AssertionError, match="relative DFM position"):
        MODULE.validate_footer_geometry(nodes)


def test_footer_geometry_is_loaded_from_original_declaration() -> None:
    # Arrange / Act
    expected = SOURCE_FORM.load_source_footer_geometry()

    # Assert
    assert expected == {
        "assistant.save": {
            "x": 27_000,
            "y": 33_600,
            "width": 7_500,
            "height": 2_500,
        },
        "assistant.close": {
            "x": 35_000,
            "y": 33_600,
            "width": 7_500,
            "height": 2_500,
        },
        "assistant.start": {
            "x": 800,
            "y": 34_000,
            "width": 22_500,
            "height": 1_700,
        },
    }


def composite_nodes(
    *, missing: str | None = None, bad_width: str | None = None
) -> list[dict]:
    nodes = []
    for group, width in (("medicine", 377), ("meditation", 201)):
        for key in ("life", "thew", "mana", "pet-life"):
            identifier = f"assistant.{group}.{key}.enabled.source"
            if identifier == missing:
                continue
            nodes.append(
                {
                    "id": identifier,
                    "visible": True,
                    "rect": {
                        "width": (width + (1 if identifier == bad_width else 0)) * 100,
                        "height": 1_700,
                    },
                }
            )
    return nodes


def test_composite_checkbox_geometry_accepts_all_eight_dfm_controls() -> None:
    # Arrange
    nodes = composite_nodes()

    # Act
    evidence = MODULE.validate_composite_checkbox_geometry(nodes)

    # Assert
    assert evidence == {
        "checkbox_count": 8,
        "medicine_width": 377,
        "meditation_width": 201,
    }


@pytest.mark.parametrize("fault", ["missing", "width"])
def test_composite_checkbox_geometry_rejects_incomplete_or_drifted_source(
    fault: str,
) -> None:
    # Arrange
    identifier = "assistant.meditation.life.enabled.source"
    nodes = composite_nodes(
        missing=identifier if fault == "missing" else None,
        bad_width=identifier if fault == "width" else None,
    )

    # Act / Assert
    with pytest.raises(AssertionError, match="expected"):
        MODULE.validate_composite_checkbox_geometry(nodes)
