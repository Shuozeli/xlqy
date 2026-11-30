#!/usr/bin/env python3
"""Collect the glossary source terms (proper nouns + core system terms).

Reads data/ declarations read-only and writes a deduplicated, versioned list
of {zh, category, contexts} to data/i18n/work/glossary/sources.json. One Chinese
string appears once; its primary category is the highest priority category it
occurs in, other occurrences are kept as `also`.

Usage: uv run python tools/i18n/llm/build_glossary_sources.py
"""
from __future__ import annotations

import hashlib
import json
import re
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
DATA = ROOT / "data"
OUT = DATA / "i18n" / "work" / "glossary" / "sources.json"
CORE = Path(__file__).with_name("core_terms.json")

CJK = re.compile(r"[㐀-鿿]")
SERIES = re.compile(r"^(【[^】]+】)(.*)$")

# Primary-category priority (earlier wins when a string occurs in several).
PRIORITY = [
    "core", "map", "skill", "mount", "pet", "task_series", "task_title",
    "npc", "monster", "item", "item_quest",
]


def has_cjk(s: str | None) -> bool:
    return bool(s) and bool(CJK.search(s))


class Fb:
    """Minimal size-prefixed FlatBuffers table reader."""

    def __init__(self, path: Path):
        self.b = path.read_bytes()

    def u32(self, o):
        return struct.unpack_from("<I", self.b, o)[0]

    def root(self):
        return self.table(4 + self.u32(4))

    def table(self, pos):
        b = self.b
        vt = pos - struct.unpack_from("<i", b, pos)[0]
        vlen = struct.unpack_from("<H", b, vt)[0]

        def field(i):
            off = 4 + 2 * i
            if off >= vlen:
                return None
            fo = struct.unpack_from("<H", b, vt + off)[0]
            return pos + fo if fo else None

        return field

    def string(self, p):
        if p is None:
            return None
        s = p + self.u32(p)
        n = self.u32(s)
        return self.b[s + 4 : s + 4 + n].decode("utf-8")

    def vec(self, p):
        if p is None:
            return []
        v = p + self.u32(p)
        return [v + 4 + 4 * i for i in range(self.u32(v))]

    def sub(self, p):
        return self.table(p + self.u32(p))

    def i32(self, p):
        return 0 if p is None else struct.unpack_from("<i", self.b, p)[0]


class Collector:
    def __init__(self):
        self.terms: dict[str, dict] = {}

    def add(self, zh, category, context="", source=""):
        if not isinstance(zh, str):
            return
        zh = zh.strip()
        if not has_cjk(zh) or len(zh) > 40:
            return
        t = self.terms.setdefault(zh, {"zh": zh, "cats": {}, "sources": set()})
        ctxs = t["cats"].setdefault(category, [])
        context = re.sub(r"\s+", " ", context or "").strip()
        if context and context not in ctxs and len(ctxs) < 3:
            ctxs.append(context[:120])
        if source:
            t["sources"].add(source)

    def finish(self):
        out = []
        for zh, t in self.terms.items():
            cats = sorted(t["cats"], key=PRIORITY.index)
            primary = cats[0]
            ctx = []
            for c in cats:
                ctx.extend(t["cats"][c])
            out.append({
                "zh": zh,
                "category": primary,
                "also": cats[1:],
                "context": "; ".join(dict.fromkeys(ctx))[:240],
                "sources": sorted(t["sources"]),
                "source_hash": hashlib.sha256(zh.encode("utf-8")).hexdigest()[:16],
            })
        out.sort(key=lambda e: (PRIORITY.index(e["category"]), e["zh"]))
        return out


def items(c: Collector):
    fb = Fb(DATA / "items" / "catalogue.fbs")
    root = fb.root()
    for ip in fb.vec(root(12)):
        it = fb.sub(ip)
        name = fb.string(it(1))
        kind = fb.string(fb.sub(it(4))(1)) if it(4) else ""
        desc = fb.string(it(18)) or ""
        prof = fb.i32(fb.sub(it(6))(1)) if it(6) else 0
        ctx = f"{kind}" + (f", profession {['', '释家', '儒家', '道家'][prof] if 0 < prof < 4 else prof}" if prof else "")
        if desc and desc != "完成任务所需的物品":
            ctx += f": {desc}"
        cat = {"pet": "pet", "mount": "mount", "task": "item_quest"}.get(kind, "item")
        c.add(name, cat, ctx, "items/catalogue.fbs")


def pets_mounts(c: Collector):
    for p in json.loads((DATA / "pets" / "catalogue.json").read_text())["pets"]:
        c.add(p["name"], "pet", "pet", "pets/catalogue.json")
    for m in json.loads((DATA / "items" / "mounts.json").read_text())["mounts"]:
        c.add(m["name"], "mount", f"mount for {m.get('profession', '')}: {m.get('description', '')}", "items/mounts.json")


def skills(c: Collector):
    for f in sorted((DATA / "skills").rglob("*.json")):
        try:
            s = json.loads(f.read_text())
        except (json.JSONDecodeError, UnicodeDecodeError):
            continue
        if not isinstance(s, dict) or "name" not in s:
            continue
        ctx = f"{s.get('profession', '')} {s.get('school', '')} skill ({s.get('func_name', '')})"
        if s.get("description"):
            ctx += f": {s['description']}"
        c.add(s["name"], "skill", ctx, "skills/**")
        c.add(s.get("school"), "core", "skill school", "skills/**")
    summ = json.loads((DATA / "summons" / "catalogue.json").read_text())
    for s in summ.get("skills", []):
        c.add(s.get("name"), "skill", f"Taoist summon skill: {s.get('description', '')}", "summons/catalogue.json")
    gath = json.loads((DATA / "gathering" / "catalogue.json").read_text())
    for g in gath.get("categories", []):
        c.add(g.get("skill_display_name"), "skill", "life skill (gathering)", "gathering/catalogue.json")


def npcs_monsters(c: Collector):
    for n in json.loads((DATA / "npcs" / "catalogue.json").read_text())["npcs"]:
        ctx = "NPC" + (f" in {n['map_name']}" if n.get("map_name") else "") + (", shopkeeper" if n.get("has_shop") else "")
        c.add(n["name"], "npc", ctx, "npcs/catalogue.json")
    for t in json.loads((DATA / "monsters" / "templates.json").read_text()):
        tid = t.get("template_id", "")
        where = tid.split("/")[2] if tid.count("/") >= 3 else ""
        if t["entity_kind"] == "Enemy":
            c.add(t["name"], "monster", f"enemy level {t.get('level', 0)}" + (f" in {where}" if where else ""), "monsters/templates.json")
        else:
            c.add(t["name"], "npc", ("NPC" if t["entity_kind"] == "FriendlyNpc" else "interactive object") + (f" in {where}" if where else ""), "monsters/templates.json")
    for n in json.loads((DATA / "monsters" / "monsters.json").read_text()).get("unique_names", []):
        c.add(n, "monster", "enemy", "monsters/monsters.json")
    cat = json.loads((DATA / "monsters" / "catalogue.json").read_text())
    for s in cat.get("spawns", []):
        kind = s.get("entity_kind")
        c.add(s.get("name"), "monster" if kind == "Enemy" else "npc", "", "monsters/catalogue.json")


def maps(c: Collector):
    known = set()
    for m in json.loads((DATA / "maps" / "catalogue.json").read_text())["maps"]:
        c.add(m["name"], "map", f"map ({m.get('type_zh', '')}) in region {m.get('area', '')}", "maps/catalogue.json")
        c.add(m.get("area"), "map", "region / area containing several maps", "maps/catalogue.json")
        known.update([m["name"], m.get("area")])
    tp = json.loads((DATA / "tasks" / "task_presentation.json").read_text())
    for m in tp.get("maps", []):
        c.add(m.get("name"), "map", f"map in region {m.get('area', '')}", "tasks/task_presentation.json")
        c.add(m.get("area"), "map", "region / area", "tasks/task_presentation.json")
    for p in (DATA / "maps").glob("*.xmap"):
        c.add(p.stem, "map", "map", "maps/*.xmap")


def tasks(c: Collector):
    tp = json.loads((DATA / "tasks" / "task_presentation.json").read_text())
    ids = [t["id"] for t in tp["tasks"]]
    for t in tp["tasks"]:
        for st in t.get("steps", []):
            for n in st.get("npc_names", []) or []:
                c.add(n, "npc", "quest NPC", "tasks/task_presentation.json")
        if t.get("task_type", "").startswith("【"):
            c.add(t["task_type"], "task_series", "quest series name (shown in brackets)", "tasks/task_presentation.json")
    for o in tp.get("offer_npcs", []):
        c.add(o.get("name"), "npc", "quest giver NPC", "tasks/task_presentation.json")
        for r in o.get("rows", []):
            ids.append(r.get("task_id", ""))
    for q in json.loads((DATA / "quests" / "catalogue.json").read_text())["quests"]:
        ids.append(q["id"])
    for tid in ids:
        tid = (tid or "").strip()
        m = SERIES.match(tid)
        if m:
            c.add(m.group(1), "task_series", "quest series name (shown in brackets)", "tasks")
            if m.group(2):
                c.add(m.group(2), "task_title", f"quest title in series {m.group(1)}", "tasks")
        else:
            c.add(tid, "task_title", "quest title", "tasks")


UNIT_KIND = {"npc": "npc", "monster": "monster", "pet": "pet", "map": "map",
             "item": "item", "skill": "skill", "school": "core", "term": "core"}


def units(c: Collector):
    """Every unit of the Phase 0 inventory (data/i18n/source/units.glossary.json),
    so the exported catalog covers all glossary keys."""
    path = DATA / "i18n" / "source" / "units.glossary.json"
    if not path.exists():
        return
    doc = json.loads(path.read_text())
    if doc.get("schema_version") != 1 or doc.get("domain") != "glossary":
        raise SystemExit(f"{path}: unknown schema/domain")
    for u in doc["units"]:
        ctx = u.get("context") or {}
        kinds = ctx.get("kinds") or []
        where = ", ".join((ctx.get("where") or [])[:2])
        fields = ",".join(ctx.get("fields") or [])
        note = f"{'/'.join(kinds)} ({fields}) from {where}"
        src = u["source"].strip()
        if src in c.terms:
            continue  # already collected with a richer category/context
        if "task" in kinds:
            m = SERIES.match(src)
            if m:
                c.add(m.group(1), "task_series", "quest series name (shown in brackets)", "units.glossary")
                if m.group(2):
                    c.add(m.group(2), "task_title", f"quest title in series {m.group(1)}", "units.glossary")
            else:
                c.add(src, "task_title", note, "units.glossary")
            continue
        cat = next((UNIT_KIND[k] for k in kinds if k in UNIT_KIND), "npc")
        c.add(src, cat, note, "units.glossary")


def core(c: Collector):
    for t in json.loads(CORE.read_text())["terms"]:
        c.add(t["zh"], "core", f"{t['kind']}: {t['note']}", "core_terms.json")


def main():
    c = Collector()
    core(c)
    maps(c)
    skills(c)
    pets_mounts(c)
    tasks(c)
    npcs_monsters(c)
    items(c)
    units(c)
    entries = c.finish()
    counts = {}
    for e in entries:
        counts[e["category"]] = counts.get(e["category"], 0) + 1
    OUT.parent.mkdir(parents=True, exist_ok=True)
    doc = {
        "format": "xlqy-i18n-glossary-sources",
        "version": 1,
        "generated_by": "tools/i18n/llm/build_glossary_sources.py",
        "counts": counts,
        "total": len(entries),
        "entries": entries,
    }
    OUT.write_text(json.dumps(doc, ensure_ascii=False, indent=1) + "\n")
    print(json.dumps(counts, ensure_ascii=False), "total", len(entries), file=sys.stderr)


if __name__ == "__main__":
    main()
