"""Tests for the test-suite manifest and runner (tools/test/suites.toml, run.py)."""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("test_suite_runner", ROOT / "tools/test/run.py")
assert SPEC is not None and SPEC.loader is not None
RUNNER = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = RUNNER
SPEC.loader.exec_module(RUNNER)

WORKFLOW = """name: CI
jobs:
  fast:
    runs-on: ubuntu-latest
    steps:
      - run: python3 tools/test/run.py run --ci-job fast --strict
  other:
    steps:
      - run: echo nothing
"""


def suite(**over) -> object:
    fields = {
        "id": "unit", "tier": "pr", "category": "rules", "title": "t", "needs": ("cargo",),
        "minutes": 1, "cwd": ".", "run": (("true",),), "ci_job": "fast",
    }
    fields.update(over)
    return RUNNER.Suite(**fields)


def manifest(*suites) -> object:
    return RUNNER.Manifest(
        tiers={"pr": "", "nightly": "", "release": "", "manual": ""},
        categories={"rules": "", "tools": ""},
        suites=tuple(suites),
    )


def test_the_repository_manifest_matches_ci() -> None:
    # Arrange
    loaded = RUNNER.load()
    workflow = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")

    # Act
    found = RUNNER.problems(loaded, workflow)

    # Assert
    assert found == []


def test_a_pr_suite_its_ci_job_does_not_run_is_reported() -> None:
    # Arrange
    lonely = manifest(suite(ci_job="other"))

    # Act
    found = RUNNER.problems(lonely, WORKFLOW)

    # Assert
    assert found == [
        "suite unit: ci.yml job 'other' does not call `run.py run --ci-job other`",
        "ci.yml job 'fast' has no suites in the manifest",
    ]


def test_a_pr_suite_without_a_ci_job_is_reported() -> None:
    # Arrange
    orphan = manifest(suite(ci_job=""))

    # Act
    found = RUNNER.problems(orphan, WORKFLOW)

    # Assert
    assert "suite unit: a pr suite must name its ci_job" in found


def test_unknown_tier_category_and_need_are_reported() -> None:
    # Arrange
    odd = manifest(suite(tier="weekly", category="misc", needs=("gpu",), ci_job=""))

    # Act
    found = RUNNER.problems(odd, WORKFLOW)

    # Assert
    assert {"suite unit: unknown tier 'weekly'", "suite unit: unknown category 'misc'", "suite unit: unknown need 'gpu'"} <= set(found)


def test_tiers_are_cumulative_and_manual_runs_only_by_name() -> None:
    # Arrange
    tiers = manifest(
        suite(id="a", tier="pr"), suite(id="b", tier="nightly", ci_job=""),
        suite(id="c", tier="release", ci_job=""), suite(id="d", tier="manual", ci_job=""),
    )

    # Act
    nightly = [s.id for s in RUNNER.select(tiers, tier="nightly")]

    # Assert
    assert nightly == ["a", "b"]
    assert [s.id for s in RUNNER.select(tiers, tier="release")] == ["a", "b", "c"]
    assert [s.id for s in RUNNER.select(tiers, ids=["d"])] == ["d"]


def test_selecting_a_ci_job_takes_only_its_suites() -> None:
    # Arrange
    jobs = manifest(suite(id="a", ci_job="fast"), suite(id="b", ci_job="slow"))

    # Act
    chosen = RUNNER.select(jobs, ci_job="fast")

    # Assert
    assert [s.id for s in chosen] == ["a"]


def test_redis_need_is_met_by_an_explicit_url_only_when_no_server_binary(monkeypatch: pytest.MonkeyPatch) -> None:
    # Arrange
    monkeypatch.setattr(RUNNER.shutil, "which", lambda _name: None)

    # Act
    without = RUNNER.missing_need("redis", {})
    with_url = RUNNER.missing_need("redis", {"XLQY_REDIS_URL": "redis://127.0.0.1:6379/0"})

    # Assert
    assert without == "no XLQY_REDIS_URL and no redis-server"
    assert with_url is None


def test_people_needs_are_never_met_automatically() -> None:
    # Arrange
    need = "windows-host"

    # Act
    why = RUNNER.missing_need(need, {})

    # Assert
    assert why == "windows-host is set up by a person"
