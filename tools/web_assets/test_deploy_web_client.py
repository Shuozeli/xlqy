"""deploy_web_client.sh: which mirrors a deploy publishes to, and in what order.

The script runs for real with stub `ssh`, `rsync` and `python3` commands that
only write down their arguments: nothing leaves this machine.
"""
import os
import subprocess
from pathlib import Path

SCRIPT = Path(__file__).with_name("deploy_web_client.sh")


def deploy(tmp_path: Path, *args: str, **settings: str) -> tuple[subprocess.CompletedProcess, list[str]]:
    stubs = tmp_path / "bin"
    stubs.mkdir()
    log = tmp_path / "log"
    log.touch()
    for name in ("ssh", "rsync", "python3"):
        stub = stubs / name
        stub.write_text(f'#!/bin/sh\necho "{name} $*" | tr -s " \\n" " " >> "{log}"\necho >> "{log}"\n')
        stub.chmod(0o755)
    (tmp_path / "tree").mkdir()
    env = {key: value for key, value in os.environ.items() if not key.startswith("XLQY_")}
    env |= {"PATH": f"{stubs}:{env['PATH']}", "XLQY_OPS_ENV": str(tmp_path / "no.env"), **settings}
    result = subprocess.run(
        ["sh", str(SCRIPT), "--tree", str(tmp_path / "tree"), *args], env=env, capture_output=True, text=True
    )
    return result, [line for line in log.read_text().splitlines() if line.strip()]


def published(log: list[str]) -> list[str]:
    """The `--target … --base …` of every mirror sync, then "pages"."""
    steps = []
    for line in log:
        if "sync_web_mirror.sh' --tree" in line:
            words = line.replace("'", "").replace("\\", "").split()
            steps.append(f"{words[words.index('--target') + 1]} {words[words.index('--base') + 1]}")
        elif "deploy_web_pages.py' --tree" in line:
            steps.append("pages")
    return steps


def test_every_mirror_is_published_in_order_before_the_page(tmp_path: Path) -> None:
    # Arrange
    mirrors = "host-a=https://a.example.test/web host-b=https://b.example.test/web"

    # Act
    result, log = deploy(tmp_path, XLQY_WEB_MIRRORS=mirrors)

    # Assert
    assert result.returncode == 0, result.stderr
    assert published(log) == ["host-a https://a.example.test/web", "host-b https://b.example.test/web", "pages"]


def test_a_single_mirror_still_works_with_the_old_settings(tmp_path: Path) -> None:
    # Arrange
    settings = {"XLQY_WEB_MIRROR_TARGET": "host-a", "XLQY_WEB_MIRROR_BASE": "https://a.example.test/web"}

    # Act
    _, log = deploy(tmp_path, **settings)

    # Assert
    assert published(log) == ["host-a https://a.example.test/web", "pages"]


def test_no_mirror_publishes_only_the_page(tmp_path: Path) -> None:
    # Arrange
    mirrors = "host-a=https://a.example.test/web"

    # Act
    _, log = deploy(tmp_path, "--no-mirror", XLQY_WEB_MIRRORS=mirrors)

    # Assert
    assert published(log) == ["pages"]


def test_a_mirror_without_an_address_is_refused_before_anything_is_sent(tmp_path: Path) -> None:
    # Arrange
    mirrors = "host-a=https://a.example.test/web host-b"

    # Act
    result, log = deploy(tmp_path, XLQY_WEB_MIRRORS=mirrors)

    # Assert
    assert result.returncode == 64
    assert "host-b" in result.stderr
    assert log == []
