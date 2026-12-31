"""The title art may only be drawn with the open fonts the script names."""

import sys
from pathlib import Path

import pytest

pytest.importorskip("PIL")
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import bake_v3_art_atlases as bake  # noqa: E402


def test_missing_font_folder_stops_the_script(monkeypatch):
    # Arrange
    monkeypatch.delenv("XLQY_FONT_DIR", raising=False)

    # Act / Assert
    with pytest.raises(SystemExit, match="XLQY_FONT_DIR"):
        bake.load_font(bake.SERIF, 20)


def test_another_font_under_the_same_name_is_refused(monkeypatch, tmp_path):
    # Arrange
    (tmp_path / bake.SERIF).write_bytes(b"some other font")
    monkeypatch.setenv("XLQY_FONT_DIR", str(tmp_path))

    # Act / Assert
    with pytest.raises(SystemExit, match="not the font"):
        bake.load_font(bake.SERIF, 20)
