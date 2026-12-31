"""AAA contracts for the pages the release scripts publish (no network)."""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

import pytest

GAME = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(GAME / "dist/deploy"))
sys.path.insert(0, str(GAME / "web-companion/scripts"))

import deploy_web_pages as web  # noqa: E402
import xlqy_pages_deploy as deploy  # noqa: E402

SETTINGS = {
    "XLQY_DL_DOMAIN": "dl.game.test",
    "XLQY_PLAY_URL": "https://play.game.test",
    "XLQY_QQ_GROUP": "12345",
}


def assembled_site(root: Path) -> tuple[Path, Path]:
    site, tree = root / "site", root / "tree"
    (site / "setup").mkdir(parents=True)
    (site / "setup/Setup-macos-arm64.dmg").write_bytes(b"m")
    (site / "setup/Setup-windows-x64.exe").write_bytes(b"w")
    (site / "icons").mkdir()
    for name in deploy.PAGE_ICONS:
        (site / "icons" / name).write_bytes(b"i")
    tree.mkdir()
    (tree / "_headers").write_text("/v1/*\n  Cache-Control: no-cache\n", encoding="utf-8")
    return site, tree


def test_the_download_page_carries_the_operator_settings(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    site, tree = assembled_site(tmp_path)
    for name, value in SETTINGS.items():
        monkeypatch.setenv(name, value)

    # Act
    deploy.render_pages(str(site), [str(tree)], deploy.PAGE_TEMPLATE_DIR, str(site / "icons"))

    # Assert
    page = (tree / "index.html").read_text(encoding="utf-8")
    assert 'href="https://play.game.test/"' in page
    assert "<b>12345</b>" in page


def test_the_download_page_links_only_the_full_web_client(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    site, tree = assembled_site(tmp_path)
    for name, value in SETTINGS.items():
        monkeypatch.setenv(name, value)

    # Act
    deploy.render_pages(str(site), [str(tree)], deploy.PAGE_TEMPLATE_DIR, str(site / "icons"))

    # Assert
    page = (tree / "index.html").read_text(encoding="utf-8")
    assert re.findall(r'href="(https?://[^"]*)"', page) == ["https://play.game.test/"]


@pytest.mark.parametrize("missing", sorted(SETTINGS))
def test_a_missing_setting_stops_the_download_page(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, missing: str
) -> None:
    # Arrange
    site, tree = assembled_site(tmp_path)
    for name, value in SETTINGS.items():
        monkeypatch.setenv(name, value)
    monkeypatch.delenv(missing)

    # Act
    with pytest.raises(deploy.DeployError, match="placeholders"):
        deploy.render_pages(str(site), [str(tree)], deploy.PAGE_TEMPLATE_DIR, str(site / "icons"))

    # Assert
    assert not (tree / "index.html").exists()


@pytest.mark.parametrize("bad_tree", ["content", "flip"])
def test_a_staged_run_with_placeholders_is_not_deployed(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, bad_tree: str
) -> None:
    # Arrange
    for name in ("content", "flip"):
        (tmp_path / name).mkdir()
        (tmp_path / name / "index.html").write_text("ok", encoding="utf-8")
    (tmp_path / bad_tree / "index.html").write_text("https://play.example.com/", encoding="utf-8")
    asked = []
    monkeypatch.setattr(deploy, "load_credentials", lambda registry: asked.append(registry))

    # Act
    with pytest.raises(deploy.DeployError, match="placeholders"):
        deploy.cmd_deploy(argparse.Namespace(dir=str(tmp_path), domain="dl.game.test", project="p"))

    # Assert
    assert asked == []


def test_a_web_page_with_a_placeholder_server_is_rejected(tmp_path: Path) -> None:
    # Arrange
    (tmp_path / "index.html").write_text("connect-src wss://game.example.com", encoding="utf-8")

    # Act
    with pytest.raises(deploy.DeployError) as error:
        web.local_checks(str(tmp_path))

    # Assert
    assert "game.example.com" in str(error.value)
