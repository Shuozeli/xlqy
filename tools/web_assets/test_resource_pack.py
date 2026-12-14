"""AAA contracts for the web client's resource pack builder."""

from __future__ import annotations

import struct
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parent))

import resource_pack  # noqa: E402
from resource_pack import PackFormatError, build, check, read_directory  # noqa: E402


def tree_of(root: Path, files: dict[str, bytes]) -> Path:
    tree = root / "tree"
    for path, content in files.items():
        target = tree / "assets" / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(content)
    (tree / "assets/content-index.bin").write_bytes(b"XLQYWIX1" + struct.pack("<I", 2))
    (tree / "index.html").write_text("page", encoding="utf-8")
    return tree


def test_the_pack_holds_every_asset_but_the_index_and_the_page(tmp_path: Path) -> None:
    # Arrange
    tree = tree_of(tmp_path, {"packs/aa.xpk": b"pack", "img/城.png": b"png", "img/empty.png": b""})
    out = tmp_path / "out.xwrp"

    # Act
    build(tree, out, "1.2")

    # Assert
    label, _, files = read_directory(out)
    data = out.read_bytes()
    assert label == "1.2"
    assert {path: data[start : start + size] for path, start, size in files} == {
        "img/城.png": b"png",
        "packs/aa.xpk": b"pack",
    }
    assert sorted(path.name for path in tmp_path.iterdir()) == ["out.xwrp", "tree"]


def test_one_changed_file_changes_one_block(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    monkeypatch.setattr(resource_pack, "BLOCK_TARGET", 400)
    files = {f"img/{number:03}.png": bytes([number]) * 40 for number in range(200)}
    old, new = tmp_path / "old.xwrp", tmp_path / "new.xwrp"
    build(tree_of(tmp_path / "a", files), old, "1")

    # Act
    build(tree_of(tmp_path / "b", {**files, "img/100.png": b"x" * 55}), new, "2")

    # Assert
    before = {digest for _, _, digest in read_directory(old)[1]}
    after = {digest for _, _, digest in read_directory(new)[1]}
    assert len(before) > 5
    assert len(after - before) == 1


def test_no_block_grows_past_the_limit(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    monkeypatch.setattr(resource_pack, "BLOCK_TARGET", 10_000)
    monkeypatch.setattr(resource_pack, "BLOCK_LIMIT", 100)
    out = tmp_path / "out.xwrp"

    # Act
    build(tree_of(tmp_path, {f"img/{number}.png": b"x" * 30 for number in range(20)}), out, "1")

    # Assert
    assert {size for _, size, _ in read_directory(out)[1]} == {90, 60}


def test_check_finds_a_damaged_pack(tmp_path: Path) -> None:
    # Arrange
    tree = tree_of(tmp_path, {"img/a.png": b"content"})
    out = tmp_path / "out.xwrp"
    build(tree, out, "1")
    data = bytearray(out.read_bytes())
    data[-1] ^= 1
    out.write_bytes(bytes(data))

    # Act
    with pytest.raises(PackFormatError) as caught:
        check(tree, out)

    # Assert
    assert "damaged block" in str(caught.value)


def test_a_tree_without_a_packed_index_is_refused(tmp_path: Path) -> None:
    # Arrange
    tree = tree_of(tmp_path, {"img/a.png": b"content"})
    (tree / "assets/content-index.bin").write_bytes(b"XLQYWIX1" + struct.pack("<I", 1))

    # Act
    with pytest.raises(SystemExit) as caught:
        build(tree, tmp_path / "out.xwrp", "1")

    # Assert
    assert "packed web deploy tree" in str(caught.value)
