"""The quest text corrections are applied and stay well formed."""

import importlib.util
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "tools/quest_text/apply_corrections.py"

spec = importlib.util.spec_from_file_location("apply_corrections", SCRIPT)
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


def test_every_generated_file_already_has_the_corrections():
    # Act
    result = subprocess.run([sys.executable, SCRIPT, "--check"], capture_output=True, text=True)

    # Assert
    assert result.returncode == 0, result.stdout


def test_corrections_keep_the_format_placeholders():
    # Arrange
    table = module.load_table()

    # Act
    changed = [
        old for old, new in table.items()
        if re.findall(r"%[sd]|\{[^}]*\}", old) != re.findall(r"%[sd]|\{[^}]*\}", new)
    ]

    # Assert
    assert changed == []


def test_corrections_balance_colour_tags():
    # Arrange
    table = module.load_table()

    # Act
    worse = [
        new for old, new in table.items()
        if new.count("<color") != new.count("</color>") and old.count("<color") == old.count("</color>")
    ]

    # Assert
    assert worse == []


def test_only_whole_strings_are_replaced():
    # Arrange
    swap = module.replacements({"恩，好": "嗯，好"})

    # Assert
    assert swap['"恩，好"'] == '"嗯，好"'
    assert all(key.startswith(('"', '\\"')) or len(key) == 64 for key in swap)
