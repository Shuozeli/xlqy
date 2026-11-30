import hashlib
import importlib.util
import json
import sys
from pathlib import Path

MODULE_PATH = Path(__file__).resolve().parents[1] / "audit_assistant_event_parity.py"
SPEC = importlib.util.spec_from_file_location("audit_assistant_event_parity", MODULE_PATH)
if SPEC is None or SPEC.loader is None:
    raise RuntimeError(f"cannot load {MODULE_PATH}")
MODULE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = MODULE
SPEC.loader.exec_module(MODULE)
build_audit = MODULE.build_audit


def write_world(tmp_path: Path):
    dfm = tmp_path / "Assistant.dfm"
    cpp = tmp_path / "Assistant.cpp"
    form = tmp_path / "assistant-form.json"
    parity = tmp_path / "assistant-event-parity.json"
    source = tmp_path / "client.rs"
    driver = tmp_path / "driver.py"
    evidence = tmp_path / "report.json"
    dfm.write_text("object AutoForm: TAutoForm\nend\n", encoding="latin-1")
    cpp.write_text("void TAutoForm::Button1Click(TObject *Sender) {}\n", encoding="utf-8")
    form.write_text(
        json.dumps({"events": [{"control": "Button1", "property": "OnClick", "handler": "Button1Click"}]}),
        encoding="utf-8",
    )
    source.write_text('let id = "assistant.test";\n', encoding="utf-8")
    driver.write_text('click("assistant.test")\n', encoding="utf-8")
    evidence.write_text(json.dumps({"status": "passed"}), encoding="utf-8")
    declaration = {
        "format": "xlqy-assistant-event-parity",
        "schema_version": 1,
        "source_dfm_sha256": hashlib.sha256(dfm.read_bytes()).hexdigest(),
        "source_cpp_sha256": hashlib.sha256(cpp.read_bytes()).hexdigest(),
        "event_count": 1,
        "events": [{
            "control": "Button1",
            "property": "OnClick",
            "handler": "Button1Click",
            "semantic_ids": ["assistant.test"],
            "source": [{"path": "client.rs", "anchors": ["assistant.test"]}],
            "driver": "driver.py",
            "evidence": {"path": "report.json", "sha256": hashlib.sha256(evidence.read_bytes()).hexdigest()},
        }],
    }
    parity.write_text(json.dumps(declaration), encoding="utf-8")
    return dfm, cpp, form, parity, source, driver, evidence


def test_event_parity_requires_original_handler_web_control_driver_and_passed_evidence(tmp_path):
    # Arrange
    dfm, cpp, form, parity, *_ = write_world(tmp_path)

    # Act
    report = build_audit(dfm, cpp, form, parity, tmp_path)

    # Assert
    assert report["status"] == "passed"
    assert report["counts"] == {
        "source_events": 1,
        "declared_events": 1,
        "semantic_ids": 1,
        "evidence_reports": 1,
        "mismatches": 0,
    }


def test_event_parity_rejects_driver_and_evidence_drift(tmp_path):
    # Arrange
    dfm, cpp, form, parity, _, driver, evidence = write_world(tmp_path)
    driver.write_text("# semantic control removed\n", encoding="utf-8")
    evidence.write_text(json.dumps({"status": "failed"}), encoding="utf-8")

    # Act
    report = build_audit(dfm, cpp, form, parity, tmp_path)

    # Assert
    fields = {row["field"] for row in report["mismatches"]}
    assert report["status"] == "failed"
    assert "Button1.OnClick.driver_semantic.assistant.test" in fields
    assert "Button1.OnClick.evidence_sha256" in fields
    assert "Button1.OnClick.evidence_passed" in fields


def test_event_parity_rejects_missing_original_handler(tmp_path):
    # Arrange
    dfm, cpp, form, parity, *_ = write_world(tmp_path)
    cpp.write_text("// handler removed\n", encoding="utf-8")
    declaration = json.loads(parity.read_text(encoding="utf-8"))
    declaration["source_cpp_sha256"] = hashlib.sha256(cpp.read_bytes()).hexdigest()
    parity.write_text(json.dumps(declaration), encoding="utf-8")

    # Act
    report = build_audit(dfm, cpp, form, parity, tmp_path)

    # Assert
    assert report["status"] == "failed"
    assert any(row["field"] == "Button1.OnClick.cpp_handler" for row in report["mismatches"])
