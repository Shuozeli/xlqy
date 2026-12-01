"""Tests for the private-input skip rule of the repository conftest.py."""

from __future__ import annotations

import importlib.util
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("repository_conftest", ROOT / "conftest.py")
assert SPEC is not None and SPEC.loader is not None
CONFTEST = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CONFTEST)


def test_a_missing_file_under_an_absent_private_root_is_a_skip(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    absent = tmp_path / "assets"
    monkeypatch.setattr(CONFTEST, "PRIVATE_ROOTS", (absent,))
    error = FileNotFoundError(2, "No such file or directory", str(absent / "skills/manifest.json"))

    # Act
    missing = CONFTEST._absent_private_path(error)

    # Assert
    assert missing == absent / "skills/manifest.json"


def test_a_missing_file_under_a_present_private_root_stays_a_failure(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    present = tmp_path / "assets"
    present.mkdir()
    monkeypatch.setattr(CONFTEST, "PRIVATE_ROOTS", (present,))
    error = FileNotFoundError(2, "No such file or directory", str(present / "skills/manifest.json"))

    # Act
    missing = CONFTEST._absent_private_path(error)

    # Assert
    assert missing is None


def test_a_missing_file_outside_the_private_roots_stays_a_failure(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    monkeypatch.setattr(CONFTEST, "PRIVATE_ROOTS", (tmp_path / "assets",))
    error = FileNotFoundError(2, "No such file or directory", str(tmp_path / "data/items.json"))

    # Act
    missing = CONFTEST._absent_private_path(error)

    # Assert
    assert missing is None


def test_other_errors_are_never_skips(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    monkeypatch.setattr(CONFTEST, "PRIVATE_ROOTS", (tmp_path / "assets",))
    error = KeyError("cursor")

    # Act
    missing = CONFTEST._absent_private_path(error)

    # Assert
    assert missing is None
