"""Offline Assistant.dfm declaration gates shared by browser E2E tests."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ASSISTANT_FORM_DECLARATION = ROOT / "assets/data/assistant-form.json"
FOOTER_CONTROL_IDS = {
    "Button4": "assistant.save",
    "Button3": "assistant.close",
    "RunCheck": "assistant.start",
}


def load_source_footer_geometry(
    path: Path = ASSISTANT_FORM_DECLARATION,
) -> dict[str, dict[str, int]]:
    """Load the three form-level controls from the pinned Assistant DFM export."""
    declaration = json.loads(path.read_text(encoding="utf-8"))
    if declaration.get("schema_version") != 1:
        raise AssertionError("unsupported Assistant form declaration")
    controls = {control["name"]: control for control in declaration["form_controls"]}
    if set(controls) != set(FOOTER_CONTROL_IDS):
        raise AssertionError("Assistant form footer controls drifted")
    expected = {}
    for source_name, identifier in FOOTER_CONTROL_IDS.items():
        control = controls[source_name]
        geometry = {
            "x": control["Left"] * 100,
            "y": control["Top"] * 100,
            "width": control["Width"] * 100,
            "height": control["Height"] * 100,
        }
        if (
            geometry["x"] < 0
            or geometry["y"] < 0
            or geometry["x"] + geometry["width"]
            > declaration["client_width"] * 100
            or geometry["y"] + geometry["height"]
            > declaration["client_height"] * 100
        ):
            raise AssertionError(f"{source_name}: outside Assistant client area")
        expected[identifier] = geometry
    return expected


def validate_footer_geometry(nodes: list[dict]) -> dict[str, object]:
    """Keep the three always-visible footer targets at their DFM geometry."""
    expected = load_source_footer_geometry()
    rows: dict[str, dict] = {}
    for identifier, geometry in expected.items():
        matches = [
            node
            for node in nodes
            if node.get("id") == identifier and node.get("visible") is True
        ]
        if len(matches) != 1 or not matches[0].get("rect"):
            raise AssertionError(
                f"{identifier}: expected one visible Assistant footer target"
            )
        rect = matches[0]["rect"]
        actual = (rect["width"], rect["height"])
        size = (geometry["width"], geometry["height"])
        if any(abs(got - want) > 5 for got, want in zip(actual, size, strict=True)):
            raise AssertionError(
                f"{identifier}: expected DFM {size[0] / 100:.0f}x{size[1] / 100:.0f}, "
                f"got {actual[0] / 100:.2f}x{actual[1] / 100:.2f}"
            )
        rows[identifier] = rect
    source_anchor = expected["assistant.start"]
    actual_anchor = rows["assistant.start"]
    for identifier, geometry in expected.items():
        rect = rows[identifier]
        for axis in ("x", "y"):
            source_delta = geometry[axis] - source_anchor[axis]
            actual_delta = rect[axis] - actual_anchor[axis]
            if abs(source_delta - actual_delta) > 5:
                raise AssertionError(
                    f"{identifier}: expected relative DFM position "
                    f"({geometry['x'] / 100:.0f},{geometry['y'] / 100:.0f})"
                )
    return {
        "controls": rows,
        "source_exact": True,
        "source_relative_positions": True,
        "source_declaration": {
            "path": str(ASSISTANT_FORM_DECLARATION.relative_to(ROOT)),
            "sha256": hashlib.sha256(
                ASSISTANT_FORM_DECLARATION.read_bytes()
            ).hexdigest(),
        },
    }
