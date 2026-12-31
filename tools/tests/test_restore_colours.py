import sys
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import restore_colours  # noqa: E402


def glow(side: int, light: float) -> Image.Image:
    """A half-clear disc whose colour is `light` of a bright orange."""
    y, x = np.mgrid[0:side, 0:side] / side - 0.5
    picture = np.zeros((side, side, 4), np.uint8)
    picture[..., :3] = np.array([250, 160, 40]) * light
    picture[..., 3] = np.where(np.hypot(x, y) < 0.35, 128, 0)
    return Image.fromarray(picture, "RGBA")


def save(root: Path, name: str, picture: Image.Image) -> None:
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    picture.save(path)


def test_a_darkened_glow_gets_its_colour_back_and_keeps_detail_and_outline():
    # Arrange: half as bright, with a fine line that the original has not.
    original, enlarged = glow(32, 1.0), glow(128, 0.5)
    values = np.asarray(enlarged).copy()
    values[:, 64, :3] = 200
    enlarged = Image.fromarray(values, "RGBA")

    # Act
    result = restore_colours.restored(original, enlarged)

    # Assert
    assert restore_colours.is_off(original, enlarged)
    assert not restore_colours.is_off(original, result)
    out = np.asarray(result).astype(int)
    assert np.array_equal(out[..., 3], values[..., 3])
    assert out[64, 64, 2] > out[64, 50, 2] + 80


def test_all_frames_of_an_animation_are_changed_together_and_others_not(tmp_path):
    # Arrange
    small, large, out = (tmp_path / name for name in ("small", "large", "out"))
    for name, light in (("skills/a_f000", 1.0), ("skills/a_f001", 0.5), ("skills/b_f000", 1.0)):
        save(small, f"{name}.png", glow(32, 1.0))
        save(large, f"{name}.png", glow(128, light))

    # Act
    changed = restore_colours.build(small, large, out)

    # Assert
    assert changed == ["skills/a_f000.png", "skills/a_f001.png"]
    assert sorted(path.name for path in out.rglob("*.png")) == ["a_f000.png", "a_f001.png"]
