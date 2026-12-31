"""sync_web_mirror.sh: what a release sends to a mirror, and how fast.

The script runs for real with a real rsync. Only `ssh` is a stub that runs the
command here, so the "mirror" is a folder of the test.
"""
import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

SCRIPT = Path(__file__).with_name("sync_web_mirror.sh")
pytestmark = pytest.mark.skipif(
    sys.platform != "linux" or not shutil.which("rsync"), reason="the script runs on the Linux deploy host"
)

OLD = {"index.html": b"page 1", "big.bin": b"b" * 2_000_000, "game.js": b"js 1", "assets/one.png": b"same size 1"}


class Mirror:
    def __init__(self, base: Path) -> None:
        self.base, self.root, self.tree = base, base / "mirror", base / "deploy" / "tree"
        (base / "bin").mkdir()
        ssh = base / "bin" / "ssh"
        ssh.write_text('#!/bin/sh\n[ "$1" = -o ] && shift 2\nshift\nexec sh -c "$*"\n')
        ssh.chmod(0o755)
        rsync = base / "bin" / "rsync"
        rsync.write_text(f'#!/bin/sh\necho "$*" >> "{base}/rsync.log"\nexec {shutil.which("rsync")} "$@"\n')
        rsync.chmod(0o755)

    def build(self, files: dict[str, bytes], time: int) -> None:
        """A new build: every file is written anew, at another time."""
        shutil.rmtree(self.tree, ignore_errors=True)
        for name, content in files.items():
            path = self.tree / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(content)
            os.utime(path, (time, time))

    def sync(self, label: str, *args: str) -> subprocess.CompletedProcess:
        command = ["sh", str(SCRIPT), "--tree", str(self.tree), "--target", "host-a", "--root", str(self.root)]
        command += ["--base", "http://127.0.0.1:9/web", "--label", label, *args]
        env = os.environ | {"PATH": f"{self.base / 'bin'}:{os.environ['PATH']}"}
        return subprocess.run(command, env=env, capture_output=True, text=True)

    def publish(self, label: str, *args: str) -> None:
        """Switches; the check over HTTPS at the end has no server here."""
        self.sync(label, *args)
        assert self.current() == f"releases/{label}"

    def current(self) -> str:
        return os.readlink(self.root / "current")

    def shared(self, name: str, old: str, new: str) -> bool:
        return (self.root / "releases" / old / name).samefile(self.root / "releases" / new / name)


@pytest.fixture
def mirror(tmp_path: Path) -> Mirror:
    mirror = Mirror(tmp_path)
    mirror.build(OLD, 1_000_000_000)
    mirror.publish("r1")
    return mirror


def test_a_new_build_sends_only_the_files_whose_contents_changed(mirror: Mirror) -> None:
    # Arrange: a change that keeps the size, and new times everywhere
    mirror.build(OLD | {"assets/one.png": b"same size 2"}, 1_100_000_000)

    # Act
    result = mirror.sync("r2", "--upload-only")

    # Assert
    assert result.returncode == 0, result.stderr
    assert ": 11 bytes to send" in result.stdout
    assert (mirror.root / "releases/r2/assets/one.png").read_bytes() == b"same size 2"
    assert [mirror.shared(name, "r1", "r2") for name in ("big.bin", "game.js.gz", "assets/one.png")] == [True, True, False]


def test_an_upload_has_a_limit_unless_another_one_is_asked_for(mirror: Mirror) -> None:
    # Act
    mirror.sync("r2", "--upload-only")
    mirror.sync("r3", "--upload-only", "--rate", "0")

    # Assert
    sent = [line for line in (mirror.base / "rsync.log").read_text().splitlines() if "--dry-run" not in line and "--server" not in line]
    assert ["--bwlimit=150" in sent[-2], "--bwlimit=0" in sent[-1]] == [True, True]


def test_an_upload_can_be_finished_before_anybody_sees_it(mirror: Mirror) -> None:
    # Arrange
    mirror.build(OLD | {"index.html": b"page 2"}, 1_100_000_000)

    # Act
    mirror.sync("r2", "--upload-only")
    before = mirror.current()
    mirror.publish("r2")

    # Assert
    assert before == "releases/r1"
    assert (mirror.root / "current/index.html").read_bytes() == b"page 2"


def test_a_large_upload_stops_before_it_begins(mirror: Mirror) -> None:
    # Arrange
    mirror.build(OLD | {"big.bin": b"c" * 2_000_000}, 1_100_000_000)

    # Act
    result = mirror.sync("r2", "--most-mb", "1")

    # Assert
    assert result.returncode == 1 and "nothing was sent" in result.stderr
    assert mirror.current() == "releases/r1"
    assert not (mirror.root / "releases/r2/big.bin").exists()


def test_a_mirror_without_a_list_gets_one_from_the_tree_it_was_made_of(mirror: Mirror) -> None:
    # Arrange
    (mirror.base / "deploy/mirror-lists/host-a/r1.tsv").unlink()

    # Act
    recorded = mirror.sync("r1", "--record")
    mirror.build(OLD, 1_100_000_000)
    result = mirror.sync("r2", "--upload-only")

    # Assert
    assert recorded.returncode == 0, recorded.stderr
    assert ": 0 bytes to send" in result.stdout


def test_another_tree_is_not_recorded(mirror: Mirror) -> None:
    # Arrange
    mirror.build(OLD | {"more.png": b"x"}, 1_000_000_000)

    # Act
    result = mirror.sync("r1", "--record")

    # Assert
    assert result.returncode != 0 and "another tree" in result.stderr
