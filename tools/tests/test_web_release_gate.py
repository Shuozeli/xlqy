from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]


def test_map_compiler_gate_runs_the_library_suite_without_empty_bin_harness():
    # Arrange
    script = (ROOT / "tools/check-web-release-regressions.sh").read_text()

    # Act
    commands = [line.strip() for line in script.splitlines() if line.startswith("cargo test")]

    # Assert
    assert any("-p xlqy-map-compiler --lib" in command for command in commands)

