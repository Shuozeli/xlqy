"""Audit the Web Assistant declaration against an original Delphi DFM file."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

OBJECT = re.compile(r"^\s*object\s+([A-Za-z0-9_]+):\s+([A-Za-z0-9_]+)\s*$")
PROPERTY = re.compile(r"^\s*([A-Za-z0-9_.]+)\s*=\s*(.*)$")
STRING_TOKEN = re.compile(r"#([0-9]+)|'((?:''|[^'])*)'")
INTEGER = re.compile(r"^-?[0-9]+$")
EVENT_PROPERTY = re.compile(r"^On[A-Z][A-Za-z0-9_]*$")


@dataclass
class DfmObject:
    name: str
    type: str
    properties: dict[str, Any] = field(default_factory=dict)
    children: list[DfmObject] = field(default_factory=list)


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def decode_delphi_string(value: str) -> str:
    """Decode Delphi quoted/codepoint string expressions without evaluating code."""

    tokens = list(STRING_TOKEN.finditer(value))
    if not tokens:
        return value
    remainder = STRING_TOKEN.sub("", value).replace("+", "").strip()
    if remainder:
        return value
    pieces = []
    for token in tokens:
        if token.group(1) is not None:
            pieces.append(chr(int(token.group(1))))
        else:
            pieces.append((token.group(2) or "").replace("''", "'"))
    return "".join(pieces)


def decode_scalar(value: str) -> Any:
    if INTEGER.fullmatch(value):
        return int(value)
    if value in {"True", "False"}:
        return value == "True"
    return decode_delphi_string(value)


def decode_string_list(lines: list[str]) -> list[str]:
    values = []
    expression = ""
    for line in lines:
        expression += line.strip()
        if expression.endswith("+"):
            continue
        if expression:
            values.append(decode_delphi_string(expression))
        expression = ""
    if expression:
        values.append(decode_delphi_string(expression))
    return values


def parse_dfm(path: Path) -> DfmObject:
    lines = path.read_text(encoding="latin-1").splitlines()
    stack: list[DfmObject] = []
    root = None
    index = 0
    while index < len(lines):
        line = lines[index]
        match = OBJECT.match(line)
        if match:
            node = DfmObject(match.group(1), match.group(2))
            if stack:
                stack[-1].children.append(node)
            elif root is None:
                root = node
            else:
                raise ValueError("DFM has multiple root objects")
            stack.append(node)
            index += 1
            continue
        stripped = line.strip()
        if stripped == "end":
            if not stack:
                raise ValueError("DFM has an unmatched end")
            stack.pop()
            index += 1
            continue
        prop = PROPERTY.match(line)
        if prop and stack:
            name, raw = prop.groups()
            if raw == "(":
                items = []
                index += 1
                while index < len(lines):
                    item = lines[index].strip()
                    finished = item.endswith(")")
                    if finished:
                        item = item[:-1].rstrip()
                    if item:
                        items.append(item)
                    index += 1
                    if finished:
                        break
                else:
                    raise ValueError(f"unterminated string list: {name}")
                stack[-1].properties[name] = decode_string_list(items)
                continue
            if raw in {"<", "{"}:
                terminal = ">" if raw == "<" else "}"
                index += 1
                while index < len(lines) and not lines[index].strip().endswith(
                    terminal
                ):
                    index += 1
                if index == len(lines):
                    raise ValueError(f"unterminated collection: {name}")
                index += 1
                continue
            stack[-1].properties[name] = decode_scalar(raw)
        index += 1
    if root is None or stack:
        raise ValueError("DFM object tree is incomplete")
    return root


def object_count(node: DfmObject) -> int:
    return 1 + sum(object_count(child) for child in node.children)


def source_events(root: DfmObject) -> list[dict[str, str]]:
    """Return every explicit Delphi event binding in source tree order."""

    events: list[dict[str, str]] = []

    def visit(node: DfmObject) -> None:
        for property_name, handler in node.properties.items():
            if EVENT_PROPERTY.fullmatch(property_name):
                events.append(
                    {
                        "control": node.name,
                        "property": property_name,
                        "handler": str(handler),
                    }
                )
        for nested in node.children:
            visit(nested)

    visit(root)
    return events


def child(node: DfmObject, *, type: str) -> DfmObject:
    matches = [candidate for candidate in node.children if candidate.type == type]
    if len(matches) != 1:
        raise ValueError(f"expected one {type}, found {len(matches)}")
    return matches[0]


def flatten_tab(tab: DfmObject) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []

    def visit(node: DfmObject, parent_left: int, parent_top: int) -> None:
        left = parent_left + int(node.properties.get("Left", 0))
        top = parent_top + int(node.properties.get("Top", 0))
        row = {"name": node.name, "type": node.type, **node.properties}
        if "Left" in node.properties:
            row["Left"] = left
        if "Top" in node.properties:
            row["Top"] = top
        rows.append(row)
        for nested in node.children:
            visit(nested, left, top)

    for control in tab.children:
        visit(control, 0, 0)
    return rows


def mismatch(
    rows: list[dict[str, Any]], label: str, expected: Any, actual: Any
) -> None:
    if expected != actual:
        rows.append({"field": label, "expected": expected, "actual": actual})


def compare_controls(
    mismatches: list[dict[str, Any]],
    scope: str,
    source: list[dict[str, Any]],
    declared: list[dict[str, Any]],
) -> None:
    source_by_name = {row["name"]: row for row in source}
    declared_by_name = {row["name"]: row for row in declared}
    mismatch(
        mismatches,
        f"{scope}.control_names",
        sorted(source_by_name),
        sorted(declared_by_name),
    )
    comparable = {
        "type",
        "Left",
        "Top",
        "Width",
        "Height",
        "Caption",
        "TabOrder",
        "Text",
        "ItemIndex",
        "Items.Strings",
    }
    for name in sorted(source_by_name.keys() & declared_by_name.keys()):
        original = source_by_name[name]
        export = declared_by_name[name]
        for field_name in sorted(comparable & export.keys()):
            mismatch(
                mismatches,
                f"{scope}.{name}.{field_name}",
                original.get(field_name),
                export[field_name],
            )


def build_audit(dfm_path: Path, declaration_path: Path) -> dict[str, Any]:
    root = parse_dfm(dfm_path)
    declaration = json.loads(declaration_path.read_text(encoding="utf-8"))
    events = source_events(root)
    page_control = child(root, type="TPageControl")
    tabs = [node for node in page_control.children if node.type == "TTabSheet"]
    mismatches: list[dict[str, Any]] = []

    mismatch(
        mismatches, "source_sha256", sha256(dfm_path), declaration["source_sha256"]
    )
    mismatch(
        mismatches, "caption", root.properties.get("Caption"), declaration["caption"]
    )
    mismatch(
        mismatches,
        "client_width",
        root.properties.get("ClientWidth"),
        declaration["client_width"],
    )
    mismatch(
        mismatches,
        "client_height",
        root.properties.get("ClientHeight"),
        declaration["client_height"],
    )
    mismatch(
        mismatches,
        "control_count",
        object_count(root) - 1,
        declaration["control_count"],
    )
    mismatch(
        mismatches,
        "tab_names",
        [tab.name for tab in tabs],
        [tab["name"] for tab in declaration["tabs"]],
    )

    source_page_count = 0
    for original_tab, export_tab in zip(tabs, declaration["tabs"], strict=True):
        mismatch(
            mismatches,
            f"tab.{original_tab.name}.caption",
            original_tab.properties.get("Caption"),
            export_tab["caption"],
        )
        source_controls = flatten_tab(original_tab)
        source_page_count += len(source_controls)
        compare_controls(
            mismatches,
            f"tab.{original_tab.name}",
            source_controls,
            export_tab["controls"],
        )

    form_source = [
        {"name": node.name, "type": node.type, **node.properties}
        for node in root.children
        if node.type not in {"TPageControl", "TOpenDialog", "TSaveDialog"}
    ]
    compare_controls(mismatches, "form", form_source, declaration["form_controls"])
    non_visual = [
        node.type
        for node in root.children
        if node.type in {"TOpenDialog", "TSaveDialog"}
    ]
    mismatch(mismatches, "non_visual", non_visual, declaration["non_visual"])
    mismatch(
        mismatches,
        "page_control_count",
        source_page_count,
        declaration["page_control_count"],
    )
    mismatch(
        mismatches,
        "form_control_count",
        len(form_source),
        declaration["form_control_count"],
    )
    mismatch(mismatches, "event_count", len(events), declaration.get("event_count"))
    mismatch(mismatches, "events", events, declaration.get("events"))

    return {
        "format": "xlqy-assistant-dfm-declaration-audit",
        "schema_version": 1,
        "inputs": {
            "dfm": str(dfm_path.resolve()),
            "dfm_sha256": sha256(dfm_path),
            "declaration": str(declaration_path.resolve()),
            "declaration_sha256": sha256(declaration_path),
        },
        "counts": {
            "source_objects_without_root": object_count(root) - 1,
            "source_tabs": len(tabs),
            "source_page_controls": source_page_count,
            "source_form_controls": len(form_source),
            "source_non_visual": len(non_visual),
            "source_events": len(events),
            "mismatches": len(mismatches),
        },
        "mismatches": mismatches,
        "status": "passed" if not mismatches else "failed",
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dfm", type=Path, required=True)
    parser.add_argument("--declaration", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.out.exists():
        raise ValueError("output must be a fresh immutable path")
    report = build_audit(args.dfm, args.declaration)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(json.dumps({"status": report["status"], **report["counts"]}))
    return 0 if report["status"] == "passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())
