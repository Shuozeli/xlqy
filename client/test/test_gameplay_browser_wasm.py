"""AAA contracts for the split-aware served WASM digest."""

from __future__ import annotations

import hashlib

import pytest

from gameplay_browser.wasm import built_wasm_digest, digest_parts, ordered_wasm_parts


def test_split_parts_are_hashed_in_part_order(tmp_path) -> None:
    # Arrange
    parts = {1: b"middle", 0: b"head", 2: b"tail"}
    for index, data in parts.items():
        (tmp_path / f"xlqy-bevy-abc_bg.part{index}-{index:016x}.wasm").write_bytes(data)

    # Act
    digest = built_wasm_digest(tmp_path)

    # Assert
    assert digest == hashlib.sha256(b"headmiddletail").hexdigest()


def test_a_single_unsplit_module_is_its_own_digest() -> None:
    # Arrange
    names = ["http://h/xlqy-bevy-abc_bg-0123.wasm"]

    # Act
    digest = digest_parts(names, lambda name: [b"module"])

    # Assert
    assert digest == hashlib.sha256(b"module").hexdigest()


@pytest.mark.parametrize(
    "names",
    [
        ["a_bg.part0-00.wasm", "a_bg.part2-00.wasm"],
        ["a_bg.part0-00.wasm", "other.wasm"],
        [],
    ],
)
def test_a_gap_a_foreign_module_or_nothing_fails_closed(names: list[str]) -> None:
    # Arrange / Act / Assert
    with pytest.raises(AssertionError):
        ordered_wasm_parts(names)
