#!/usr/bin/env python3
"""Render data/i18n/work/glossary/review.md from glossary.json.

The sheet lists the main naming conventions (core vocabulary, quality
ladders, professions, quest series, regions) and every flagged or
low-confidence term so a human can lock them.

Usage: uv run python tools/i18n/llm/write_review_sheet.py
"""
from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
GDIR = ROOT / "data" / "i18n" / "work" / "glossary"
CORE = json.loads((Path(__file__).with_name("core_terms.json")).read_text())

CORE_GROUPS = [
    ("Professions and sects", ["profession"]),
    ("Factions and realms (仙/魔)", ["alignment"]),
    ("Progression", ["progression"]),
    ("Equipment and pet quality ladders", ["quality"]),
    ("Currencies", ["currency"]),
    ("Stats", ["stat"]),
    ("Elements and skill schools", ["element"]),
    ("Item kinds and slots", ["item_slot"]),
    ("Game systems", ["system", "title"]),
    ("Chat channels", ["chat"]),
    ("Quest types", ["task_type"]),
]


def esc(s: str) -> str:
    return str(s).replace("|", "\\|").replace("\n", " ")


def main():
    doc = json.loads((GDIR / "glossary.json").read_text())
    if doc.get("format") != "xlqy-i18n-glossary" or doc.get("version") != 1:
        raise SystemExit("glossary.json: unknown format/version")
    entries = doc["entries"]
    by_zh = {e["zh"]: e for e in entries}
    kinds = {t["zh"]: t["kind"] for t in CORE["terms"]}

    L = []
    L.append("# English glossary review sheet")
    L.append("")
    L.append(f"Generated from `glossary.json` ({doc['date']}, prompt `{doc['prompt_version']}`, "
             f"bulk model `{doc['models']['bulk']}`, review model `{doc['models']['review']}`). "
             "Regenerate with `uv run python tools/i18n/llm/write_review_sheet.py`.")
    L.append("")
    L.append("How to use: edit the compiled catalog `data/i18n/en/glossary.json` (the file the build "
             "reads): change `target` and set `status` to `locked` (or `reviewed` to accept the "
             "machine text). `translate_glossary.py` and `export_catalog.py` never overwrite "
             "`reviewed`/`locked` entries, and later translation batches reuse them. Flagged entries "
             "are exported as `machine` with `checks: [\"flagged\"]`. Many review flags are only "
             "length warnings (over 16 characters).")
    L.append("")
    L.append("Pipeline: `build_glossary_sources.py` -> `translate_glossary.py` (configured via "
             "`tools/i18n/llm/config.json` or `~/.config/xlqy-ops/llm-config.json`) -> `export_catalog.py` -> this sheet.")
    L.append("")
    L.append("## Counts")
    L.append("")
    L.append("| Category | Terms | Flagged | Over 16 chars |")
    L.append("|---|---:|---:|---:|")
    tot = [0, 0, 0]
    for cat, c in doc["counts"].items():
        L.append(f"| {cat} | {c['total']} | {c['flagged']} | {c['long']} |")
        tot = [tot[0] + c["total"], tot[1] + c["flagged"], tot[2] + c["long"]]
    L.append(f"| **total** | **{tot[0]}** | **{tot[1]}** | **{tot[2]}** |")
    L.append("")

    L.append("## 1. Conventions to lock first")
    L.append("")
    L.append("Naming rules (design D3): people and places in pinyin; monsters, items, skills, "
             "pets, mounts, titles by meaning; famous mythic figures by established English "
             "names; ASCII only; prefer at most 16 characters.")
    L.append("")
    for title, ks in CORE_GROUPS:
        rows = [e for e in entries if e["category"] == "core" and kinds.get(e["zh"]) in ks]
        if not rows:
            continue
        L.append(f"### {title}")
        L.append("")
        L.append("| zh | en | status | note |")
        L.append("|---|---|---|---|")
        for e in rows:
            note = e.get("flag_reason") or e.get("review_reason") or e.get("note") or ""
            L.append(f"| {e['zh']} | {esc(e['en'])} | {e['status']} | {esc(note)[:140]} |")
        L.append("")
    other_core = [e for e in entries if e["category"] == "core" and e["zh"] not in kinds]
    if other_core:
        L.append("### Skill school tags (from skill data)")
        L.append("")
        L.append(", ".join(f"{e['zh']} = {esc(e['en'])}" for e in other_core))
        L.append("")
    L.append("### Quest series (task titles display as `[Series] Title`)")
    L.append("")
    L.append(", ".join(f"{e['zh']} = {esc(e['en'])}" for e in entries if e["category"] == "task_series"))
    L.append("")
    L.append("### Maps and regions")
    L.append("")
    L.append(", ".join(f"{e['zh']} = {esc(e['en'])}" for e in entries if e["category"] == "map"))
    L.append("")
    conv = doc.get("review_conventions", {})
    if conv:
        L.append("### Conventions reported by the review pass")
        L.append("")
        for cat, items in conv.items():
            if items:
                L.append(f"- **{cat}**: " + "; ".join(esc(x) for x in items[:12]))
        L.append("")

    L.append("## 2. Flagged terms")
    L.append("")
    L.append("Flagged by validation (no valid answer), the review pass, or an English collision. "
             "`alt` is the reviewer's alternative when it gave one.")
    L.append("")
    for cat in doc["counts"]:
        rows = [e for e in entries if e["category"] == cat and e["status"] == "flagged"]
        if not rows:
            continue
        L.append(f"### {cat} ({len(rows)})")
        L.append("")
        L.append("| zh | en | alt | reason | context |")
        L.append("|---|---|---|---|---|")
        for e in rows:
            L.append(f"| {e['zh']} | {esc(e['en'])} | {esc(e.get('alternative', ''))} | "
                     f"{esc(e.get('flag_reason', ''))[:160]} | {esc(e.get('context', ''))[:80]} |")
        L.append("")

    L.append("## 3. Changed by the consistency pass")
    L.append("")
    changed = [e for e in entries if e.get("machine_first")]
    L.append(f"{len(changed)} entries were changed by the review model "
             "(first machine rendering -> final). Spot-check a few.")
    L.append("")
    L.append("| category | zh | first | final | reason |")
    L.append("|---|---|---|---|---|")
    for e in changed[:400]:
        L.append(f"| {e['category']} | {e['zh']} | {esc(e['machine_first'])} | {esc(e['en'])} | "
                 f"{esc(e.get('review_reason', ''))[:120]} |")
    L.append("")

    L.append("## 4. Low confidence (not flagged)")
    L.append("")
    low = [e for e in entries if e["status"] != "flagged" and e.get("confidence") == "low"]
    L.append(", ".join(f"{e['zh']} = {esc(e['en'])}" for e in low) or "(none)")
    L.append("")
    L.append("## 5. Over 16 characters (may not fit fixed UI slots)")
    L.append("")
    longs = [e for e in entries if e.get("long")]
    L.append(", ".join(f"{e['zh']} = {esc(e['en'])} ({len(e['en'])})" for e in longs) or "(none)")
    L.append("")
    (GDIR / "review.md").write_text("\n".join(L))
    print(f"review.md: {tot[1]} flagged, {len(changed)} changed, {len(low)} low, {len(longs)} long")


if __name__ == "__main__":
    main()
