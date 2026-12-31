"""The download page in the staged trees (`xlqy_pages_deploy.py stage`)."""

import os
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parent))

import xlqy_pages_deploy as deploy  # noqa: E402


@pytest.fixture
def staged(tmp_path, monkeypatch):
    """An assembled site with its installers, and the two trees."""
    # A page with the stand-in values is refused.
    for name, value in (
        ("XLQY_DL_DOMAIN", "dl.game.test"),
        ("XLQY_PLAY_URL", "https://play.game.test"),
        ("XLQY_QQ_GROUP", "12345"),
    ):
        monkeypatch.setenv(name, value)
    site = tmp_path / "site"
    trees = [tmp_path / "content", tmp_path / "flip"]
    (site / "setup").mkdir(parents=True)
    for name in ("a-macos-arm64.dmg", "a-windows-x64.exe"):
        (site / "setup" / name).write_bytes(b"x")
    for tree in trees:
        tree.mkdir()
        (tree / "_headers").write_text("/v1/*\n")
    return str(site), [str(tree) for tree in trees]


def test_the_page_and_its_icons_are_in_both_trees(staged, tmp_path):
    # Arrange
    site, trees = staged
    icons = tmp_path / "icons"
    icons.mkdir()
    for name in deploy.PAGE_ICONS:
        (icons / name).write_bytes(name.encode())

    # Act
    deploy.render_pages(site, trees, deploy.PAGE_TEMPLATE_DIR, str(icons))

    # Assert
    for tree in trees:
        page = Path(tree, "index.html").read_text(encoding="utf-8")
        for name in deploy.PAGE_ICONS:
            assert 'href="/%s"' % name in page
            assert Path(tree, name).read_bytes() == name.encode()


def test_a_missing_icon_stops_the_stage(staged):
    # Arrange
    site, trees = staged

    # Act / Assert
    with pytest.raises(deploy.DeployError, match="app_icon/make.py"):
        deploy.render_pages(site, trees, deploy.PAGE_TEMPLATE_DIR, os.path.join(site, "none"))
