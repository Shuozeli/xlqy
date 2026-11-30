#!/usr/bin/env python3
"""Export the machine glossary into the compiled catalog format.

Reads the working glossary data/i18n/work/glossary/glossary.json and the
Phase 0 unit inventory data/i18n/source/units.glossary.json and writes
data/i18n/en/glossary.json in the format validated by
build_support/i18n_catalog.rs (schema_version 1, one entry per unit key).

- Keys and sources are taken verbatim from the inventory (some have stray
  whitespace); the lookup into the working glossary uses the stripped text.
- Full quest ids such as 【八仙】八仙元神 are composed from the series and
  title translations: "[Eight Immortals] ...".
- Entries already `reviewed` or `locked` in the existing catalog are kept
  unchanged. Flagged machine entries are exported as `machine` with
  checks ["flagged"] and the reason in `note`, so the review sheet stays the
  place to resolve them.
- Units without a valid translation are left out (shown in Chinese, counted
  as missing by tools/i18n/status.py).

Usage: uv run python tools/i18n/llm/export_catalog.py
"""
from __future__ import annotations

import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
WORK = ROOT / "data" / "i18n" / "work" / "glossary" / "glossary.json"
UNITS = ROOT / "data" / "i18n" / "source" / "units.glossary.json"
CATALOG = ROOT / "data" / "i18n" / "en" / "glossary.json"
CORE = json.loads(Path(__file__).with_name("core_terms.json").read_text())

KINDS = {"item", "npc", "monster", "pet", "map", "skill", "task", "school", "term"}
CATEGORY_KIND = {
    "core": "term", "map": "map", "task_series": "task", "task_title": "task",
    "skill": "skill", "pet": "pet", "mount": "item", "npc": "npc",
    "monster": "monster", "item": "item", "item_quest": "item",
}
SERIES = re.compile(r"^(【[^】]+】)(.+)$")
PRINTABLE = re.compile(r"^[\x20-\x7e]+$")


def sha(s: str) -> str:
    return hashlib.sha256(s.encode("utf-8")).hexdigest()


def main():
    work = json.loads(WORK.read_text())
    if work.get("format") != "xlqy-i18n-glossary" or work.get("version") != 1:
        raise SystemExit(f"{WORK}: unknown format/version")
    units = json.loads(UNITS.read_text())
    if units.get("schema_version") != 1 or units.get("domain") != "glossary":
        raise SystemExit(f"{UNITS}: unknown schema/domain")
    kept = {}
    if CATALOG.exists():
        cat = json.loads(CATALOG.read_text())
        if cat.get("schema_version") != 1 or cat.get("domain") != "glossary" or cat.get("locale") != "en":
            raise SystemExit(f"{CATALOG}: unknown schema/domain/locale")
        kept = {e["key"]: e for e in cat["entries"] if e.get("status") in ("reviewed", "locked")}

    gl = {e["zh"]: e for e in work["entries"]}
    school = {t["zh"] for t in CORE["terms"] if t["kind"] == "profession"}
    model = work["models"]["bulk"]
    out, missing = [], []
    for u in units["units"]:
        key, source = u["key"], u["source"]
        if sha(source) != u["source_sha256"]:
            raise SystemExit(f"units.glossary.json: hash mismatch for {source!r}")
        if key in kept:
            out.append(kept[key])
            continue
        zh = source.strip()
        e = gl.get(zh)
        target, flagged, reason, conf = "", False, "", "high"
        category = None
        if e and e.get("en"):
            target, category = e["en"], e["category"]
            flagged = e["status"] == "flagged"
            reason = e.get("flag_reason", "")
            conf = e.get("confidence", "medium")
        else:
            m = SERIES.match(zh)
            s, t = (gl.get(m.group(1)), gl.get(m.group(2))) if m else (None, None)
            if s and t and s.get("en") and t.get("en"):
                target, category = f"{s['en']} {t['en']}", "task_title"
                flagged = "flagged" in (s["status"], t["status"])
                reason = " ".join(x for x in (s.get("flag_reason", ""), t.get("flag_reason", "")) if x)
        if not target or not PRINTABLE.match(target):
            missing.append(source)
            continue
        kinds = (u.get("context") or {}).get("kinds") or []
        kind = next((k for k in kinds if k in KINDS), None) or (
            "school" if zh in school else CATEGORY_KIND.get(category, "term"))
        entry = {
            "key": key,
            "source": source,
            "source_sha256": u["source_sha256"],
            "target": target,
            "status": "machine",
            "kind": kind,
            "model": model,
            "prompt_version": work["prompt_version"],
            "checks": (["flagged"] if flagged else []) + ([f"confidence:{conf}"] if conf != "high" else []),
        }
        if flagged and reason:
            entry["note"] = reason[:300]
        out.append(entry)
    out.sort(key=lambda e: e["key"])
    doc = {
        "schema_version": 1,
        "locale": "en",
        "domain": "glossary",
        "glossary_version": work["glossary_version"],
        "entries": out,
    }
    CATALOG.write_text(json.dumps(doc, ensure_ascii=False, indent=2) + "\n")
    flagged = sum(1 for e in out if "flagged" in e.get("checks", []))
    print(f"catalog: {len(out)} entries ({flagged} flagged), {len(missing)} units missing", file=sys.stderr)
    if missing:
        print("missing:", ", ".join(missing[:40]), file=sys.stderr)


if __name__ == "__main__":
    main()
