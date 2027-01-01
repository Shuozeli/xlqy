"""Reproducible inventory of user-visible Chinese text (i18n Phase 0).

Writes the per-domain translation source catalogs
`data/i18n/source/units.<domain>.json` (Chinese source, SHA-256, context:
domain, where it comes from, ids, kinds, placeholders and the UI width
budget where known) and `data/i18n/source/summary.tsv` (the counts of
docs/design/i18n-english.md §1). Output is deterministic: rerunning on an
unchanged checkout rewrites identical files.

    uv run tools/i18n/inventory.py            # print the summary
    uv run tools/i18n/inventory.py --write    # also write data/i18n/source

The 知识问答 quiz bank (decision D6) was removed with the quiz on 2026-11-19
and is no longer counted.
"""

from __future__ import annotations

import argparse
import glob
import re
import sys
from collections import OrderedDict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from code_scan import scan_rust, scan_script  # noqa: E402
from i18n_common import (  # noqa: E402
    SCHEMA_VERSION,
    fbs_root,
    hanzi,
    has_cjk,
    placeholders,
    read_json,
    sha256,
    write_units_json,
)

ROOT = Path(__file__).resolve().parents[2]
MAX_CONTEXT = 3

# Original GBK byte caps (VM) -> pixel budget at 6 px per byte (song12).
CHOICE_COLUMN_BYTES = 20
CHOICE_TITLE_BYTES = 50

V3_TEXT_FIELDS = {"name", "item_name", "label", "description", "condition_text", "tier_label",
                  "material_tier_label"}


class Domain:
    """Units of one domain keyed by `key` (source text unless a stable id)."""

    def __init__(self, name: str):
        self.name = name
        self.units: "OrderedDict[str, dict]" = OrderedDict()

    def add(self, source: str, where: str, *, key: str | None = None, kind: str | None = None,
            field: str | None = None, speaker: str | None = None, max_px: int | None = None) -> None:
        if not source or not has_cjk(source):
            return
        key = key or source
        unit = self.units.get(key)
        if unit is None:
            unit = {
                "key": key,
                "source": source,
                "source_sha256": sha256(source),
                "placeholders": placeholders(source),
                "max_px": max_px,
                "context": {"domain": self.name, "where": [], "occurrences": 0},
            }
            self.units[key] = unit
        context = unit["context"]
        context["occurrences"] += 1
        if len(context["where"]) < MAX_CONTEXT and where not in context["where"]:
            context["where"].append(where)
        for name, value in (("kinds", kind), ("fields", field), ("speakers", speaker)):
            if value:
                values = context.setdefault(name, [])
                if value not in values and len(values) < MAX_CONTEXT:
                    values.append(value)
        if max_px is not None:
            unit["max_px"] = max_px if unit["max_px"] is None else min(unit["max_px"], max_px)

    def sources(self) -> set[str]:
        return {unit["source"] for unit in self.units.values()}


def walk_fields(value, wanted: set[str], out: list, path: str = ""):
    """(field, string) pairs for every string (or string list) under `wanted` keys."""
    if isinstance(value, dict):
        for key, child in value.items():
            if key in wanted and isinstance(child, str):
                out.append((key, child, path))
            elif key in wanted and isinstance(child, list):
                out.extend((key, item, path) for item in child if isinstance(item, str))
            walk_fields(child, wanted, out, f"{path}/{key}" if len(path) < 60 else path)
    elif isinstance(value, list):
        for child in value:
            walk_fields(child, wanted, out, path)


def json_files(*patterns: str) -> list[Path]:
    files: set[Path] = set()
    for pattern in patterns:
        files.update(Path(p) for p in glob.glob(str(ROOT / "data" / pattern), recursive=True) if p.endswith(".json"))
    return sorted(files)


def rel(path: Path) -> str:
    return path.relative_to(ROOT).as_posix()


def collect_data(domains: dict[str, Domain]) -> dict[str, int]:
    glossary, extra = domains["glossary"], {}

    items = fbs_root(ROOT / "data/items/catalogue.fbs").tables(12)
    for item in items:
        name = item.string(1)
        glossary.add(name, "data/items/catalogue.fbs", kind="item", field="name")
        description = item.string(18)
        if name:
            domains["items.description"].add(description, f"data/items/catalogue.fbs#{name}",
                                             key=f"item:{name}", field="description")
    # Remake-only items are appended to the same catalogue at startup, and
    # their descriptions are looked up under the same `item:<name>` key.
    for item in read_json(ROOT / "data/items/extension_items.json")["items"]:
        domains["items.description"].add(item["description"], f"data/items/extension_items.json#{item['name']}",
                                         key=f"item:{item['name']}", field="description")

    def collect(domain: str, patterns: tuple[str, ...], fields: set[str], kind: str | None = None,
                key_prefix: str | None = None, max_px: int | None = None, skip: tuple[str, ...] = ()):
        for path in json_files(*patterns):
            if path.name in skip:
                continue
            found: list = []
            walk_fields(read_json(path), fields, found)
            for field, text, _ in found:
                key = f"{key_prefix}{text}" if key_prefix else None
                domains[domain].add(text, rel(path), key=key, kind=kind, field=field, max_px=max_px)

    collect("glossary", ("skills/**/*.json",), {"name"}, kind="skill")
    collect("skills.description", ("skills/**/*.json",), {"description"})
    collect("glossary", ("npcs/catalogue.json",), {"name"}, kind="npc")
    collect("glossary", ("monsters/*.json",), {"name", "unique_names"}, kind="monster")
    collect("glossary", ("pets/catalogue.json",), {"name"}, kind="pet")
    collect("glossary", ("maps/**/*.json",), {"name", "map", "label", "area", "map_name"}, kind="map")
    collect("misc", ("maps/**/*.json",), {"failure_message"})
    task_files = ("tasks/task_presentation.json", "tasks/task_objectives.json")
    collect("glossary", task_files, {"id", "task_id", "title"}, kind="task")
    collect("tasks.text", task_files, {"description", "requirement_text", "reward_text", "task_type",
                                       "category"})
    # The series and chapters of the quest list (主线任务, 第一章, 【结缘篇】).
    collect("tasks.text", ("tasks/task_presentation.json",), {"value"})
    collect("misc", ("goals/*.json", "dungeons/*.json", "afk/*.json", "social/*.json", "operations/*.json",
                     "gathering/*.json", "items/*.json"),
            {"name", "title", "description", "category", "boss", "monster", "target", "item", "table",
             "skill_display_name", "label", "columns", "letter"}, skip=("extension_items.json",))
    collect("misc", ("items/extension_items.json",), {"name"})

    import sys as _sys
    _sys.path.insert(0, str(ROOT / "tools"))
    import script_ir  # noqa: E402
    task_ir = script_ir.load_scripts(ROOT / "data/tasks/scripts.fbs")
    for which in ("client_scripts", "server_scripts"):
        for script in task_ir[which]:
            where = f"task_ir:{script.get('id', '')}"
            for op in script["instructions"]:
                kind = op["op"]
                if kind == "dialogue":
                    domains["dialogue"].add(op.get("text", ""), where, speaker=op.get("speaker"))
                    domains["glossary"].add(op.get("speaker", ""), where, kind="npc", field="speaker")
                elif kind == "choice_prompt":
                    for choice in op.get("choices", []):
                        domains["dialogue.choices"].add(choice.get("label", ""), where, speaker=op.get("speaker"))
                elif kind == "host_call":
                    host = op["host_name"]
                    args = op.get("arguments", [])
                    strings = [(i, a["value"]) for i, a in enumerate(args) if a.get("kind") == "string"]
                    if host in ("SendMsgToSpc", "SendMsgToWorld", "SendMsgToMap"):
                        for i, text in strings:
                            if i == 0:
                                domains["script.messages"].add(text, where, field=host)
                    elif host == "AddChoice":
                        for i, text in strings:
                            if i <= 2:
                                domains["script.choice_tables"].add(
                                    text, where, field=host, max_px=CHOICE_COLUMN_BYTES * 6)
                    elif host == "ChoiceTitle":
                        for i, text in strings:
                            if i == 0:
                                domains["script.choice_tables"].add(
                                    text, where, field=host, max_px=CHOICE_TITLE_BYTES * 6)
                    elif host == "InputValue":
                        for i, text in strings:
                            if i == 0:
                                domains["script.choice_tables"].add(text, where, field=host)

    for path in json_files("dialogues/maps/**/*.json"):
        document = read_json(path)
        for node in document.get("nodes", []):
            where = f"{rel(path)}#{node.get('id', '')}"
            domains["dialogue"].add(node.get("text", ""), where, speaker=node.get("speaker"))
            for option in node.get("options", []):
                text = option.get("text", "") if isinstance(option, dict) else option
                domains["dialogue.choices"].add(text, where)

    # The rules of 3.0. Most names in them are items, pets and maps of the
    # glossary; the others (titles, bosses, attributes) belong here.
    # `economy_cycle.json` labels are notes for its editors.
    for path in json_files("v3/*.json"):
        if path.name == "economy_cycle.json":
            continue
        found = []
        walk_fields(read_json(path), V3_TEXT_FIELDS, found)
        for field, text, _ in found:
            if text not in glossary.units:
                domains["misc"].add(text, rel(path), field=field)
    # `PROFESSION_NAMES`: names in the ranking, shown like the names above.
    for profession in ("释家", "儒家", "道家"):
        domains["misc"].add(profession, "server/crates/shared/src/v3/names.rs")

    return extra


GENERATED_TABLES = {
    # tools/i18n/export_shell_tables.py output (the JS tables are ASCII-escaped)
    "launcher/crates/xlqy-launcher-core/src/i18n_table.rs",
}


# Names of original scripts, maps, images and effects: keys, never shown.
ASSET_PATH = re.compile(r"\.(txt|chr|img|obs|map)$|^(效果|[/\\]\w+|[a-z]+)[/\\]\S*$", re.IGNORECASE)


def collect_code(domains: dict[str, Domain]) -> dict[str, int]:
    names = domains["glossary"].sources()
    stats = {"identity": 0, "wrapped": 0}
    groups = (
        ("server.messages", scan_rust(ROOT, ["server/crates/server/src", "server/crates/shared/src"])),
        ("ui.client", scan_rust(ROOT, ["client/src", "client/crates/core/src", "client/crates/app/src",
                                       "client/crates/wire/src", "client/crates/web-facade/src"])
         + [literal for literal in scan_rust(ROOT, ["client/crates/godot-client/src"]) if literal.wrapped]),
        ("ui.web", scan_script(ROOT, ["web-companion/src"], (".ts", ".tsx"))
         + scan_script(ROOT, ["web-companion"], ("index.html",))),
        ("ui.launcher", scan_rust(ROOT, ["launcher/crates"])
         + scan_script(ROOT, ["launcher/ui", "desktop/electron"], (".js", ".html"))),
    )
    for domain, literals in groups:
        for literal in literals:
            if literal.path in GENERATED_TABLES:
                # Compiled translation tables are outputs, not sources.
                continue
            if ASSET_PATH.search(literal.text):
                continue
            label = domain == "ui.web" or (domain == "ui.client" and literal.wrapped)
            if literal.text in names and not label:
                # Identity keys (item/NPC/map names): shown through the glossary.
                # The client and the web companion have no glossary, so a name
                # among their labels needs its own English like any other label.
                stats["identity"] += 1
                continue
            if literal.wrapped:
                stats["wrapped"] += 1
            domains[domain].add(literal.text, f"{literal.path}:{literal.line}",
                                field="tr" if literal.wrapped else "literal")
    return stats


DOMAIN_ORDER = (
    "glossary", "ui.client", "ui.web", "ui.launcher", "server.messages", "items.description",
    "skills.description", "tasks.text", "dialogue", "dialogue.choices", "script.messages",
    "script.choice_tables", "misc",
)


def build() -> tuple[dict[str, Domain], dict[str, int]]:
    domains = {name: Domain(name) for name in DOMAIN_ORDER}
    extra = collect_data(domains)
    extra.update(collect_code(domains))
    return domains, extra


def document(domain: Domain) -> tuple[dict, list[dict]]:
    units = sorted(domain.units.values(), key=lambda unit: unit["key"])
    header = {
        "schema_version": SCHEMA_VERSION,
        "domain": domain.name,
        "generator": "tools/i18n/inventory.py",
        "unit_count": len(units),
        "hanzi": sum(hanzi(unit["source"]) for unit in units),
    }
    return header, units


def summary_rows(domains: dict[str, Domain], extra: dict[str, int]) -> list[tuple[str, int, int]]:
    return [(name, len(d.units), sum(hanzi(s) for s in d.sources())) for name, d in domains.items()]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--write", action="store_true", help="write data/i18n/source")
    args = parser.parse_args(argv)
    domains, extra = build()
    rows = summary_rows(domains, extra)
    lines = ["domain\tunits\thanzi"] + [f"{n}\t{u}\t{h}" for n, u, h in rows]
    lines.append(f"identity code literals (glossary keys, not units)\t{extra['identity']}\t-")
    lines.append(f"code literals already wrapped (tr!/tr/t)\t{extra['wrapped']}\t-")
    summary = "\n".join(lines) + "\n"
    print(summary, end="")
    if args.write:
        out = ROOT / "data/i18n/source"
        for domain in domains.values():
            header, units = document(domain)
            write_units_json(out / f"units.{domain.name}.json", header, units)
        (out / "summary.tsv").write_text(summary, encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
