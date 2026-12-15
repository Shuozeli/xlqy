"""tools/e2e/browser_shards.py: the job list and the shared queue."""

import os
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tools/e2e"))

import browser_shards as shards  # noqa: E402


def job(label, seconds=1):
    return shards.Job(seconds, label, "x_e2e")


@pytest.mark.parametrize("name", ["browser_jobs.txt", "browser_jobs_extended.txt"])
def test_the_job_lists_name_existing_suites_once(name):
    # Arrange
    text = shards.JOBS.with_name(name).read_text(encoding="utf-8")
    tests = REPO / "server/crates/server/tests"

    # Act
    jobs = shards.parse_jobs(text)

    # Assert
    assert len(jobs) > 40
    missing = [j.binary for j in jobs if not (tests / f"{j.binary}.rs").is_file() and not (tests / j.binary).is_dir()]
    assert missing == []


def test_a_job_line_carries_a_filter_and_settings():
    # Act
    jobs = shards.parse_jobs("# note\n 512 story-4 production_e2e:main_story XLQY_CHECKPOINT=4\n\n7 level level_e2e\n")

    # Assert
    assert jobs == [
        shards.Job(512, "story-4", "production_e2e", "main_story", (("XLQY_CHECKPOINT", "4"),)),
        shards.Job(7, "level", "level_e2e"),
    ]


@pytest.mark.parametrize("line", ["x label bin", "5 label", "5 la;bel bin", "5 label bin lower=1", "5 label ../bin"])
def test_a_bad_job_line_is_refused(line):
    # Act / Assert
    with pytest.raises(SystemExit, match="jobs line 1"):
        shards.parse_jobs(line)


def test_the_longest_job_goes_first():
    # Arrange
    plan = shards.Plan([job("short", 1), job("long", 9)], ["a"], retries=1)

    # Act
    first = plan.take("a")

    # Assert
    assert first.label == "long"


def test_a_failed_job_runs_again_on_another_host():
    # Arrange
    plan = shards.Plan([job("only")], ["a", "b"], retries=1)
    failed = plan.take("a")

    # Act
    final = plan.done("a", failed, passed=False)
    again = plan.take("b")

    # Assert
    assert final is False
    assert again.label == "only"
    assert plan.done("b", again, passed=False) is True
    assert plan.take("a") is None


def test_a_single_host_repeats_its_own_failure():
    # Arrange
    plan = shards.Plan([job("only")], ["a"], retries=1)
    plan.done("a", plan.take("a"), passed=False)

    # Act
    again = plan.take("a")

    # Assert
    assert again.label == "only"


def test_the_job_of_a_lost_host_is_not_a_failure():
    # Arrange
    plan = shards.Plan([job("only")], ["a", "b"], retries=0)
    taken = plan.take("a")

    # Act
    plan.lost("a", taken)

    # Assert
    assert plan.take("a") is None
    assert plan.take("b").label == "only"
    assert plan.failed_on == {}


def test_the_newest_build_of_a_test_binary_is_used(tmp_path):
    # Arrange
    old, new = tmp_path / "x_e2e-0123456789abcdef", tmp_path / "x_e2e-fedcba9876543210"
    for age, path in ((100, old), (200, new)):
        path.touch()
        os.utime(path, (age, age))
    (tmp_path / "x_e2e-fedcba9876543210.d").touch()

    # Act
    found = shards.newest_binary(tmp_path, "x_e2e")

    # Assert
    assert found == new
