from __future__ import annotations

import json
import struct
import sys
from pathlib import Path, PurePosixPath

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import release_art

ASSETS = Path(__file__).resolve().parents[2] / "assets"


def art(root: Path, *names: str) -> Path:
    for name in names:
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(name.encode())
    return root


def files(root: Path) -> set[str]:
    return {path.relative_to(root).as_posix() for path in root.rglob("*") if path.is_file()}


def test_only_the_world_pictures_that_are_also_blocks_are_left_out(tmp_path: Path) -> None:
    # Arrange
    world = {"hd/tiles/a.webp", "hd/img/树/a_f000.webp", "hd/enemies/sheets/a.webp", "hd/skills/0a1b_f000.webp"}
    windows = {"hd/pets/sheets/a.webp", "hd/ui/heroes/a.webp", "hd/skills/ui_close_f000.webp",
               "hd/skills/0a1b_icon.webp"}
    blocks = {f"bc/{name[3:-5]}.xbp" for name in world | windows}
    others = {"tiles/a.png", "hd/enemies/sheets/only.webp", "hd/cells.json", "data/map.fbs"}
    assets = art(tmp_path / "art", *world, *windows, *blocks, *others)

    # Act
    kept, _, left, _ = release_art.stage(assets, tmp_path / "out")

    # Assert
    assert files(tmp_path / "out") == windows | blocks | others
    assert (kept, left) == (len(windows | blocks | others), len(world))
    assert files(assets) == world | windows | blocks | others


def test_a_picture_folder_that_is_a_link_is_not_left_out(tmp_path: Path) -> None:
    # Arrange
    assets = art(tmp_path / "art", "tiles/a.png")
    (assets / "bc").symlink_to(art(tmp_path / "elsewhere", "tiles/a.xbp"))

    # Act
    release_art.stage(assets, tmp_path / "out")

    # Assert
    assert files(tmp_path / "out") == {"tiles/a.png", "bc/tiles/a.xbp"}


def test_a_folder_that_exists_or_lies_in_the_art_is_refused(tmp_path: Path) -> None:
    # Arrange
    assets = art(tmp_path / "art", "tiles/a.png")
    (tmp_path / "old").mkdir()

    # Act
    # Assert
    for out in (tmp_path / "old", assets / "out"):
        with pytest.raises(SystemExit):
            release_art.stage(assets, out)


def test_a_release_made_on_install_has_the_pictures_and_a_recipe(tmp_path: Path) -> None:
    # Arrange
    pictures = {"hd/tiles/a.webp", "hd/ui/character-creation/heroes/a.webp"}
    parts = {f"hd/npcs/sheets/b_{direction}.webp" for direction in range(8)}
    others = {"tiles/a.png", "bc/effects.json"}
    assets = art(tmp_path / "art", *pictures, *parts, *others)
    grids = {"bc/npcs/sheets/b.xbp": (10, 8), "bc/tiles/a.xbp": (1, 1), "bc/ui/character-creation/heroes/a.xbp": (1, 1)}
    for name, (columns, rows) in grids.items():
        art(assets, name)
        (assets / name).write_bytes(struct.pack("<4s4H", b"XBP1", columns, rows, 4, 4))

    # Act
    release_art.stage(assets, tmp_path / "out", make_on_install=True)

    # Assert
    assert files(tmp_path / "out") == pictures | parts | others | {"bc/recipe.txt"}
    sheet = "\t".join(f"hd/npcs/sheets/b_{direction}.webp" for direction in range(8))
    assert (tmp_path / "out/bc/recipe.txt").read_text().splitlines() == [
        "xlqy-xbp 1 36",
        f"bc/npcs/sheets/b.xbp\t10\t8\tcut\t{sheet}",
        "bc/tiles/a.xbp\t1\t1\tcut\thd/tiles/a.webp",
        "bc/ui/character-creation/heroes/a.xbp\t1\t1\twhole\thd/ui/character-creation/heroes/a.webp",
    ]


def test_blocks_without_their_picture_stop_the_release(tmp_path: Path) -> None:
    # Arrange
    assets = art(tmp_path / "art", "hd/tiles/other.webp")
    (assets / "bc/tiles").mkdir(parents=True)
    (assets / "bc/tiles/a.xbp").write_bytes(struct.pack("<4s4H", b"XBP1", 1, 1, 4, 4))

    # Act
    # Assert
    with pytest.raises(SystemExit):
        release_art.stage(assets, tmp_path / "out", make_on_install=True)


def test_a_release_has_the_enlarged_icon_of_every_skill() -> None:
    # Arrange
    manifest = json.loads((ASSETS / "skills/manifest.json").read_text(encoding="utf-8"))
    icons = [PurePosixPath(skill["icon"]["url"].removeprefix("/static/")) for skill in manifest["skills"]]
    enlarged = [PurePosixPath("hd") / icon.with_suffix(".webp") for icon in icons]

    # Act
    missing = [str(icon) for icon in enlarged
               if (ASSETS / icon).is_file() and release_art.second_copy(icon, ASSETS)]

    # Assert
    assert icons
    assert missing == []
