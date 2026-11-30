"""AAA contract tests for the Assistant resource browser report."""

from __future__ import annotations

import copy
import importlib.util
from pathlib import Path

import pytest

PATH = Path(__file__).with_name("assistant-resources-pwright.py")
SPEC = importlib.util.spec_from_file_location("assistant_resources_pwright", PATH)
assert SPEC and SPEC.loader
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


def passed_report() -> dict:
    cases = {}
    for case in MODULE.CASES:
        cases[case["kind"]] = {
            "target_seen": True,
            "preparing": {"duration_ms": 5_000, "skill_id": case["skill"]},
            "terminal": {
                "result_code": 3,
                "item_name": case["kind"] + "-reward",
                "quantity": 1,
            },
            "inventory_before": {},
            "inventory_after": {case["kind"] + "-reward": 1},
            "statistics_before": {case["stat"]: 0},
            "statistics_after": {case["stat"]: 1},
        }
    return {
        "cases": cases,
        "mismatches": {
            "gather": {
                "inventory_unchanged": True,
                "target_rejected": True,
                "actions": [],
            },
            "mine": {
                "inventory_unchanged": True,
                "target_rejected": True,
                "actions": [],
            },
        },
    }


def test_assess_accepts_complete_three_activity_proof() -> None:
    # Arrange
    report = passed_report()

    # Act
    checks = MODULE.assess(report)

    # Assert
    assert all(checks.values())


@pytest.mark.parametrize(
    ("mutate", "failed_check"),
    (
        (
            lambda report: report["cases"]["mine"].update(target_seen=False),
            "all_targets_selected_by_assistant",
        ),
        (
            lambda report: report["cases"]["skin"]["statistics_after"].update(
                skinning_attempts=0
            ),
            "all_activity_statistics_incremented",
        ),
        (
            lambda report: report["mismatches"]["gather"].update(
                inventory_unchanged=False
            ),
            "exact_filters_reject_mismatches",
        ),
    ),
)
def test_assess_fails_closed_for_incomplete_evidence(mutate, failed_check: str) -> None:
    # Arrange
    report = copy.deepcopy(passed_report())
    mutate(report)

    # Act / Assert
    with pytest.raises(AssertionError) as error:
        MODULE.assess(report)
    assert error.value.args[0][failed_check] is False


def test_validate_urls_requires_the_exact_isolated_backend() -> None:
    # Arrange
    backend = "http://dev.example.com:14823"
    url = (
        "http://dev.example.com:9391/x/?"
        "server-port=14823&"
        "asset-base=http%3A%2F%2Fdev.example.com%3A14823&"
        "debug-simulation=1"
    )

    # Act
    actual = MODULE.validate_urls(url, backend)

    # Assert
    assert actual == (url, backend)


def test_validate_urls_rejects_a_mismatched_asset_backend() -> None:
    # Arrange
    url = (
        "http://dev.example.com:9391/x/?"
        "server-port=14823&asset-base=http%3A%2F%2Fexample.invalid%3A14823&"
        "debug-simulation=1"
    )

    # Act / Assert
    with pytest.raises(ValueError, match="isolated debug backend"):
        MODULE.validate_urls(
            url, "http://dev.example.com:14823"
        )
