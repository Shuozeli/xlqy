from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

import pytest

SCRIPT = Path(__file__).with_name("assistant-config-file-pwright.py")
sys.path.insert(0, str(SCRIPT.parent))
SPEC = importlib.util.spec_from_file_location("assistant_config_file_pwright", SCRIPT)
MODULE = importlib.util.module_from_spec(SPEC)
assert SPEC and SPEC.loader
SPEC.loader.exec_module(MODULE)


class RecordingBrowser:
    def __init__(self) -> None:
        self.expressions: list[str] = []

    def ev(self, expression: str) -> bool:
        self.expressions.append(expression)
        return True


def test_upload_ref_accepts_current_pwright_accessibility_refs() -> None:
    # Arrange
    snapshot = '[e0] RootWebArea "仙侣奇缘 · Bevy"\n  [e3] button "Choose File" value=No file chosen\n'

    # Act
    result = MODULE.upload_ref(snapshot)

    # Assert
    assert result == "e3"


def test_upload_ref_fails_closed_without_a_file_input() -> None:
    # Arrange
    snapshot = '[e0] RootWebArea "仙侣奇缘 · Bevy"\n  [e4] Canvas\n'

    # Act / Assert
    with pytest.raises(AssertionError, match="file input ref missing"):
        MODULE.upload_ref(snapshot)


def test_import_picker_probe_only_suppresses_assistant_import_input() -> None:
    # Arrange
    browser = RecordingBrowser()

    # Act
    MODULE.install_import_picker_probe(browser)

    # Assert
    assert len(browser.expressions) == 1
    expression = browser.expressions[0]
    assert "HTMLInputElement.prototype.click" in expression
    assert "data-xlqy-assistant-config" in expression
    assert "==='import'" in expression
    assert "return click.call(this)" in expression
