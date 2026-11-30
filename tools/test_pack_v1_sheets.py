"""Tests for the V1 inverse geometry in pack_v1_sheets.py.

    uv run --with pillow --with numpy --with pytest pytest tools/test_pack_v1_sheets.py
"""

import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pack_v1_sheets as pv  # noqa: E402


def forward_v1(cell_rgba: np.ndarray, new_rgb: tuple[int, int, int]) -> Image.Image:
    """Mimic upscale_runner.compose_grid + a 2x slice, recoloured as Gemini 'output'."""
    frame = Image.fromarray(cell_rgba, "RGBA")
    frame = frame.crop(frame.getbbox())
    left, top, fit_w, fit_h = pv.fit_rect(frame.width, frame.height)
    scaled = frame.resize((fit_w, fit_h), Image.NEAREST)
    painted = np.asarray(scaled).copy()
    painted[painted[..., 3] > 0, :3] = new_rgb
    grid = Image.new("RGBA", (128, 128), (255, 255, 255, 255))
    grid.alpha_composite(Image.fromarray(painted, "RGBA"), (left, top))
    return grid.convert("RGB").resize((256, 256), Image.NEAREST)


def synthetic_cell() -> np.ndarray:
    cell = np.zeros((60, 80, 4), np.uint8)
    cell[20:50, 30:45] = (10, 20, 30, 255)  # solid body at an offset
    cell[50:52, 28:47] = (0, 0, 0, 96)  # translucent shadow row
    return cell


def test_fit_rect_matches_compose_grid_fit():
    # Arrange
    width, height = 30, 15

    # Act
    rect = pv.fit_rect(width, height)

    # Assert: r = min(116/30, 116/15, 4) = 3.866..; 30*r = 116, 15*r = 58
    assert rect == (6, 35, 116, 58)


def test_restore_frame_takes_v1_rgb_for_solid_pixels_only():
    # Arrange
    cell = synthetic_cell()
    v1 = forward_v1(cell, (200, 40, 40))

    # Act
    out, nonwhite = pv.restore_frame(cell, v1)

    # Assert
    assert np.array_equal(out[..., 3], cell[..., 3])
    body = out[22:48, 32:43, :3].reshape(-1, 3)
    assert np.abs(body.astype(int) - (200, 40, 40)).max() <= 2
    assert np.array_equal(out[50:52, 28:47], cell[50:52, 28:47])
    visible = cell[..., 3] > 0
    assert (visible & nonwhite).sum() / (visible | nonwhite).sum() > 0.85


def test_restore_frame_leaves_empty_cell_unchanged():
    # Arrange
    cell = np.zeros((10, 10, 4), np.uint8)

    # Act
    out, nonwhite = pv.restore_frame(cell, Image.new("RGB", (256, 256), "white"))

    # Assert
    assert np.array_equal(out, cell) and not nonwhite.any()


def grouping_fixture():
    # Characters A and B share one source image (enemy + summon copies of it);
    # C is unrelated; D owns a single sheet.
    characters = {
        ("enemies", "A"): ["e/a_stand.png", "e/a_die.png"],
        ("summons", "B"): ["s/b_stand.png", "s/b_die.png"],
        ("pets", "C"): ["p/c_stand.png"],
        ("npcs", "D"): ["n/d.png"],
    }
    digests = {
        "e/a_stand.png": "d1",
        "e/a_die.png": "d2",
        "s/b_stand.png": "d1",
        "s/b_die.png": "d3",
        "p/c_stand.png": "d4",
        "n/d.png": None,
    }
    return characters, digests


def test_group_sheets_links_characters_through_shared_digests():
    # Arrange
    characters, digests = grouping_fixture()

    # Act
    groups = pv.group_sheets(characters, digests)

    # Assert
    assert groups == [
        ["e/a_die.png", "e/a_stand.png", "s/b_die.png", "s/b_stand.png"],
        ["n/d.png"],
        ["p/c_stand.png"],
    ]


def test_packable_groups_is_all_or_nothing_across_linked_characters():
    # Arrange: only B's death sheet fails, which must also keep A original.
    characters, digests = grouping_fixture()
    groups = pv.group_sheets(characters, digests)
    ok = {sheet: sheet != "s/b_die.png" for sheet in digests}

    # Act
    packable = pv.packable_groups(groups, ok)

    # Assert
    assert packable == {"p/c_stand.png", "n/d.png"}


def test_user_conflict_refuses_a_sheet_whose_users_disagree_on_digest():
    # Arrange
    entry = dict(digest="d1", frame_width=320, frame_height=240, frames_per_direction=10)
    other = dict(frame_width=320, frame_height=240, frames_per_direction=10)

    # Act
    reason = pv.user_conflict(entry, "d2", other)

    # Assert
    assert reason is not None and "digest" in reason


def test_user_conflict_refuses_a_sheet_whose_users_disagree_on_geometry():
    # Arrange
    entry = dict(digest="d1", frame_width=640, frame_height=480, frames_per_direction=10)
    other = dict(frame_width=320, frame_height=240, frames_per_direction=10)

    # Act
    reason = pv.user_conflict(entry, "d1", other)

    # Assert
    assert reason is not None and "frame_width" in reason


def test_user_conflict_accepts_identical_users():
    # Arrange
    entry = dict(digest="d1", frame_width=320, frame_height=240, frames_per_direction=10)

    # Act
    reason = pv.user_conflict(entry, "d1", dict(entry))

    # Assert
    assert reason is None
