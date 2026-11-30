"""Audit every original Assistant DFM event through Web code and E2E evidence."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
from pathlib import Path
from typing import Any


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def mismatch(
    rows: list[dict[str, Any]], field: str, expected: Any, actual: Any
) -> None:
    if expected != actual:
        rows.append({"field": field, "expected": expected, "actual": actual})


def repo_path(root: Path, relative: str) -> Path:
    candidate = (root / relative).resolve()
    candidate.relative_to(root.resolve())
    return candidate


def event_identity(event: dict[str, Any]) -> dict[str, str]:
    return {
        "control": event["control"],
        "property": event["property"],
        "handler": event["handler"],
    }


def evidence_passed(report: dict[str, Any]) -> bool:
    return report.get("passed") is True or report.get("status") == "passed"


def build_audit(
    dfm_path: Path,
    cpp_path: Path,
    form_path: Path,
    parity_path: Path,
    repo_root: Path,
) -> dict[str, Any]:
    form = json.loads(form_path.read_text(encoding="utf-8"))
    parity = json.loads(parity_path.read_text(encoding="utf-8"))
    cpp = cpp_path.read_text(encoding="utf-8")
    events = parity.get("events", [])
    mismatches: list[dict[str, Any]] = []

    mismatch(mismatches, "format", "xlqy-assistant-event-parity", parity.get("format"))
    mismatch(mismatches, "schema_version", 1, parity.get("schema_version"))
    mismatch(mismatches, "source_dfm_sha256", sha256(dfm_path), parity.get("source_dfm_sha256"))
    mismatch(mismatches, "source_cpp_sha256", sha256(cpp_path), parity.get("source_cpp_sha256"))
    mismatch(mismatches, "event_count", len(form["events"]), parity.get("event_count"))
    mismatch(
        mismatches,
        "events",
        form["events"],
        [event_identity(event) for event in events],
    )

    keys = [(event["control"], event["property"]) for event in events]
    mismatch(mismatches, "event_identity_uniqueness", len(keys), len(set(keys)))

    checked_reports: set[str] = set()
    for event in events:
        label = f'{event["control"]}.{event["property"]}'
        handler = event["handler"]
        handler_pattern = re.compile(rf"TAutoForm::{re.escape(handler)}\s*\(")
        mismatch(mismatches, f"{label}.cpp_handler", True, bool(handler_pattern.search(cpp)))

        semantic_ids = event.get("semantic_ids", [])
        mismatch(mismatches, f"{label}.semantic_ids_nonempty", True, bool(semantic_ids))
        driver = repo_path(repo_root, event["driver"])
        mismatch(mismatches, f"{label}.driver_exists", True, driver.is_file())
        driver_source = driver.read_text(encoding="utf-8") if driver.is_file() else ""
        for semantic_id in semantic_ids:
            mismatch(
                mismatches,
                f"{label}.driver_semantic.{semantic_id}",
                True,
                semantic_id in driver_source,
            )

        for source in event.get("source", []):
            implementation = repo_path(repo_root, source["path"])
            mismatch(
                mismatches,
                f'{label}.source_exists.{source["path"]}',
                True,
                implementation.is_file(),
            )
            text = implementation.read_text(encoding="utf-8") if implementation.is_file() else ""
            for anchor in source.get("anchors", []):
                mismatch(
                    mismatches,
                    f'{label}.source_anchor.{source["path"]}.{anchor}',
                    True,
                    anchor in text,
                )

        evidence = event["evidence"]
        report_path = repo_path(repo_root, evidence["path"])
        mismatch(mismatches, f"{label}.evidence_exists", True, report_path.is_file())
        if not report_path.is_file():
            continue
        mismatch(
            mismatches,
            f"{label}.evidence_sha256",
            evidence["sha256"],
            sha256(report_path),
        )
        try:
            report = json.loads(report_path.read_text(encoding="utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError) as error:
            mismatches.append(
                {"field": f"{label}.evidence_json", "expected": "valid JSON", "actual": str(error)}
            )
            continue
        mismatch(mismatches, f"{label}.evidence_passed", True, evidence_passed(report))
        checked_reports.add(evidence["path"])

    return {
        "format": "xlqy-assistant-event-parity-audit",
        "schema_version": 1,
        "inputs": {
            "dfm": str(dfm_path.resolve()),
            "dfm_sha256": sha256(dfm_path),
            "cpp": str(cpp_path.resolve()),
            "cpp_sha256": sha256(cpp_path),
            "form": str(form_path.resolve()),
            "form_sha256": sha256(form_path),
            "parity": str(parity_path.resolve()),
            "parity_sha256": sha256(parity_path),
        },
        "counts": {
            "source_events": len(form["events"]),
            "declared_events": len(events),
            "semantic_ids": sum(len(event.get("semantic_ids", [])) for event in events),
            "evidence_reports": len(checked_reports),
            "mismatches": len(mismatches),
        },
        "mismatches": mismatches,
        "status": "passed" if not mismatches else "failed",
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dfm", type=Path, required=True)
    parser.add_argument("--cpp", type=Path, required=True)
    parser.add_argument("--form", type=Path, required=True)
    parser.add_argument("--parity", type=Path, required=True)
    parser.add_argument("--repo-root", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.out.exists():
        raise ValueError("output must be a fresh immutable path")
    report = build_audit(args.dfm, args.cpp, args.form, args.parity, args.repo_root)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(json.dumps({"status": report["status"], **report["counts"]}))
    return 0 if report["status"] == "passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())
