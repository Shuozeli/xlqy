"""Shared pytest behaviour for the repository's Python suites.

The public repository does not contain the original game art (`assets/`) or
the original sources that some parity tests read from next to the checkout
(`../xlqy3`, `../Usr`). A test that fails only because it could not open a
file under one of those roots, while that root is not checked out at all,
is reported as skipped with the missing path instead of failed.

A missing file stays a failure when its root exists, and always when
`XLQY_REQUIRE_PRIVATE_INPUTS=1` (the release gate runs with the inputs).
See docs/architecture/testing-and-verification.md.
"""

from __future__ import annotations

import os
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parent
PRIVATE_ROOTS = (REPO / "assets", REPO.parent / "xlqy3", REPO.parent / "Usr")
_skipped: list[str] = []


def require_private_inputs() -> bool:
    return os.environ.get("XLQY_REQUIRE_PRIVATE_INPUTS") == "1"


def _absent_private_path(error: BaseException) -> Path | None:
    if not isinstance(error, FileNotFoundError) or not error.filename:
        return None
    path = Path(os.fsdecode(error.filename))
    if not path.is_absolute():
        path = Path.cwd() / path
    path = Path(os.path.normpath(path))
    for root in PRIVATE_ROOTS:
        if not root.exists() and path.is_relative_to(root):
            return path
    return None


def _shown(path: Path) -> str:
    try:
        return str(path.relative_to(REPO))
    except ValueError:
        return str(path.relative_to(REPO.parent))


@pytest.hookimpl(hookwrapper=True)
def pytest_runtest_makereport(item: pytest.Item, call: pytest.CallInfo):
    outcome = yield
    report = outcome.get_result()
    if not report.failed or call.excinfo is None or require_private_inputs():
        return
    missing = _absent_private_path(call.excinfo.value)
    if missing is None:
        return
    reason = f"private input not checked out: {_shown(missing)}"
    report.outcome = "skipped"
    report.longrepr = (str(item.path), (item.location[1] or 0) + 1, f"Skipped: {reason}")
    _skipped.append(item.nodeid)


def pytest_terminal_summary(terminalreporter) -> None:
    if _skipped:
        roots = ", ".join(_shown(r) for r in PRIVATE_ROOTS if not r.exists())
        terminalreporter.write_line(
            f"{len(_skipped)} tests skipped: their private inputs are not checked out ({roots})."
        )
