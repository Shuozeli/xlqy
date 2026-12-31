import re
from pathlib import Path

import pytest

import phone_interface_art as subject

RUST = Path(__file__).parents[2] / "client/crates/godot-client/src/interface_art.rs"


def make(root: Path, *names: str) -> None:
    for name in names:
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(name.encode())


ONE_OF_EACH = (
    "hd/items/0a.webp", "hd/skills/0a_icon.webp",
    "hd/ui/character-team/portraits/male/000_f000.webp", "hd/ui/dialogue/heads/elder_f000.webp",
    "hd/ui/session/character-background.webp", "hd/ui/tasks/open_f000.webp",
    "hd/ui/character-creation/background-generated-v3.webp",
    "ui/phone-keys/bag.webp", "ui/phone-frames/window.webp",
)


def test_only_window_and_key_pictures_are_added(tmp_path):
    # Arrange
    make(tmp_path / "assets", *ONE_OF_EACH, "hd/skills/0a_f000.webp", "hd/enemies/a.webp")

    # Act
    subject.add(tmp_path / "assets", tmp_path / "art")

    # Assert
    art = tmp_path / "art"
    added = {path.relative_to(art).as_posix() for path in art.rglob("*") if path.is_file()}
    assert added == set(ONE_OF_EACH)


def test_a_missing_group_stops_the_build(tmp_path):
    # Arrange
    make(tmp_path / "assets", *ONE_OF_EACH[:-1])

    # Act / Assert
    with pytest.raises(SystemExit, match="phone-frames"):
        subject.add(tmp_path / "assets", tmp_path / "art")


def test_the_moving_figures_get_the_height_they_are_drawn_with(tmp_path):
    # Arrange
    image = pytest.importorskip("PIL.Image")
    make(tmp_path / "assets", *ONE_OF_EACH)
    name = f"{subject.MOVING}/mage-female_standing_f000.webp"
    (tmp_path / "assets" / name).parent.mkdir(parents=True)
    image.new("RGBA", (2048, 1536), (200, 0, 0, 255)).save(tmp_path / "assets" / name)

    # Act
    subject.add(tmp_path / "assets", tmp_path / "art")

    # Assert
    with image.open(tmp_path / "art" / name) as small:
        assert small.size == (853, 640)


def test_the_client_looks_for_the_same_folders():
    # Arrange
    listed = re.search(r"WHOLE: \[&str; \d+\] = \[(.*?)\];", RUST.read_text(), re.S).group(1)

    # Act
    folders = set(re.findall(r'"([^"]+)/"', listed))

    # Assert
    enlarged = (p.removeprefix("hd/") for p in subject.PICTURES if p.startswith("hd/"))
    assert folders | {"skills"} == {re.split(r"/\*", p)[0] for p in enlarged}
