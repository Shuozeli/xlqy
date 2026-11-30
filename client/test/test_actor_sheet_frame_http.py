import importlib.util
from pathlib import Path


def load_module():
    script = Path(__file__).with_name("actor-sheet-frame-http.py")
    spec = importlib.util.spec_from_file_location("actor_sheet_frame_http", script)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_sprite_url_binds_revision_geometry_direction_frame_and_action():
    # Arrange
    module = load_module()

    # Act
    result = module.sprite_url(
        "http://game.test:14823/",
        "7fb263116af2c55e2b25",
        direction=2,
        frame=8,
        frame_width=320,
        frame_height=240,
        columns=10,
        rows=8,
        action="跑步",
    )

    # Assert
    assert result == (
        "http://game.test:14823/sprite/7fb263116af2c55e2b25?"
        "asset-revision=3&d=2&f=8&fw=320&fh=240&cols=10&rows=8&a=%E8%B7%91%E6%AD%A5"
    )
