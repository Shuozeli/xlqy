import hashlib
import importlib.util
import json
import sys
from pathlib import Path

MODULE_PATH = Path(__file__).resolve().parents[1] / "audit_assistant_behavior_parity.py"
SPEC = importlib.util.spec_from_file_location("audit_assistant_behavior_parity", MODULE_PATH)
if SPEC is None or SPEC.loader is None:
    raise RuntimeError(f"cannot load {MODULE_PATH}")
MODULE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = MODULE
SPEC.loader.exec_module(MODULE)
build_audit = MODULE.build_audit
source_methods = MODULE.source_methods


CPP = """TAutoForm::TAutoForm(TComponent* Owner) {}
void TAutoForm::Run() {}
bool TAutoForm::AutoAttack() { return true; }
"""


def write_world(tmp_path: Path):
    cpp = tmp_path / "Assistant.cpp"
    cpp.write_text(CPP, encoding="utf-8")
    implementation = tmp_path / "assistant.rs"
    implementation.write_text("fn start() {}\nfn attack() {}\n", encoding="utf-8")
    evidence = tmp_path / "report.json"
    evidence.write_text(
        json.dumps({"status": "passed", "checks": {"started": True}}),
        encoding="utf-8",
    )
    declaration = tmp_path / "assistant-behavior-parity.json"
    declaration.write_text(
        json.dumps(
            {
                "format": "xlqy-assistant-behavior-parity",
                "schema_version": 1,
                "source_cpp_sha256": hashlib.sha256(cpp.read_bytes()).hexdigest(),
                "source_method_count": 3,
                "groups": [
                    {
                        "id": "lifecycle",
                        "description": "start and stop",
                        "methods": ["TAutoForm", "Run"],
                        "status": "runtime-proven",
                        "implementation": [
                            {"path": "assistant.rs", "anchors": ["fn start()"]}
                        ],
                        "evidence": [
                            {
                                "path": "report.json",
                                "sha256": hashlib.sha256(evidence.read_bytes()).hexdigest(),
                                "assertions": [
                                    {"path": "checks.started", "equals": True}
                                ],
                            }
                        ],
                    },
                    {
                        "id": "combat",
                        "description": "combat selection",
                        "methods": ["AutoAttack"],
                        "status": "implementation-only",
                        "implementation": [
                            {"path": "assistant.rs", "anchors": ["fn attack()"]}
                        ],
                        "evidence": [],
                    },
                ],
            }
        ),
        encoding="utf-8",
    )
    return cpp, declaration, implementation, evidence


def test_behavior_audit_censuses_every_method_and_reports_evidence_gap(tmp_path):
    # Arrange
    cpp, declaration, *_ = write_world(tmp_path)

    # Act
    report = build_audit(cpp, declaration, tmp_path)

    # Assert
    assert report["status"] == "passed"
    assert report["parity_status"] == "incomplete"
    assert report["counts"] == {
        "source_methods": 3,
        "declared_methods": 3,
        "groups": 2,
        "evidence_reports": 1,
        "focused_evidence_reports": 0,
        "known_gaps": 0,
        "implementation-only": 1,
        "runtime-proven": 2,
        "unmapped": 0,
        "mismatches": 0,
    }
    assert report["gaps"] == [
        {
            "id": "combat",
            "status": "implementation-only",
            "methods": ["AutoAttack"],
        }
    ]


def test_behavior_audit_fails_closed_on_omitted_method_and_evidence_drift(tmp_path):
    # Arrange
    cpp, declaration, _, evidence = write_world(tmp_path)
    value = json.loads(declaration.read_text(encoding="utf-8"))
    value["groups"][1]["methods"] = []
    declaration.write_text(json.dumps(value), encoding="utf-8")
    evidence.write_text(json.dumps({"status": "failed"}), encoding="utf-8")

    # Act
    report = build_audit(cpp, declaration, tmp_path)

    # Assert
    fields = {row["field"] for row in report["mismatches"]}
    assert report["status"] == "failed"
    assert "declared_methods" in fields
    assert any("evidence_sha256" in field for field in fields)
    assert any("evidence_passed" in field for field in fields)
    assert any("assertion" in field for field in fields)


def test_source_method_parser_ignores_calls_and_keeps_definition_lines(tmp_path):
    # Arrange
    cpp = tmp_path / "Assistant.cpp"
    cpp.write_text(
        "void call() { TAutoForm::Run(); }\n" + CPP,
        encoding="utf-8",
    )

    # Act
    methods = source_methods(cpp)

    # Assert
    assert methods == [
        {"name": "TAutoForm", "line": 2},
        {"name": "Run", "line": 3},
        {"name": "AutoAttack", "line": 4},
    ]


def test_known_behavior_gap_prevents_complete_parity_despite_runtime_reports(tmp_path):
    # Arrange: every source method has implementation and passing runtime
    # evidence, but a narrower source-behavior divergence remains open.
    cpp, declaration, _, evidence = write_world(tmp_path)
    value = json.loads(declaration.read_text(encoding="utf-8"))
    value["groups"][1]["status"] = "runtime-proven"
    value["groups"][1]["evidence"] = [
        {
            "path": "report.json",
            "sha256": hashlib.sha256(evidence.read_bytes()).hexdigest(),
            "assertions": [{"path": "checks.started", "equals": True}],
        }
    ]
    value["known_gaps"] = [
        {
            "id": "combat-dynamic-route",
            "kind": "behavior-divergence",
            "methods": ["AutoAttack"],
            "description": "Live DoRun can reject a route missing from the prior snapshot.",
        }
    ]
    declaration.write_text(json.dumps(value), encoding="utf-8")

    # Act
    report = build_audit(cpp, declaration, tmp_path)

    # Assert: a passing evidence inventory is not exact behavior parity.
    assert report["status"] == "passed"
    assert report["counts"]["runtime-proven"] == 3
    assert report["counts"]["known_gaps"] == 1
    assert report["parity_status"] == "incomplete"
    assert report["gaps"] == value["known_gaps"]


def test_focused_evidence_is_checked_without_closing_a_known_gap(tmp_path):
    # Arrange
    cpp, declaration, _, _ = write_world(tmp_path)
    focused = tmp_path / "focused.json"
    focused.write_text(
        json.dumps({"status": "focused-passed", "checks": {"frame_loaded": True}}),
        encoding="utf-8",
    )
    value = json.loads(declaration.read_text(encoding="utf-8"))
    value["known_gaps"] = [
        {
            "id": "combat-frame",
            "kind": "verification-gap",
            "methods": ["AutoAttack"],
            "description": "One loaded animation frame does not prove the complete attack loop.",
            "focused_evidence": [
                {
                    "path": "focused.json",
                    "sha256": hashlib.sha256(focused.read_bytes()).hexdigest(),
                    "assertions": [{"path": "checks.frame_loaded", "equals": True}],
                }
            ],
        }
    ]
    declaration.write_text(json.dumps(value), encoding="utf-8")

    # Act
    report = build_audit(cpp, declaration, tmp_path)

    # Assert
    assert report["status"] == "passed"
    assert report["parity_status"] == "incomplete"
    assert report["counts"]["evidence_reports"] == 2
    assert report["counts"]["focused_evidence_reports"] == 1
    assert report["counts"]["known_gaps"] == 1


def test_explicit_full_pass_report_can_pin_one_focused_gate_without_closing_gap(tmp_path):
    # Arrange: an entire browser scenario can pass while the broader source
    # behavior gap stays open; its status must be declared explicitly.
    cpp, declaration, _, _ = write_world(tmp_path)
    focused = tmp_path / "focused-browser.json"
    focused.write_text(
        json.dumps({"status": "passed", "checks": {"skill_continues": True}}),
        encoding="utf-8",
    )
    value = json.loads(declaration.read_text(encoding="utf-8"))
    value["known_gaps"] = [{
        "id": "manual-actions",
        "kind": "verification-gap",
        "methods": ["AutoAttack"],
        "description": "One skill does not cover every manual command.",
        "focused_evidence": [{
            "path": focused.name,
            "sha256": hashlib.sha256(focused.read_bytes()).hexdigest(),
            "report_status": "passed",
            "assertions": [{"path": "checks.skill_continues", "equals": True}],
        }],
    }]
    declaration.write_text(json.dumps(value), encoding="utf-8")

    # Act
    report = build_audit(cpp, declaration, tmp_path)

    # Assert
    assert report["status"] == "passed"
    assert report["parity_status"] == "incomplete"
    assert report["counts"]["known_gaps"] == 1


def test_focused_evidence_rejects_full_pass_status_and_mismatched_assertion(tmp_path):
    # Arrange
    cpp, declaration, _, _ = write_world(tmp_path)
    focused = tmp_path / "focused.json"
    focused.write_text(
        json.dumps({"status": "passed", "checks": {"frame_loaded": False}}),
        encoding="utf-8",
    )
    value = json.loads(declaration.read_text(encoding="utf-8"))
    value["known_gaps"] = [
        {
            "id": "combat-frame",
            "kind": "verification-gap",
            "methods": ["AutoAttack"],
            "description": "The complete attack loop remains unproven.",
            "focused_evidence": [
                {
                    "path": "focused.json",
                    "sha256": "0" * 64,
                    "assertions": [{"path": "checks.frame_loaded", "equals": True}],
                }
            ],
        }
    ]
    declaration.write_text(json.dumps(value), encoding="utf-8")

    # Act
    report = build_audit(cpp, declaration, tmp_path)

    # Assert
    fields = {row["field"] for row in report["mismatches"]}
    assert report["status"] == "failed"
    assert report["parity_status"] == "incomplete"
    assert any("focused_status" in field for field in fields)
    assert any("evidence_sha256" in field for field in fields)
    assert any("assertion" in field for field in fields)


def test_focused_pass_cannot_replace_a_group_runtime_report(tmp_path):
    # Arrange: a focused report proves only its named narrow check.
    cpp, declaration, _, evidence = write_world(tmp_path)
    evidence.write_text(
        json.dumps({"status": "focused-passed", "checks": {"started": True}}),
        encoding="utf-8",
    )
    value = json.loads(declaration.read_text(encoding="utf-8"))
    value["groups"][0]["evidence"][0]["sha256"] = hashlib.sha256(
        evidence.read_bytes()
    ).hexdigest()
    declaration.write_text(json.dumps(value), encoding="utf-8")

    # Act
    report = build_audit(cpp, declaration, tmp_path)

    # Assert
    assert report["status"] == "failed"
    assert any(
        "evidence_passed" in row["field"] for row in report["mismatches"]
    )


def test_known_gap_must_reference_a_unique_source_method_and_describe_the_gap(tmp_path):
    # Arrange
    cpp, declaration, *_ = write_world(tmp_path)
    value = json.loads(declaration.read_text(encoding="utf-8"))
    value["known_gaps"] = [
        {
            "id": "duplicate",
            "kind": "behavior-divergence",
            "methods": ["MissingMethod"],
            "description": "",
        },
        {
            "id": "duplicate",
            "kind": "unknown",
            "methods": [],
            "description": "Other gap",
        },
    ]
    declaration.write_text(json.dumps(value), encoding="utf-8")

    # Act
    report = build_audit(cpp, declaration, tmp_path)

    # Assert
    fields = {row["field"] for row in report["mismatches"]}
    assert report["status"] == "failed"
    assert "known_gap_id_uniqueness" in fields
    assert "known_gap.duplicate.methods" in fields
    assert "known_gap.duplicate.description_nonempty" in fields
    assert "known_gap.duplicate.kind_valid" in fields


def test_known_gap_with_malformed_field_types_fails_closed(tmp_path):
    # Arrange
    cpp, declaration, *_ = write_world(tmp_path)
    value = json.loads(declaration.read_text(encoding="utf-8"))
    value["known_gaps"] = [
        {"id": ["not-hashable"], "kind": [], "methods": "AutoAttack", "description": []}
    ]
    declaration.write_text(json.dumps(value), encoding="utf-8")

    # Act
    report = build_audit(cpp, declaration, tmp_path)

    # Assert
    assert report["status"] == "failed"
    assert report["parity_status"] == "incomplete"
    assert any(row["field"].endswith(".methods") for row in report["mismatches"])
