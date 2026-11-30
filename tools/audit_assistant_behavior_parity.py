"""Audit the full Assistant.cpp method census against Web implementation evidence."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
from pathlib import Path
from typing import Any

METHOD_DEFINITION = re.compile(
    r"(?m)^[^\n;{}]*\bTAutoForm::(?P<name>[A-Za-z_][A-Za-z0-9_]*)\s*\("
)
STATUSES = {"runtime-proven", "implementation-only", "unmapped"}
GAP_KINDS = {"behavior-divergence", "verification-gap"}


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def repo_path(root: Path, relative: str) -> Path:
    candidate = (root / relative).resolve()
    candidate.relative_to(root.resolve())
    return candidate


def source_methods(path: Path) -> list[dict[str, int | str]]:
    source = path.read_text(encoding="utf-8")
    return [
        {
            "name": match.group("name"),
            "line": source.count("\n", 0, match.start()) + 1,
        }
        for match in METHOD_DEFINITION.finditer(source)
    ]


def mismatch(
    rows: list[dict[str, Any]], field: str, expected: Any, actual: Any
) -> None:
    if expected != actual:
        rows.append({"field": field, "expected": expected, "actual": actual})


def evidence_passed(report: dict[str, Any]) -> bool:
    return report.get("passed") is True or report.get("status") == "passed"


def value_at_path(value: Any, path: str) -> Any:
    current = value
    for segment in path.split("."):
        if isinstance(current, list):
            current = current[int(segment)]
        else:
            current = current[segment]
    return current


def build_audit(
    cpp_path: Path, declaration_path: Path, repo_root: Path
) -> dict[str, Any]:
    declaration = json.loads(declaration_path.read_text(encoding="utf-8"))
    methods = source_methods(cpp_path)
    source_names = [row["name"] for row in methods]
    groups = declaration.get("groups", [])
    mismatches: list[dict[str, Any]] = []

    mismatch(
        mismatches,
        "format",
        "xlqy-assistant-behavior-parity",
        declaration.get("format"),
    )
    mismatch(mismatches, "schema_version", 1, declaration.get("schema_version"))
    mismatch(
        mismatches,
        "source_cpp_sha256",
        sha256(cpp_path),
        declaration.get("source_cpp_sha256"),
    )
    mismatch(
        mismatches,
        "source_method_count",
        len(source_names),
        declaration.get("source_method_count"),
    )
    mismatch(
        mismatches,
        "source_method_uniqueness",
        len(source_names),
        len(set(source_names)),
    )

    group_ids = [group.get("id") for group in groups]
    mismatch(mismatches, "group_id_uniqueness", len(group_ids), len(set(group_ids)))
    declared_names = [name for group in groups for name in group.get("methods", [])]
    mismatch(
        mismatches,
        "declared_method_uniqueness",
        len(declared_names),
        len(set(declared_names)),
    )
    mismatch(
        mismatches,
        "declared_methods",
        sorted(source_names),
        sorted(declared_names),
    )

    known_gaps = declaration.get("known_gaps", [])
    mismatch(mismatches, "known_gaps_list", True, isinstance(known_gaps, list))
    if not isinstance(known_gaps, list):
        known_gaps = []
    gap_ids = [
        gap.get("id")
        for gap in known_gaps
        if isinstance(gap, dict) and isinstance(gap.get("id"), str)
    ]
    mismatch(mismatches, "known_gap_id_uniqueness", len(gap_ids), len(set(gap_ids)))
    for index, gap in enumerate(known_gaps):
        if not isinstance(gap, dict):
            mismatch(mismatches, f"known_gap.{index}.object", True, False)
            continue
        label = f'known_gap.{gap.get("id", index)}'
        mismatch(
            mismatches,
            f"{label}.id_nonempty",
            True,
            isinstance(gap.get("id"), str) and bool(gap["id"].strip()),
        )
        mismatch(
            mismatches,
            f"{label}.kind_valid",
            True,
            isinstance(gap.get("kind"), str) and gap["kind"] in GAP_KINDS,
        )
        mismatch(
            mismatches,
            f"{label}.description_nonempty",
            True,
            isinstance(gap.get("description"), str)
            and bool(gap["description"].strip()),
        )
        methods = gap.get("methods")
        mismatch(
            mismatches,
            f"{label}.methods",
            True,
            isinstance(methods, list)
            and bool(methods)
            and all(isinstance(name, str) and name in source_names for name in methods)
            and len(methods) == len(set(methods)),
        )

    checked_reports: set[str] = set()
    focused_checked_reports: set[str] = set()
    for group in groups:
        group_id = group.get("id", "<missing>")
        label = f"group.{group_id}"
        status = group.get("status")
        mismatch(mismatches, f"{label}.status_valid", True, status in STATUSES)
        mismatch(
            mismatches,
            f"{label}.description_nonempty",
            True,
            bool(group.get("description")),
        )
        implementations = group.get("implementation", [])
        evidence_rows = group.get("evidence", [])
        if status == "runtime-proven":
            mismatch(mismatches, f"{label}.implementation_required", True, bool(implementations))
            mismatch(mismatches, f"{label}.evidence_required", True, bool(evidence_rows))
        elif status == "implementation-only":
            mismatch(mismatches, f"{label}.implementation_required", True, bool(implementations))
            mismatch(mismatches, f"{label}.evidence_forbidden", [], evidence_rows)
        elif status == "unmapped":
            mismatch(mismatches, f"{label}.implementation_forbidden", [], implementations)
            mismatch(mismatches, f"{label}.evidence_forbidden", [], evidence_rows)

        for source in implementations:
            source_path = repo_path(repo_root, source["path"])
            mismatch(
                mismatches,
                f'{label}.source_exists.{source["path"]}',
                True,
                source_path.is_file(),
            )
            text = source_path.read_text(encoding="utf-8") if source_path.is_file() else ""
            for anchor in source.get("anchors", []):
                mismatch(
                    mismatches,
                    f'{label}.source_anchor.{source["path"]}.{anchor}',
                    True,
                    anchor in text,
                )

        for evidence in evidence_rows:
            report_path = repo_path(repo_root, evidence["path"])
            mismatch(
                mismatches,
                f'{label}.evidence_exists.{evidence["path"]}',
                True,
                report_path.is_file(),
            )
            if not report_path.is_file():
                continue
            mismatch(
                mismatches,
                f'{label}.evidence_sha256.{evidence["path"]}',
                evidence["sha256"],
                sha256(report_path),
            )
            try:
                report = json.loads(report_path.read_text(encoding="utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError) as error:
                mismatches.append(
                    {
                        "field": f'{label}.evidence_json.{evidence["path"]}',
                        "expected": "valid JSON",
                        "actual": str(error),
                    }
                )
                continue
            mismatch(
                mismatches,
                f'{label}.evidence_passed.{evidence["path"]}',
                True,
                evidence_passed(report),
            )
            for assertion in evidence.get("assertions", []):
                try:
                    actual = value_at_path(report, assertion["path"])
                except (KeyError, IndexError, TypeError, ValueError) as error:
                    actual = {"unresolved": str(error)}
                mismatch(
                    mismatches,
                    f'{label}.assertion.{evidence["path"]}.{assertion["path"]}',
                    assertion["equals"],
                    actual,
                )
            checked_reports.add(evidence["path"])

    for gap in known_gaps:
        if not isinstance(gap, dict) or "focused_evidence" not in gap:
            continue
        label = f'known_gap.{gap.get("id", "<missing>")}'
        focused_rows = gap["focused_evidence"]
        mismatch(
            mismatches,
            f"{label}.focused_evidence_list",
            True,
            isinstance(focused_rows, list) and bool(focused_rows),
        )
        if not isinstance(focused_rows, list):
            continue
        for index, evidence in enumerate(focused_rows):
            if not isinstance(evidence, dict):
                mismatch(mismatches, f"{label}.focused_evidence.{index}.object", True, False)
                continue
            path = evidence.get("path")
            digest = evidence.get("sha256")
            if not isinstance(path, str) or not path or not isinstance(digest, str):
                mismatch(mismatches, f"{label}.focused_evidence.{index}.identity", True, False)
                continue
            try:
                report_path = repo_path(repo_root, path)
            except ValueError:
                mismatch(mismatches, f"{label}.focused_evidence.{index}.repo_path", True, False)
                continue
            mismatch(mismatches, f"{label}.evidence_exists.{path}", True, report_path.is_file())
            if not report_path.is_file():
                continue
            mismatch(mismatches, f"{label}.evidence_sha256.{path}", digest, sha256(report_path))
            try:
                report = json.loads(report_path.read_text(encoding="utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError) as error:
                mismatches.append(
                    {
                        "field": f"{label}.evidence_json.{path}",
                        "expected": "valid JSON",
                        "actual": str(error),
                    }
                )
                continue
            expected_status = evidence.get("report_status", "focused-passed")
            mismatch(
                mismatches,
                f"{label}.focused_expected_status.{path}",
                True,
                expected_status in {"focused-passed", "passed"},
            )
            mismatch(
                mismatches,
                f"{label}.focused_status.{path}",
                expected_status,
                report.get("status"),
            )
            assertions = evidence.get("assertions")
            mismatch(
                mismatches,
                f"{label}.focused_assertions.{path}",
                True,
                isinstance(assertions, list) and bool(assertions),
            )
            if not isinstance(assertions, list):
                continue
            for assertion_index, assertion in enumerate(assertions):
                if (
                    not isinstance(assertion, dict)
                    or not isinstance(assertion.get("path"), str)
                    or not assertion["path"]
                    or "equals" not in assertion
                ):
                    mismatch(
                        mismatches,
                        f"{label}.focused_assertion.{path}.{assertion_index}",
                        True,
                        False,
                    )
                    continue
                try:
                    actual = value_at_path(report, assertion["path"])
                except (KeyError, IndexError, TypeError, ValueError) as error:
                    actual = {"unresolved": str(error)}
                mismatch(
                    mismatches,
                    f'{label}.assertion.{path}.{assertion["path"]}',
                    assertion["equals"],
                    actual,
                )
            checked_reports.add(path)
            focused_checked_reports.add(path)

    status_counts = {
        status: sum(
            len(group.get("methods", []))
            for group in groups
            if group.get("status") == status
        )
        for status in sorted(STATUSES)
    }
    parity_complete = status_counts["runtime-proven"] == len(source_names) and not known_gaps
    return {
        "format": "xlqy-assistant-behavior-parity-audit",
        "schema_version": 1,
        "inputs": {
            "cpp": str(cpp_path.resolve()),
            "cpp_sha256": sha256(cpp_path),
            "declaration": str(declaration_path.resolve()),
            "declaration_sha256": sha256(declaration_path),
        },
        "counts": {
            "source_methods": len(source_names),
            "declared_methods": len(declared_names),
            "groups": len(groups),
            "evidence_reports": len(checked_reports),
            "focused_evidence_reports": len(focused_checked_reports),
            "known_gaps": len(known_gaps),
            **status_counts,
            "mismatches": len(mismatches),
        },
        "gaps": [
            {
                "id": group.get("id"),
                "status": group.get("status"),
                "methods": group.get("methods", []),
            }
            for group in groups
            if group.get("status") != "runtime-proven"
        ] + known_gaps,
        "parity_status": "complete" if parity_complete else "incomplete",
        "mismatches": mismatches,
        "status": "passed" if not mismatches else "failed",
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--cpp", type=Path, required=True)
    parser.add_argument("--declaration", type=Path, required=True)
    parser.add_argument("--repo-root", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.out.exists():
        raise ValueError("output must be a fresh immutable path")
    report = build_audit(args.cpp, args.declaration, args.repo_root)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(json.dumps({"status": report["status"], **report["counts"]}))
    return 0 if report["status"] == "passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())
