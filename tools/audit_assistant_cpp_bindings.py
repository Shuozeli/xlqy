"""Audit Assistant form bindings against the original Delphi C++ source."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
from pathlib import Path
from typing import Any

GETTER_ASSIGNMENT = re.compile(
    r"(?P<control>[A-Za-z0-9_]+)->(?P<property>Checked|ItemIndex|Text)\s*=\s*"
    r'm_IniFile\.Get(?P<getter>Int|Str)\(\s*"(?P<section>[^"]+)",\s*'
    r'"(?P<key>[^"]+)",\s*(?P<default>"(?:\\.|[^"])*"|-?[0-9]+)\s*\)\s*;',
    re.MULTILINE,
)


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def decode_default(getter: str, value: str) -> int | str:
    if getter == "Int":
        return int(value)
    return json.loads(value)


def parse_source_bindings(path: Path) -> list[dict[str, Any]]:
    source = path.read_text(encoding="utf-8")
    bindings = []
    for match in GETTER_ASSIGNMENT.finditer(source):
        row = match.groupdict()
        getter = row.pop("getter")
        row["default"] = decode_default(getter, row["default"])
        row["getter"] = getter
        bindings.append(row)
    return bindings


def declaration_bindings(declaration: dict[str, Any]) -> list[dict[str, Any]]:
    rows = []
    for tab in declaration["tabs"]:
        for control in tab["controls"]:
            if "binding" not in control:
                continue
            rows.append({"control": control["name"], **control["binding"]})
    return rows


def comparable_source_binding(row: dict[str, Any]) -> dict[str, Any]:
    return {
        "control": row["control"],
        "property": row["property"],
        "section": row["section"],
        "key": row["key"],
        "default": row["default"],
    }


def index_unique(
    rows: list[dict[str, Any]], label: str, mismatches: list[dict[str, Any]]
) -> dict[str, dict[str, Any]]:
    result = {}
    for row in rows:
        control = row["control"]
        if control in result:
            mismatches.append(
                {
                    "field": f"{label}.duplicate_control",
                    "expected": "one binding per control",
                    "actual": control,
                }
            )
        result[control] = row
    return result


def mismatch(
    rows: list[dict[str, Any]], label: str, expected: Any, actual: Any
) -> None:
    if expected != actual:
        rows.append({"field": label, "expected": expected, "actual": actual})


def build_audit(cpp_path: Path, declaration_path: Path) -> dict[str, Any]:
    declaration = json.loads(declaration_path.read_text(encoding="utf-8"))
    source_rows = parse_source_bindings(cpp_path)
    declared_rows = declaration_bindings(declaration)
    mismatches: list[dict[str, Any]] = []
    source_by_control = index_unique(source_rows, "source", mismatches)
    declared_by_control = index_unique(declared_rows, "declaration", mismatches)

    mismatch(
        mismatches,
        "binding_source_sha256",
        sha256(cpp_path),
        declaration.get("binding_source_sha256"),
    )
    mismatch(
        mismatches,
        "binding_count",
        len(source_rows),
        declaration.get("binding_count"),
    )
    mismatch(
        mismatches,
        "bound_sections",
        sorted({row["section"] for row in source_rows}),
        sorted(declaration.get("bound_sections", [])),
    )
    mismatch(
        mismatches,
        "binding_controls",
        sorted(source_by_control),
        sorted(declared_by_control),
    )
    for control in sorted(source_by_control.keys() & declared_by_control.keys()):
        mismatch(
            mismatches,
            f"binding.{control}",
            comparable_source_binding(source_by_control[control]),
            declared_by_control[control],
        )

    return {
        "format": "xlqy-assistant-cpp-binding-audit",
        "schema_version": 1,
        "inputs": {
            "cpp": str(cpp_path.resolve()),
            "cpp_sha256": sha256(cpp_path),
            "declaration": str(declaration_path.resolve()),
            "declaration_sha256": sha256(declaration_path),
        },
        "counts": {
            "source_bindings": len(source_rows),
            "declared_bindings": len(declared_rows),
            "bound_sections": len({row["section"] for row in source_rows}),
            "mismatches": len(mismatches),
        },
        "mismatches": mismatches,
        "status": "passed" if not mismatches else "failed",
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--cpp", type=Path, required=True)
    parser.add_argument("--declaration", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.out.exists():
        raise ValueError("output must be a fresh immutable path")
    report = build_audit(args.cpp, args.declaration)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(json.dumps({"status": report["status"], **report["counts"]}))
    return 0 if report["status"] == "passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())
