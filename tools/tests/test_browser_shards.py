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


@pytest.mark.parametrize(("name", "least"), [("browser_jobs.txt", 50), ("browser_jobs_extended.txt", 15)])
def test_the_job_lists_name_existing_suites_once(name, least):
    # Arrange
    text = shards.JOBS.with_name(name).read_text(encoding="utf-8")
    tests = REPO / "server/crates/server/tests"

    # Act
    jobs = shards.parse_jobs(text)

    # Assert
    assert len(jobs) > least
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


def test_every_filter_of_the_lists_names_a_browser_test():
    # Arrange
    tests = shards.browser_tests()

    # Act
    jobs = [j for path in sorted(shards.JOBS.parent.glob("browser_jobs*.txt")) for j in shards.parse_jobs(path.read_text(encoding="utf-8"))]

    # Assert: a filter that fits no test would pass without running anything.
    assert [j.label for j in jobs if j.filter and not any(b == j.binary and j.filter in t for b, t in tests)] == []


def test_the_summary_names_the_cases_that_were_not_run(tmp_path, monkeypatch):
    # Arrange
    (tmp_path / "browser_jobs.txt").write_text("60 ran a_e2e\n120 left b_e2e\n", encoding="utf-8")
    (tmp_path / "browser_jobs_extended.txt").write_text("180 extended c_e2e:two\n", encoding="utf-8")
    monkeypatch.setattr(shards, "JOBS", tmp_path / "browser_jobs.txt")
    tests = [("a_e2e", "one"), ("b_e2e", "one"), ("c_e2e", "case_two"), ("c_e2e", "forgotten")]
    monkeypatch.setattr(shards, "browser_tests", lambda: tests)

    # Act
    lines = shards.not_run([shards.Job(60, "ran", "a_e2e")])

    # Assert
    assert lines == [
        "3 browser cases exist but were not run",
        "  in a list (5 min): extended, left",
        "  in no list: c_e2e:forgotten",
    ]


def test_browser_tests_are_told_from_other_ignored_tests(tmp_path):
    # Arrange
    (tmp_path / "x_e2e.rs").write_text(
        '#[ignore = "requires headless E2E Chrome"]\nasync fn plays() {}\n'
        '#[ignore = "starts a real server"]\nasync fn talks() {}\n',
        encoding="utf-8",
    )

    # Act
    found = shards.browser_tests(tmp_path)

    # Assert
    assert found == [("x_e2e", "plays")]


def test_a_test_built_in_another_directory_is_named(tmp_path):
    # Arrange
    server = tmp_path / "here/release/server"
    right, wrong, without = (tmp_path / name for name in ("right", "wrong", "without"))
    right.write_bytes(b"x\0../data" + str(server).encode() + b"spawn")
    wrong.write_bytes(b"x\0" + str(tmp_path / "there/release/server").encode() + b"\0")
    without.write_bytes(b"starts no server")

    # Act
    named = shards.wrong_servers([right, wrong, without], server)

    # Assert
    assert named == ["wrong"]


def test_a_changed_or_missing_file_on_a_host_is_told(monkeypatch):
    # Arrange
    said = f"{'a' * 64}  /r/server\n{'c' * 64}  /r/t.wasm\n"
    monkeypatch.setattr(shards, "ssh", lambda *_, **__: type("Done", (), {"stdout": said})())
    wanted = {Path("/r/server"): "a" * 64, Path("/r/t.wasm"): "b" * 64, Path("/r/x_e2e"): "d" * 64}

    # Act
    changed = shards.changed_files("host", wanted)

    # Assert
    assert changed == [
        "/r/t.wasm is cccccccccccc, expected bbbbbbbbbbbb",
        "/r/x_e2e is missing, expected dddddddddddd",
    ]
