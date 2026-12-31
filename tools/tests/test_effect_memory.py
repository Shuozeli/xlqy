import json
import sys
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import effect_memory  # noqa: E402


def frame(art: Path, name: str, box: tuple[int, int, int, int]) -> Path:
    picture = Image.new("RGBA", (100, 80))
    picture.paste((200, 90, 40, 255), box)
    path = art / f"hd/skills/{name}.webp"
    path.parent.mkdir(parents=True, exist_ok=True)
    picture.save(path, lossless=True)
    return path


def test_only_the_drawn_part_and_its_border_take_memory():
    # Arrange
    picture = Image.new("RGBA", (100, 80))
    picture.paste((1, 2, 3, 255), (0, 10, 20, 30))

    # Act
    kept = effect_memory.kept_bytes(picture)

    # Assert: no border on the left, where the drawing touches the edge.
    assert kept == 21 * 22 * 4
    assert effect_memory.kept_bytes(Image.new("RGBA", (100, 80))) == 4


def test_the_frames_of_an_effect_are_counted_together_and_not_changed(tmp_path):
    # Arrange
    paths = [frame(tmp_path, f"big_f{number:03}", (10, 10, 70, 60)) for number in range(2)]
    paths.append(frame(tmp_path, "small_f000", (10, 10, 20, 20)))
    before = [path.read_bytes() for path in paths]

    # Act
    sizes = effect_memory.build(tmp_path)

    # Assert
    assert sizes == {"skills/big": 2 * 62 * 52 * 4, "skills/small": 12 * 12 * 4}
    assert json.loads((tmp_path / "hd/effects.json").read_text()) == sizes
    assert [path.read_bytes() for path in paths] == before
