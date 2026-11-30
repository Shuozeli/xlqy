"""Run and preserve the closed Assistant resource parity test module."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
from pathlib import Path

TEST_RESULT = re.compile(
    r"^test session::assistant_resource_tests::tests::(?P<name>[a-z0-9_]+) \.\.\. ok$",
    re.MULTILINE,
)
EXPECTED = {
    "source_corpse_is_observed_as_skinnable_without_changing_its_interaction",
    "source_corpse_with_unlearned_or_underlevel_skill_is_not_a_skin_target",
    "unlearned_or_underlevel_gathering_skills_do_not_select_source_nodes",
    "exact_required_gathering_skill_level_selects_the_source_node",
    "real_session_does_not_pursue_or_use_an_underlevel_gathering_node",
    "living_unknown_wrong_kind_or_inconsistent_dead_state_is_not_skinnable",
    "actual_assistant_session_starts_the_normal_five_second_peeling_action",
    "mounted_assistant_dismounts_before_starting_the_source_resource_action",
    "real_session_counterattacks_the_player_attacker_before_peeling_with_combat_disabled",
    "real_session_cancels_an_active_peeling_bar_then_releases_the_counterattack_spell",
    "assistant_started_peeling_completes_through_the_ordinary_effect_timer",
    "resource_removed_mid_preparation_retires_the_correlated_action",
    "unreachable_gather_target_is_retried_to_the_source_limit_then_ignored_locally",
}


def sha256_bytes(value: bytes) -> str:
    return hashlib.sha256(value).hexdigest()


def sha256(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def observed_tests(stdout: str) -> set[str]:
    return {match.group("name") for match in TEST_RESULT.finditer(stdout)}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo-root", type=Path, required=True)
    parser.add_argument("--out-dir", type=Path, required=True)
    args = parser.parse_args()
    root = args.repo_root.resolve()
    out = args.out_dir.resolve()
    assert not out.exists(), "preserve prior Assistant resource evidence"
    out.mkdir(parents=True)
    server = root / "server"
    source = root / "server/crates/server/src/session/assistant_resource_tests/tests.rs"
    command = [
        "cargo",
        "test",
        "--release",
        "-p",
        "xlqy3-server",
        "session::assistant_resource_tests::tests",
        "--",
        "--nocapture",
    ]
    environment = os.environ.copy()
    environment["CARGO_INCREMENTAL"] = "0"
    completed = subprocess.run(
        command,
        cwd=server,
        env=environment,
        text=True,
        capture_output=True,
        check=False,
    )
    stdout = completed.stdout
    stderr = completed.stderr
    (out / "stdout.txt").write_text(stdout, encoding="utf-8")
    (out / "stderr.txt").write_text(stderr, encoding="utf-8")
    observed = observed_tests(stdout)
    checks = {
        "release_command_succeeded": completed.returncode == 0,
        "exact_closed_test_set": observed == EXPECTED,
        "thirteen_tests_passed": len(observed) == 13,
        "cargo_summary_passed": (
            "test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured" in stdout
        ),
    }
    report = {
        "format": "xlqy-assistant-resource-parity-release-tests",
        "schema_version": 1,
        "status": "passed" if all(checks.values()) else "failed",
        "passed": all(checks.values()),
        "command": command,
        "environment": {"CARGO_INCREMENTAL": "0"},
        "returncode": completed.returncode,
        "tests": sorted(observed),
        "expected_tests": sorted(EXPECTED),
        "checks": checks,
        "source": {
            "path": str(source.relative_to(root)),
            "sha256": sha256(source),
        },
        "stdout": {"file": "stdout.txt", "sha256": sha256_bytes(stdout.encode())},
        "stderr": {"file": "stderr.txt", "sha256": sha256_bytes(stderr.encode())},
    }
    (out / "report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(
        json.dumps(
            {"status": report["status"], "tests": len(observed)},
            ensure_ascii=False,
        )
    )
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
