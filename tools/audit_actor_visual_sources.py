#!/usr/bin/env python3
"""Audit every actor template's visual against the original client's CHR.

The original client draws an actor with the images its CHR names in
`[衣服]` (站立/跑步/攻击/死亡), resolving both the CHR and the .Img *by name*
in the .big archives (patch archives first; see fix_enemy_named_sources.py).
Our server instead publishes the sprite chosen by `resolve_sprite`
(server/crates/server/src/snapshot.rs) from data/sprites/actor_sprites.json,
which was built from the extracted asset manifests plus the evidence-backed
`chr_aliases.json` files.

For each template in data/monsters/templates.json (and each player summon CHR)
this tool:
  1. resolves the CHR by name and reads its `[衣服]` images;
  2. emulates `resolve_sprite` over actor_sprites.json to find the sheet the
     game actually serves for that template;
  3. maps that sheet back to the manifest `image_ref` it was exported from,
     per action, and (with --pixels) checks each served sheet's silhouette
     against the named image;
  4. reports every actor whose served image differs from the original.

`--write-declaration` stores the original images of every resolvable
template and player-summon CHR in data/sprites/actor_visual_sources.json; the server ratchet
test `template_visuals_match_original_chr_images` enforces it without the
original archives.

    uv run --with pillow --with numpy python tools/audit_actor_visual_sources.py \
        --source ~/projects/xlqy/仙侣奇缘2 --report report.json [--pixels] [--write-declaration]
"""

from __future__ import annotations

import argparse
import collections
import json
import sys
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
sys.path.insert(0, str(TOOLS))
sys.path.insert(0, str(REPO.parent))

from fix_enemy_named_sources import Resolver, decode_text, ini_sections  # noqa: E402
from item_icon_source import normalize_virtual_path  # noqa: E402

MANIFESTS = ("enemies", "npcs", "pets", "summons")
KINDS = {"Enemy": "enemy", "FriendlyNpc": "npc", "TaskObject": "task"}
DECLARATION = "data/sprites/actor_visual_sources.json"


def chr_key(chr_file: str) -> str:
    return "chr:" + chr_file.replace("\\", "/").lstrip("/").lower()


def resolve_sprite(cat: dict, kind: str, name: str, chr_file: str):
    """Mirror of snapshot.rs `resolve_sprite`; returns (catalogue, key, desc)."""
    key = chr_key(chr_file)
    order = {
        "enemy": [("enemies", key), ("supplemental", key), ("enemies", name)],
        "npc": [("npcs", key), ("enemies", key), ("supplemental", key)],
        "task": [("npcs", key), ("enemies", key), ("supplemental", key)],
        "summon": [("supplemental", key), ("enemies", key)],
    }[kind]
    for table, k in order:
        if k in cat[table]:
            return table, k, cat[table][k]
    return None, None, None


def sheet_sources(assets: Path) -> dict[str, set[str]]:
    """`category/id` -> normalized image_refs of every manifest layer using it."""
    sources: dict[str, set[str]] = collections.defaultdict(set)
    for category in MANIFESTS:
        manifest = json.loads((assets / category / "manifest.json").read_text(encoding="utf-8"))
        for visual in manifest["visuals"].values():
            layers = [visual, *visual.get("actions", {}).values()]
            for layer in layers:
                sheet, ref = layer.get("sheet") or "", layer.get("image_ref") or ""
                if sheet.startswith("/static/") and ref:
                    ident = sheet[len("/static/"):].replace("/sheets/", "/", 1).removesuffix(".png")
                    sources[ident].add(normalize_virtual_path(ref))
    return sources


ACTIONS = ("站立", "跑步", "攻击", "死亡")
# Player summon CHRs are runtime actors, not template rows (summons.rs player_skill_chr).
SUMMON_CHRS = [f"/char/召唤/{index:03}.chr" for index in range(1, 7)]


def original_clothes(resolver: Resolver, chr_file: str) -> tuple[dict[str, str], str]:
    body, origin = resolver.resolve(chr_file)
    if body is None:
        return {}, f"chr-{origin}"
    clothes = dict(ini_sections(decode_text(body)).get("衣服", []))
    refs = {a: normalize_virtual_path(clothes[a]) for a in ACTIONS if clothes.get(a)}
    return refs, origin if "站立" in refs else "chr-without-站立"


def served_layers(desc: dict) -> dict[str, str]:
    layers = {"站立": f"{desc['category']}/{desc['id']}"}
    layers.update({a["name"]: f"{a['category']}/{a['id']}" for a in desc.get("actions", [])})
    return layers


def actors(templates: list[dict]):
    for template in templates:
        chr_file = template.get("chr_file", "").strip()
        kind = KINDS.get(template["entity_kind"])
        if chr_file and kind:
            yield template["template_id"], template["name"], kind, chr_file
    for chr_file in SUMMON_CHRS:
        yield f"summon{chr_file}", "", "summon", chr_file


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--source", type=Path, required=True, help="original install with xlqy2.ini and *.big")
    ap.add_argument("--assets", type=Path, default=REPO / "assets")
    ap.add_argument("--data", type=Path, default=REPO / "data")
    ap.add_argument("--report", type=Path, required=True)
    ap.add_argument("--pixels", action="store_true", help="also compare served sheet silhouettes")
    ap.add_argument("--write-declaration", action="store_true")
    args = ap.parse_args(argv)

    resolver = Resolver(args.source)
    catalogue = json.loads((args.data / "sprites/actor_sprites.json").read_text(encoding="utf-8"))
    templates = json.loads((args.data / "monsters/templates.json").read_text(encoding="utf-8"))
    sources = sheet_sources(args.assets)

    rows, declaration, cache = [], {}, {}
    for actor_id, name, kind, chr_file in actors(templates):
        key = chr_key(chr_file)
        if key not in cache:
            cache[key] = original_clothes(resolver, chr_file)
        want, origin = cache[key]
        if want:
            declaration[key] = want
        table, via, desc = resolve_sprite(catalogue, kind, name, chr_file)
        layers = served_layers(desc) if desc else {}
        got = {a: sorted(sources.get(sheet, ())) for a, sheet in layers.items()}
        wrong = sorted(a for a, ref in want.items() if a in layers and ref not in got[a])
        if not want:
            status = origin
        elif desc is None:
            status = "no-sprite"
        elif "站立" in wrong:
            status = "mismatch"
        elif wrong:
            status = "action-mismatch"
        else:
            status = "ok"
        rows.append(dict(actor=actor_id, name=name, kind=kind, chr_file=chr_file, chr_archive=origin,
                         original=want, served=layers, served_via=f"{table}[{via}]" if table else None,
                         served_image_refs=got, wrong_actions=wrong, dirs=desc["dirs"] if desc else 0,
                         status=status))

    if args.pixels:
        from fix_enemy_named_sources import descriptor, export_sheet, silhouette_iou

        checked: dict[tuple[str, str], float | None] = {}
        for row in rows:
            if row["status"] != "ok":
                continue
            row["sheet_iou"] = {}
            for action, sheet in row["served"].items():
                ref = row["original"].get(action)
                if ref and (sheet, ref) not in checked:
                    body, _ = resolver.resolve(ref)
                    category, ident = sheet.split("/", 1)
                    path = args.assets / category / "sheets" / f"{ident}.png"
                    if body is None or not path.exists():
                        checked[sheet, ref] = None
                    else:
                        _, img = descriptor(body, row["dirs"])
                        checked[sheet, ref] = round(silhouette_iou(path, export_sheet(img, row["dirs"])), 4)
                iou = checked.get((sheet, ref))
                row["sheet_iou"][action] = iou
                if iou is not None and iou < 0.5:
                    row["status"] = "pixels-differ"

    summary = collections.Counter(r["status"] for r in rows)
    args.report.write_text(json.dumps(dict(summary=summary, rows=rows), ensure_ascii=False, indent=1) + "\n",
                           encoding="utf-8")
    if args.write_declaration:
        out = args.data.parent / DECLARATION
        body = dict(schema_version=1, source="original client CHR [衣服], resolved by name in the .big archives "
                    "(PACK_FIRST, patch archives first); regenerate with tools/audit_actor_visual_sources.py",
                    images_by_chr=dict(sorted(declaration.items())))
        out.write_text(json.dumps(body, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(dict(summary))
    return 0


if __name__ == "__main__":
    sys.exit(main())
