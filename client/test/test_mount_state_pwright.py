import importlib.util
from pathlib import Path

import pytest


def load_subject():
    path = Path(__file__).with_name("mount-state-pwright.py")
    spec = importlib.util.spec_from_file_location("mount_state_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def test_prepare_output_creates_parent_before_browser_writes_evidence(tmp_path):
    # Arrange
    report = tmp_path / "nested" / "report.json"

    # Act
    screenshot = SUBJECT.prepare_output(report)

    # Assert
    assert report.parent.is_dir()
    assert screenshot == report.with_suffix(".png")
    assert not report.exists()
    assert not screenshot.exists()


@pytest.mark.parametrize("existing_suffix", [".json", ".png"])
def test_prepare_output_refuses_to_overwrite_prior_evidence(tmp_path, existing_suffix):
    # Arrange
    report = tmp_path / "report.json"
    existing = report if existing_suffix == ".json" else report.with_suffix(".png")
    existing.write_text("prior evidence\n")

    # Act / Assert
    with pytest.raises(AssertionError, match="preserve prior"):
        SUBJECT.prepare_output(report)
