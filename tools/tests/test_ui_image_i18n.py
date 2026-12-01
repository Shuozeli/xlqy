"""Tests for tools/i18n/images (UI images with baked Chinese, i18n Phase 3).

    uv run --with pytest --with numpy --with opencv-python-headless --with pillow \
        pytest tools/tests/test_ui_image_i18n.py
"""

import json
import os
import sys
from pathlib import Path

import numpy as np
import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/i18n/images"))

import build_ui_image_i18n as build  # noqa: E402
import spec  # noqa: E402


def test_song12_ascii_glyphs_use_six_pixel_cells():
    # Arrange
    font = build.Song12()

    # Act
    mask = font.mask("Ab")

    # Assert
    assert mask.shape == (12, 18)
    assert mask[:, :6].any() and mask[:, 6:12].any()
    assert not mask[:, 12:].any()


def test_wrap_matches_the_client_rule():
    # Arrange
    text = "Wood feeds Fire, Fire makes Earth"

    # Act
    lines = build.wrap(text, 12)

    # Assert (client/src/screen_ui/image_locale_tests.rs has the same case)
    assert lines == ["Wood feeds", "Fire, Fire", "makes Earth"]


def test_glyph_colour_is_the_cluster_farthest_from_the_background():
    # Arrange: cream fill, black outline, teal band.
    bg = np.array([30, 98, 129])
    pix = np.array([[226, 214, 184]] * 30 + [[0, 0, 0]] * 40)

    # Act
    colour = build.glyph_colour(pix, bg)

    # Assert
    assert list(colour) == [226, 214, 184]


def test_fill_rect_removes_text_from_a_vertical_gradient():
    # Arrange: a band whose rows go from 40 to 140, with a white "glyph".
    rgba = np.zeros((20, 30, 4), np.uint8)
    for y in range(20):
        rgba[y, :, :3] = 40 + 5 * y
    rgba[:, :, 3] = 255
    rgba[8:12, 10:20, :3] = 255

    # Act
    method, out = build.fill_rect(rgba, [9, 7, 12, 6])

    # Assert
    assert method in ("vertical", "telea")
    assert np.abs(out[8:12, 10:20, 0].astype(int) - (40 + 5 * np.arange(8, 12))[:, None]).max() <= 1


def test_grow_slot_stops_at_a_frame_line():
    # Arrange: plain band, a frame line at x = 5, glyphs at 10..20.
    rgb = np.full((20, 40, 3), 60, np.uint8)
    rgb[:, 5] = 250
    bg = np.array([60, 60, 60])

    # Act
    slot = build.grow_slot(rgb, [10, 5, 10, 10], bg, [], "plain", "right", max_grow=40)

    # Assert
    assert slot == [6, 5, 16, 10]


def test_map_name_shortens_glossary_names_to_the_budget():
    # Arrange
    index = {"武夷山": [("glossary", "Wuyi Mountain")], "太湖": [("glossary", "Lake Tai")]}

    # Act
    names = [build.map_name(index, "武夷山", 13), build.map_name(index, "武夷山", 8),
             build.map_name(index, "武夷山", 4), build.map_name(index, "太湖", 3)]

    # Assert
    assert names == ["Wuyi Mountain", "Mt. Wuyi", "Wuyi", "Tai"]


def test_every_curated_image_exists_and_boxes_fit():
    # Arrange
    if not (ROOT / "assets").exists() and os.environ.get("XLQY_REQUIRE_PRIVATE_INPUTS") != "1":
        pytest.skip("private input not checked out: assets/ui")
    items = spec.IMAGES.items()

    # Act
    problems = []
    for rel, item in items:
        path = ROOT / "assets/ui" / rel
        if not path.is_file():
            problems.append(f"missing {rel}")
            continue
        from PIL import Image
        w, h = Image.open(path).size
        for entry in item["labels"]:
            x, y, bw, bh = entry[1]
            if x < 0 or y < 0 or x + bw > w or y + bh > h:
                problems.append(f"{rel}: box {entry[1]} outside {w}x{h}")

    # Assert
    assert not problems, problems


def test_declaration_is_reproducible_from_the_spec():
    # Arrange
    decl = json.loads((ROOT / "data/i18n/images/en.json").read_text())

    # Act
    declared = {i["source"][len("ui/"):]: len(i["labels"]) for i in decl["images"]}

    # Assert: every curated image is declared with all of its labels, and
    # every flagged image without a translation has a recorded reason.
    assert declared == {rel: len(item["labels"]) for rel, item in spec.IMAGES.items()}
    assert {e["source"] for e in decl["left"]} == set(spec.LEFT)
    assert all(e["reason"] for e in decl["left"])
