"""The size of the enlarged minimaps (``tools/minimap_pictures.py``)."""
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import minimap_pictures  # noqa: E402


@pytest.mark.parametrize(("width", "times"), [(480, 4), (1200, 3), (1600, 2)])
def test_a_small_map_is_enlarged_more_than_a_large_one(width: int, times: int) -> None:
    # Act
    chosen = minimap_pictures.factor(width)

    # Assert
    assert chosen == times


@pytest.mark.parametrize("width", range(100, 1601, 50))
def test_a_minimap_is_never_wider_than_3600_pixels(width: int) -> None:
    # Act
    painted = width * minimap_pictures.factor(width)

    # Assert
    assert painted <= 3600
