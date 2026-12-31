from __future__ import annotations

import subprocess
import sys
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[2] / "launcher/release/split_payload.py"


def split(root: Path, limit: int) -> str:
    arguments = [root / "root/top/xlqy-payload", root / "part", "top", limit]
    command = [sys.executable, "-I", SCRIPT, *arguments]
    return subprocess.run(map(str, command), check=True, capture_output=True, text=True).stdout.strip()


def payload(root: Path) -> dict[str, bytes]:
    names = {"XLQY-PAYLOAD.txt": b"m", "v1/keys.xsg": b"k"}
    names |= {f"v1/blobs/0{n}/{n}.xblob": bytes([n]) * 40 for n in range(5)}
    for name, content in names.items():
        path = root / "root/top/xlqy-payload" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
    return names


def contents(folder: Path) -> dict[str, bytes]:
    files = (path for path in folder.rglob("*") if path.is_file())
    return {path.relative_to(folder).as_posix(): path.read_bytes() for path in files}


def test_every_file_is_in_one_archive_and_only_blobs_move(tmp_path: Path) -> None:
    # Arrange
    whole = payload(tmp_path)

    # Act
    number = split(tmp_path, 100)

    # Assert
    places = ("root", "part-2", "part-3")
    parts = [contents(tmp_path / place / "top/xlqy-payload") for place in places]
    assert number == "3"
    assert {**parts[0], **parts[1], **parts[2]} == whole
    assert sum(map(len, parts)) == len(whole)
    assert {"XLQY-PAYLOAD.txt", "v1/keys.xsg"} <= parts[0].keys()
    assert all(sum(map(len, part.values())) <= 100 for part in parts)


def test_a_payload_that_fits_stays_whole(tmp_path: Path) -> None:
    # Arrange
    whole = payload(tmp_path)

    # Act
    number = split(tmp_path, 1000)

    # Assert
    assert number == "1"
    assert contents(tmp_path / "root/top/xlqy-payload") == whole
