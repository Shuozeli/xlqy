#!/usr/bin/env python3
"""Width budgets and overflow report for translated Bevy UI strings (design §3.7, P1.6).

1. Every `tr!("...")` literal in the Bevy client UI (`client/src`) is paired
   with the nearest fixed rectangle in the code around it: `rect(x, y, w, h)`
   or a 4-number tuple `(x, y, w, h)` within a few lines. Its width minus a
   padding (4 px; 20 px next to a checkbox/radio) is the text budget.
2. The English text (data/i18n/en/ui.client.json) is measured with the
   song12 metrics: printable ASCII is a fixed 6 px cell, a hanzi 12 px
   (`KmDotFont`; the Rust check `i18n_layout_tests` measures the real
   glyph table). Placeholders count as 4 cells.
3. A slot overflows when the English is wider than the budget while the
   Chinese source fits it (a slot the Chinese already overflows is a wrapping
   or scrolling element, not a fixed label).

Writes data/i18n/work/layout/budgets.json (`xlqy-i18n-width-budgets` v1):
every budgeted slot (which `translate_domain.py --budgets` translates with a
`max_chars` limit) and the slots that still overflow.

    uv run tools/i18n/layout_budgets.py [--report]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from code_scan import _files, is_test_path, rust_literals, rust_unescape  # noqa: E402
from i18n_common import TOKEN, has_cjk, read_json, write_json  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "data/i18n/work/layout/budgets.json"
UI_ROOTS = ["client/src/screen_ui", "client/src/game_render", "client/src/platform/assistant_window"]
NUM = r"-?[0-9]+(?:\.[0-9]+)?"
EXPR = r"[^,()\n]{1,60}?"
RECT = re.compile(
    rf"(?:rect|Rect::from_x_y_ranges|source_rect)?\(\s*({EXPR})\s*,\s*({EXPR})\s*,\s*({NUM})\s*,\s*({NUM})\s*,?\s*\)"
)
WINDOW = 8
ASCII_PX, WIDE_PX, TOKEN_CELLS = 6, 12, 4


def text_px(text: str) -> int:
    widest = 0
    for line in text.split("\n"):
        width = 0
        cursor = 0
        for m in TOKEN.finditer(line):
            if m.group("escape") or m.group("tag"):
                continue
            width += sum(ASCII_PX if ord(c) < 128 else WIDE_PX for c in line[cursor:m.start()])
            width += TOKEN_CELLS * ASCII_PX
            cursor = m.end()
        width += sum(ASCII_PX if ord(c) < 128 else WIDE_PX for c in line[cursor:])
        widest = max(widest, width)
    return widest


def nearest_rect(lines: list[str], index: int):
    best = None
    for distance in range(0, WINDOW + 1):
        for k in (index - distance, index + distance):
            if not 0 <= k < len(lines):
                continue
            for m in RECT.finditer(lines[k]):
                w, h = float(m.group(3)), float(m.group(4))
                if not (6 <= w <= 800 and 8 <= h <= 40):
                    continue
                checkbox = any(word in " ".join(lines[max(0, k - 3):k + 4]).lower()
                               for word in ("checkbox", "radio"))
                best = (int(w), int(h), k + 1, checkbox)
                return best
    return best


def collect():
    catalog = {e["source"]: e for e in read_json(ROOT / "data/i18n/en/ui.client.json")["entries"]}
    slots = []
    for rel_root in UI_ROOTS:
        for path in sorted(_files(ROOT / rel_root, (".rs",))):
            rel = path.relative_to(ROOT).as_posix()
            if is_test_path(rel):
                continue
            src = path.read_text(encoding="utf-8")
            if not has_cjk(src):
                continue
            lines = src.split("\n")
            for start, body, raw, wrapped in rust_literals(src):
                if not wrapped:
                    continue
                text = body if raw else rust_unescape(body)
                line = src.count("\n", 0, start)
                found = nearest_rect(lines, line)
                if not found:
                    continue
                width, height, rect_line, checkbox = found
                budget = width - (20 if checkbox else 4)
                entry = catalog.get(text)
                target = entry["target"] if entry else None
                slots.append({
                    "domain": "ui.client", "source": text, "where": f"{rel}:{line + 1}",
                    "rect": f"{rel}:{rect_line}", "rect_width": width, "max_px": budget,
                    "zh_px": text_px(text), "en_px": text_px(target) if target else None,
                    "target": target,
                })
    return slots


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--report", action="store_true", help="print the overflow table")
    args = ap.parse_args()
    slots = collect()
    # one budget per source: the tightest slot it appears in
    by_source: dict[str, dict] = {}
    for slot in slots:
        prev = by_source.get(slot["source"])
        if prev is None or slot["max_px"] < prev["max_px"]:
            by_source[slot["source"]] = slot
    overflows = [s for s in by_source.values()
                 if s["en_px"] is not None and s["en_px"] > s["max_px"] and s["zh_px"] <= s["max_px"]]
    overflows.sort(key=lambda s: (s["where"], s["source"]))
    budgets = [{"domain": s["domain"], "source": s["source"], "max_px": s["max_px"], "where": s["where"]}
               for s in sorted(by_source.values(), key=lambda s: s["source"])]
    write_json(OUT, {
        "format": "xlqy-i18n-width-budgets", "version": 1,
        "generator": "tools/i18n/layout_budgets.py",
        "metrics": {"ascii_px": ASCII_PX, "wide_px": WIDE_PX, "placeholder_cells": TOKEN_CELLS},
        "budgets": budgets,
        "overflows": [{"domain": s["domain"], "source": s["source"], "target": s["target"], "en_px": s["en_px"],
                       "max_px": s["max_px"], "where": s["where"]} for s in overflows],
    })
    translated = sum(1 for s in by_source.values() if s["en_px"] is not None)
    print(f"{len(by_source)} budgeted UI strings ({translated} translated), {len(overflows)} overflow",
          file=sys.stderr)
    if args.report:
        for s in overflows:
            print(f"{s['en_px']:>4}>{s['max_px']:<4} {s['where']}  {s['source']} => {s['target']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
