import importlib.util
import sys
from pathlib import Path

import pytest

MODULE_PATH = Path(__file__).resolve().parents[1] / "parity_audit" / "assistant.py"
SPEC = importlib.util.spec_from_file_location("parity_audit_assistant", MODULE_PATH)
if SPEC is None or SPEC.loader is None:
    raise RuntimeError(f"cannot load {MODULE_PATH}")
MODULE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = MODULE
SPEC.loader.exec_module(MODULE)

CPP = """bool TAutoForm::AutoAttack()
{
	if (m_AttackCount >= 50)
	{
		return true;
	}
	if (GpSpc->GetDistance(Npc) <= 400)
	{
	}
	return true;
}
bool TAutoForm::AutoGet()
{
	if (m_AttackCount >= 5)
		return false;
}
"""


def write(root: Path, relative: str, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def check(id_: str, body: str, source_pattern: str, ours_pattern: str):
    return MODULE.Check(
        id_,
        "rule",
        MODULE.src(source_pattern, body),
        MODULE.ours("ours.rs", ours_pattern),
    )


def test_method_body_stops_at_matching_brace():
    # Arrange
    text = CPP

    # Act
    body, _ = MODULE.method_body(text, "AutoAttack")

    # Assert
    assert "m_AttackCount >= 50" in body
    assert "m_AttackCount >= 5)" not in body


def test_probe_reports_value_and_absolute_line(tmp_path):
    # Arrange
    write(tmp_path, "Assistant.cpp", CPP)
    probe = MODULE.src(r"m_AttackCount >= (\d+)", "AutoGet")

    # Act
    value, where = MODULE.run_probe(tmp_path, probe)

    # Assert
    assert value == 5
    assert where == "Assistant.cpp:14"


def test_matching_literals_pass(tmp_path):
    # Arrange
    write(tmp_path, "Assistant.cpp", CPP)
    write(tmp_path, "ours.rs", "if self.source_attempt_count >= 50 {}\n")
    checks = [
        check(
            "combat.give_up_attempts",
            "AutoAttack",
            r"m_AttackCount >= (\d+)",
            r"source_attempt_count >= (\d+)",
        )
    ]

    # Act
    report = MODULE.build_audit(tmp_path, tmp_path, checks)

    # Assert
    assert report["passed"] is True
    assert report["checks"][0]["status"] == "match"


def test_unlisted_mismatch_fails(tmp_path):
    # Arrange
    write(tmp_path, "Assistant.cpp", CPP)
    write(tmp_path, "ours.rs", "source_distance_in_range(a, b, c, d, 300)\n")
    checks = [
        check(
            "combat.attack_range",
            "AutoAttack",
            r"GetDistance\(Npc\) <= (\d+)",
            r"d, (\d+)\)",
        )
    ]

    # Act
    report = MODULE.build_audit(tmp_path, tmp_path, checks)

    # Assert
    assert report["passed"] is False
    assert report["failing"] == ["combat.attack_range"]


def test_known_deviation_is_allowlisted(tmp_path, monkeypatch):
    # Arrange
    write(tmp_path, "Assistant.cpp", CPP)
    write(tmp_path, "ours.rs", "source_distance_in_range(a, b, c, d, 300)\n")
    monkeypatch.setitem(MODULE.KNOWN_DEVIATIONS, "combat.attack_range", "doc ref")
    checks = [
        check(
            "combat.attack_range",
            "AutoAttack",
            r"GetDistance\(Npc\) <= (\d+)",
            r"d, (\d+)\)",
        )
    ]

    # Act
    report = MODULE.build_audit(tmp_path, tmp_path, checks)

    # Assert
    assert report["passed"] is True
    assert report["checks"][0]["status"] == "known-deviation"


def test_missing_pattern_is_reported_as_error(tmp_path):
    # Arrange
    write(tmp_path, "Assistant.cpp", CPP)
    write(tmp_path, "ours.rs", "nothing here\n")
    checks = [
        check(
            "combat.give_up_attempts",
            "AutoAttack",
            r"m_AttackCount >= (\d+)",
            r"source_attempt_count >= (\d+)",
        )
    ]

    # Act
    report = MODULE.build_audit(tmp_path, tmp_path, checks)

    # Assert
    assert report["checks"][0]["status"] == "error"
    assert report["passed"] is False


@pytest.mark.skipif(
    not MODULE.DEFAULT_ORIGINAL.is_dir(), reason="original source absent"
)
def test_real_tree_has_no_failing_rule():
    # Arrange
    original, repo = MODULE.DEFAULT_ORIGINAL, MODULE.REPO_ROOT

    # Act
    report = MODULE.build_audit(original, repo)

    # Assert
    assert report["failing"] == []
