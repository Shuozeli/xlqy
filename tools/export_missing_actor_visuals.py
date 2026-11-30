#!/usr/bin/env python3
"""Give every renderable NPC template whose CHR has no visual one from the original art.

The server publishes a sprite for a template only when `resolve_sprite`
(server/crates/server/src/snapshot.rs) finds its CHR in the actor catalogue
(data/sprites/actor_sprites.json, built from assets/{npcs,enemies,pets,summons}).
A template whose CHR is in none of them renders without a sprite: for example
the script-spawned 荒废的农田 (Talk/仙霞岭/荒废的农田.txt) failed the browser
render gate with "renderable world entities without sprite descriptors".

For each such template this tool resolves its CHR by name in the original
archives (fix_enemy_named_sources.Resolver: patch archives first, then main
archives) and reads its `[衣服]` images, then either

  * aliases the CHR (assets/{npcs,enemies}/chr_aliases.json, with evidence)
    to an existing manifest visual whose every action names exactly the same
    images, or
  * exports the images as new sheets in the exporter layout (canvas cells,
    `frames // directions` columns, one row per direction) with the engine
    alpha rule and the 2026-11-15 lossy step, and adds a manifest visual
    (npcs for talk/task templates, enemies with per-action sheets for enemy
    templates).

A CHR or image missing from the archives is reported and left alone. Afterwards
regenerate data/sprites/actor_sprites.json
(`cargo run --release -p xlqy3-server --example export_actor_sprites`) and the
declaration (`tools/audit_actor_visual_sources.py --write-declaration`).

    uv run --with pillow --with numpy python tools/export_missing_actor_visuals.py \\
        --source ~/projects/xlqy/仙侣奇缘2 --report report.json [--apply]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

import numpy as np

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
sys.path.insert(0, str(TOOLS))
sys.path.insert(0, str(REPO.parent))

from audit_actor_visual_sources import ACTIONS, KINDS, chr_key, resolve_sprite  # noqa: E402
from fix_enemy_named_sources import Resolver, decode_text, descriptor, export_sheet, ini_sections  # noqa: E402
from item_icon_source import normalize_virtual_path  # noqa: E402

FRAME_MS = {"站立": 160, "跑步": 80, "攻击": 80, "死亡": 80}


def read_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_json(path: Path, value, like: str) -> None:
    indent = 2 if like.lstrip().startswith("{\n") else None
    text = json.dumps(value, ensure_ascii=False, indent=indent)
    path.write_text(text + ("\n" if like.endswith("\n") else ""), encoding="utf-8")


def layer_refs(visual: dict) -> dict[str, str]:
    """Normalized image per action of a manifest visual (stand-only visuals carry it inline)."""
    actions = visual.get("actions") or {}
    if actions:
        return {name: normalize_virtual_path(layer["image_ref"]) for name, layer in actions.items()
                if layer.get("image_ref")}
    ref = visual.get("image_ref")
    return {"站立": normalize_virtual_path(ref)} if ref else {}


def original_chr(resolver: Resolver, chr_file: str):
    body, origin = resolver.resolve(chr_file)
    if body is None:
        return None, f"chr-{origin}"
    sections = ini_sections(decode_text(body))
    init = dict(sections.get("Init", []))
    clothes = {a: v for a, v in sections.get("衣服", []) if a in ACTIONS and v}
    if "站立" not in clothes:
        return None, "chr-without-站立"
    return dict(init=init, clothes=clothes, origin=origin, sha256=hashlib.sha256(body).hexdigest()), "ok"


def alias_target(manifests: dict, families: tuple[str, ...], wanted: dict[str, str], exact: bool):
    """A visual drawing every action the CHR names with the same image.

    Enemies need the exact action set; a talk/task actor only ever plays the
    actions it names, so a target with extra actions (a death the talk CHR
    lacks) draws it identically."""
    for family in families:
        for visual in manifests[family]["visuals"].values():
            refs = layer_refs(visual)
            same = refs == wanted if exact else all(refs.get(a) == r for a, r in wanted.items())
            if visual.get("chr_file") and same:
                return family, visual["chr_file"]
    return None, None


def layer_for(resolver: Resolver, ref: str, chr_directions: int, family: str, assets: Path, apply: bool,
              written: dict):
    body, origin = resolver.resolve(ref)
    if body is None:
        return None, f"image-{origin}"
    _, probe = descriptor(body, 1)
    directions = chr_directions if chr_directions > 1 and probe.frames >= chr_directions else 1
    want, img = descriptor(body, directions)
    sheet_id = want["image_digest"][:16]
    relative = f"{family}/sheets/{sheet_id}.png"
    if apply and relative not in written:
        from pack_v1_sheets import compress  # noqa: E402  (pngquant 60-90 + exact alpha + oxipng)

        target = assets / relative
        if not target.exists():
            written[relative] = compress(np.ascontiguousarray(export_sheet(img, directions)), target)
    layer = dict(sheet=f"/static/{relative}", directions=directions, image_ref=ref, image_archive=origin, **want)
    return layer, "ok"


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--source", type=Path, required=True, help="original install with xlqy2.ini and *.big")
    ap.add_argument("--assets", type=Path, default=REPO / "assets")
    ap.add_argument("--data", type=Path, default=REPO / "data")
    ap.add_argument("--report", type=Path, required=True)
    ap.add_argument("--apply", action="store_true")
    args = ap.parse_args(argv)

    resolver = Resolver(args.source)
    catalogue = read_json(args.data / "sprites/actor_sprites.json")
    templates = read_json(args.data / "monsters/templates.json")
    texts = {family: (args.assets / family / "manifest.json").read_text(encoding="utf-8")
             for family in ("npcs", "enemies")}
    manifests = {family: json.loads(text) for family, text in texts.items()}
    alias_paths = {family: args.assets / family / "chr_aliases.json" for family in ("npcs", "enemies")}
    alias_texts = {family: path.read_text(encoding="utf-8") for family, path in alias_paths.items()}
    aliases = {family: json.loads(text) for family, text in alias_texts.items()}

    # CHRs this tool (or anyone) already declared but the generated catalogue
    # does not carry yet: a re-run before regenerating it must not alias a
    # freshly exported visual to itself.
    declared = {family: {chr_key(c) for c in manifests[family]["visuals"]} | {chr_key(c) for c in aliases[family]["aliases"]}
                for family in manifests}

    missing: dict[str, dict] = {}
    for template in templates:
        chr_file, kind = template.get("chr_file", "").strip(), KINDS.get(template["entity_kind"])
        if not chr_file or not kind or resolve_sprite(catalogue, kind, template["name"], chr_file)[0]:
            continue
        if chr_key(chr_file) in declared["enemies"] or (kind != "enemy" and chr_key(chr_file) in declared["npcs"]):
            continue
        row = missing.setdefault(chr_key(chr_file), dict(chr_file=chr_file, kinds=set(), templates=[]))
        row["kinds"].add(kind)
        row["templates"].append(template["template_id"])

    rows, written = [], {}
    for key, row in sorted(missing.items()):
        report = dict(chr_file=row["chr_file"], kinds=sorted(row["kinds"]), templates=row["templates"])
        rows.append(report)
        source, status = original_chr(resolver, row["chr_file"])
        if source is None:
            report["status"] = status
            continue
        clothes = source["clothes"]
        wanted = {action: normalize_virtual_path(ref) for action, ref in clothes.items()}
        hostile = "enemy" in row["kinds"]
        report.update(chr_archive=source["origin"], chr_sha256=source["sha256"], clothes=clothes)

        # An enemy kind looks up enemies (+ supplemental) only; talk/task kinds
        # also fall back to enemies, so an enemy-manifest alias serves both.
        families = ("enemies",) if hostile else ("npcs", "enemies")
        family, target = alias_target(manifests, families, wanted, exact=hostile)
        if target:
            images = ", ".join(f"{action}={ref}" for action, ref in clothes.items())
            evidence = (f"{source['origin']} {row['chr_file']} (sha256 {source['sha256']}) declares {images}; "
                        f"the {family} manifest visual {target} draws each of those actions with the same image.")
            aliases[family]["aliases"][row["chr_file"]] = dict(target_chr_file=target, evidence=evidence)
            report.update(status="alias", alias_family=family, target_chr_file=target)
            continue

        chr_directions = int(source["init"].get("方向", "1") or 1)
        family = "enemies" if hostile else "npcs"
        layers, failure = {}, None
        for action, ref in clothes.items():
            layer, status = layer_for(resolver, ref, chr_directions, family, args.assets, args.apply, written)
            if layer is None:
                failure = f"{action}: {status}"
                break
            layer["frame_ms"] = FRAME_MS[action]
            layers[action] = layer
        if failure:
            report["status"] = failure
            continue
        stand = layers["站立"]
        visual = dict(
            chr_file=row["chr_file"],
            character_name=source["init"].get("名称", ""),
            chr_archive=source["origin"],
            chr_sha256=source["sha256"],
            fixed_direction=source["init"].get("固定方向") == "1",
            corpse_persists=source["init"].get("尸体") != "0",
            **{k: v for k, v in stand.items() if k not in ("image_archive",)},
            idle_seconds=round(stand["frames_per_direction"] * stand["frame_ms"] / 1000, 3),
        )
        if len(layers) > 1 or hostile:
            visual["actions"] = layers
        manifests[family]["visuals"][row["chr_file"]] = visual
        report.update(status="export", family=family, sheets=sorted({l["sheet"] for l in layers.values()}))

    if args.apply:
        for family, text in texts.items():
            write_json(args.assets / family / "manifest.json", manifests[family], text)
        for family, text in alias_texts.items():
            write_json(alias_paths[family], aliases[family], text)

    summary: dict[str, int] = {}
    for row in rows:
        summary[row["status"].split(":")[0]] = summary.get(row["status"].split(":")[0], 0) + 1
    args.report.write_text(json.dumps(dict(apply=args.apply, summary=summary, written=written, rows=rows),
                                      ensure_ascii=False, indent=1, default=sorted) + "\n", encoding="utf-8")
    print(summary)
    return 0


if __name__ == "__main__":
    sys.exit(main())
