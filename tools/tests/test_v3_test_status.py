"""Every test named in docs/design/xlqy-3.0-test-status.md has to exist."""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PAGE = ROOT / "docs/design/xlqy-3.0-test-status.md"
TEST = re.compile(
    r"#\[(?:tokio::)?test[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:async\s+)?fn\s+(\w+)"
)


def rust_tests() -> set[str]:
    names: set[str] = set()
    for folder in ("server/crates", "client/crates", "client/src", "client/tests"):
        for path in (ROOT / folder).rglob("*.rs"):
            if "target" not in path.relative_to(ROOT).parts:
                names.update(TEST.findall(path.read_text(encoding="utf-8")))
    return names


def test_every_case_names_tests_that_exist():
    # Arrange
    rows = [
        line for line in PAGE.read_text(encoding="utf-8").splitlines()
        if re.match(r"\| .* \| (yes|partly)", line)
    ]
    existing = rust_tests()

    # Act
    named = {row: re.findall(r"`([a-z0-9_]+)`", row) for row in rows}

    # Assert
    assert len(rows) > 25
    assert [row for row, tests in named.items() if not tests] == []
    assert sorted({t for tests in named.values() for t in tests} - existing) == []
