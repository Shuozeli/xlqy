import json
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import art_sets  # noqa: E402


def webp(root: Path, name: str, width: int, height: int) -> None:
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    sides = b"".join((side - 1).to_bytes(3, "little") for side in (width, height))
    path.write_bytes(b"RIFF\0\0\0\0WEBPVP8X" + bytes(8) + sides)


def picture(root: Path, name: str, width: int, height: int, mark: bytes = b"") -> None:
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    size = width.to_bytes(4, "big") + height.to_bytes(4, "big")
    path.write_bytes(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" + size + mark)


def test_a_picture_with_two_versions_is_there_twice(tmp_path):
    # Arrange: one enlarged picture, one that is the same, one only 3.0 has.
    original, enlarged, out = tmp_path / "a", tmp_path / "b", tmp_path / "c"
    picture(original, "ui/x/panel.png", 30, 20)
    picture(enlarged, "ui/x/panel.png", 120, 80)
    for root in (original, enlarged):
        picture(root, "items/same.png", 32, 32)
    picture(enlarged, "items/v3/new.png", 64, 64)
    picture(out, "ui/x/panel.png", 120, 80)

    # Act
    names = art_sets.build(original, enlarged, out)

    # Assert
    assert names == ["ui/x/panel.png"]
    assert art_sets.picture_size(out / "ui/x/panel.png") == (30, 20)
    assert art_sets.picture_size(out / "hd/ui/x/panel.png") == (120, 80)
    assert not (out / "hd/items").exists()


def test_a_file_shared_with_the_enlarged_set_is_replaced_not_written_to(tmp_path):
    # Arrange: --out was made with hard links to the enlarged set.
    original, enlarged, out = tmp_path / "a", tmp_path / "b", tmp_path / "c"
    picture(original, "ui/panel.png", 30, 20)
    picture(enlarged, "ui/panel.png", 120, 80)
    (out / "ui").mkdir(parents=True)
    (out / "ui/panel.png").hardlink_to(enlarged / "ui/panel.png")

    # Act
    art_sets.build(original, enlarged, out)

    # Assert
    assert art_sets.picture_size(enlarged / "ui/panel.png") == (120, 80)
    assert art_sets.picture_size(out / "ui/panel.png") == (30, 20)


def test_originals_of_an_earlier_run_are_not_replaced_by_other_ones(tmp_path):
    # Arrange
    first, other, enlarged, out = (tmp_path / name for name in "abcd")
    for name, size in (("ui/panel.png", 30), ("ui/a.png", 10)):
        picture(first, name, size, size)
        picture(other, name, size, size)
        picture(enlarged, name, 4 * size, 4 * size)
    picture(other, "ui/panel.png", 30, 30, b"another drawing")
    art_sets.build(first, enlarged, out)

    # Act
    with pytest.raises(ValueError, match="other originals of 1 pictures, such as ui/panel.png"):
        art_sets.build(other, enlarged, out)

    # Assert
    assert (out / "ui/panel.png").read_bytes() == (first / "ui/panel.png").read_bytes()
    assert art_sets.build(first, enlarged, out) == ["ui/a.png", "ui/panel.png"]


def test_pictures_of_different_shapes_change_nothing(tmp_path):
    # Arrange
    original, enlarged, out = tmp_path / "a", tmp_path / "b", tmp_path / "c"
    picture(original, "ui/panel.png", 30, 20)
    picture(enlarged, "ui/panel.png", 120, 120)

    # Act
    with pytest.raises(ValueError, match="different shapes"):
        art_sets.build(original, enlarged, out)

    # Assert
    assert not out.exists()


def folders(tmp_path: Path) -> tuple[Path, Path, Path]:
    return tmp_path / "a", tmp_path / "b", tmp_path / "c"


def test_a_webp_replaces_the_png_of_an_earlier_run_unchanged(tmp_path):
    # Arrange: a height of 26.7 pixels was rounded.
    original, enlarged, out = folders(tmp_path)
    picture(original, "img/tree.png", 30, 20)
    webp(enlarged, "img/tree.webp", 40, 27)
    picture(out, "hd/img/tree.png", 120, 80)

    # Act
    names = art_sets.build(original, enlarged, out)

    # Assert
    assert names == ["img/tree.webp"]
    assert (out / "hd/img/tree.webp").read_bytes() == (enlarged / "img/tree.webp").read_bytes()
    assert not (out / "hd/img/tree.png").exists()
    assert art_sets.picture_size(out / "img/tree.png") == (30, 20)


def test_portraits_are_taken_but_whole_actor_sheets_are_not(tmp_path):
    # Arrange
    original, enlarged, out = folders(tmp_path)
    for name in ("npcs/sheets/0a", "npcs/sheets/0a_portrait"):
        picture(original, f"{name}.png", 30, 20)
        webp(enlarged, f"{name}.webp", 120, 80)

    # Act
    names = art_sets.build(original, enlarged, out)

    # Assert
    assert names == ["npcs/sheets/0a_portrait.webp"]


def test_no_effect_is_left_out(tmp_path):
    # Arrange: 5 frames of 16 MiB when whole.
    original, enlarged, out = folders(tmp_path)
    frames = [f"skills/big_f{n:03}" for n in range(5)]
    for name in frames:
        picture(original, f"{name}.png", 512, 512)
        webp(enlarged, f"{name}.webp", 2048, 2048)

    # Act
    names = art_sets.build(original, enlarged, out)

    # Assert
    assert names == [f"{name}.webp" for name in frames]


def test_a_jpeg_original_gets_its_webp_copy(tmp_path):
    # Arrange: a JPEG of 30 x 20 with a comment before its frame header.
    original, enlarged, out = folders(tmp_path)
    (original / "maps").mkdir(parents=True)
    header = b"\xff\xc0\0\x11\x08\0\x14\0\x1e" + bytes(12)
    (original / "maps/a.jpg").write_bytes(b"\xff\xd8\xff\xfe\0\x04hi" + header)
    webp(enlarged, "maps/a.webp", 60, 40)

    # Act
    names = art_sets.build(original, enlarged, out)

    # Assert
    assert names == ["maps/a.webp"]
    assert (out / "maps/a.jpg").is_file() and (out / "hd/maps/a.webp").is_file()


def test_a_sheet_split_by_direction_replaces_the_whole_one(tmp_path):
    # Arrange
    original, enlarged, out = folders(tmp_path)
    picture(original, "enemies/sheets/0a.png", 320, 192)
    webp(out, "hd/enemies/sheets/0a.webp", 240, 256)
    parts = [f"enemies/sheets/0a_{row}.webp" for row in range(8)]
    for part in parts:
        webp(enlarged, part, 480, 64)
    entry = {"cell": [32, 24], "box": [10, 4, 12, 16]}
    (enlarged / "cells.json").write_text(json.dumps({"enemies/sheets/0a.png": entry}))

    # Act
    names = art_sets.build(original, enlarged, out)

    # Assert
    assert names == parts
    assert sorted(path.name for path in (out / "hd/enemies/sheets").iterdir()) == [
        Path(part).name for part in parts]


def test_cut_actor_sheets_are_added_to_those_already_there(tmp_path):
    # Arrange
    original, enlarged, out = folders(tmp_path)
    picture(original, "npcs/sheets/0a.png", 320, 192)
    webp(enlarged, "npcs/sheets/0a.webp", 240, 256)
    entry = {"cell": [32, 24], "box": [10, 4, 12, 16]}
    (enlarged / "cells.json").write_text(json.dumps({"npcs/sheets/0a.png": entry}))
    (out / "hd").mkdir(parents=True)
    (out / "hd/cells.json").write_text('{"npcs/sheets/ff.png": {"cell": [1, 1], "box": [0, 0, 1, 1]}}')

    # Act
    names = art_sets.build(original, enlarged, out)

    # Assert
    cells = json.loads((out / "hd/cells.json").read_text())
    assert names == ["npcs/sheets/0a.webp"]
    assert (out / "hd/npcs/sheets/0a.webp").is_file()
    assert cells["npcs/sheets/0a.png"] == entry
    assert "npcs/sheets/ff.png" in cells


def test_player_layers_are_taken_only_from_a_folder_that_lists_them(tmp_path):
    # Arrange
    original, enlarged, out = folders(tmp_path)
    picture(original, "player/a/run.png", 320, 192)
    webp(enlarged, "player/a/run.webp", 640, 384)

    # Act
    unlisted = art_sets.build(original, enlarged, out)
    (enlarged / "layers.json").write_text('["player/a/run.png"]')
    listed = art_sets.build(original, enlarged, out)

    # Assert
    assert (unlisted, listed) == ([], ["player/a/run.webp"])
    assert (out / "hd/player/a/run.webp").is_file()
