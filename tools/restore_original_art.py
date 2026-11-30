#!/usr/bin/env python3
"""Verify (and restore) that every shipped actor sheet is the original art.

2026-11-16 user decision: the game ships original art only. Every sheet named
by an asset manifest is compared with a fresh export of its source .Img,
resolved BY NAME in the .big archives (tools/original_art.py Resolver; patch
archives first per xlqy2.ini). Archive prefixes and game_data/extracted paths
recorded in the manifests are ignored: only the virtual path is used.

Covered descriptors (every dict with a "sheet" key):
  assets/{enemies,pets,summons,npcs}/manifest.json  image_ref, canvas cells
  data/items/mounts.json (mounts + riders)          source, canvas cells
  assets/player/manifest.json (layers)              source, packed cells
NPC portraits (<sheet>_portrait.png) are frame 0 on the canvas.

Layouts (the historical exporters):
  canvas cells: cell = .Img canvas, frames_per_direction columns,
                rows = ceil(frames / columns)               (export_enemy_visuals)
  packed cells: cell = max frame w/h, frame cropped to its box at the cell's
                top-left, frames_per_direction columns      (player layers)

Decision per sheet (the 2026-11-15 lossy step changed pixels, and V1 packs
kept alpha byte-exact with small RGB deltas, so pixel distance alone cannot
tell a compressed original from a regenerated sheet):
  keep      the shipped pixels equal a fresh export exactly, or ALL of:
            - the file is unchanged since --baseline-rev (the 2026-11-15
              compression commit, before any V1 pack),
            - it is not in tools/fix_actor_alpha_skip.txt at HEAD or baseline,
            - its pre-compression copy in --backup-root equals a fresh export
              exactly, and
            - every shipped pixel keeps the alpha class (0 / 1-191 / 192-255)
              of the fresh export (the 2026-11-15 pipeline's invariant);
  restore   everything else. With --apply it is re-exported: engine alpha rule, pngquant 60-90 + exact alpha repair + oxipng;
`sha256`/`bytes`/`sheet_sha256` pins naming it are updated, and geometry
fields that differ from the .Img header are rewritten in its descriptors.

    uv run --with pillow --with numpy python tools/restore_original_art.py \
        --source ~/projects/xlqy/仙侣奇缘2 --backup-root <assets-backup-20261115> \
        --report report.json [--apply] [--jobs N]
"""

from __future__ import annotations

import argparse
import collections
import hashlib
import json
import os
import subprocess
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
sys.path.insert(0, str(TOOLS))

from original_art import Img, Resolver, actor_sheet, compare  # noqa: E402

BASELINE_REV = "b76947121"  # feat(game): ... asset shrink (2026-11-15 compression; before any V1 pack)

ACTOR_MANIFESTS = {
    "enemies": REPO / "assets/enemies/manifest.json",
    "pets": REPO / "assets/pets/manifest.json",
    "summons": REPO / "assets/summons/manifest.json",
    "npcs": REPO / "assets/npcs/manifest.json",
    "mounts": REPO / "data/items/mounts.json",
    "player": REPO / "assets/player/manifest.json",
}
CANVAS_KEYS = ("frame_width", "frame_height", "frame_count", "source_frame_count", "trailing_frames",
               "frames_per_direction", "center_x", "center_y", "first_frame_offset_y_by_direction",
               "quad_offsets", "image_digest", "source_sha256")


def virtual_path(node: dict) -> str | None:
    """Virtual .big path of a descriptor's source image (archive prefix dropped)."""
    if node.get("image_ref"):
        return node["image_ref"]
    source = node.get("source")
    if not isinstance(source, str):
        return None
    if source.startswith("big://"):
        return "/" + source[len("big://"):].split("/", 1)[1]
    parts = source.split("/")
    if len(parts) > 3 and parts[0] == "originalxlqy2" and parts[1] == "extracted_big":
        return "/" + "/".join(parts[3:])
    return None


def descriptors(family: str, node, path=()):
    """Yield (json path, descriptor dict) for every dict that names a sheet."""
    if isinstance(node, dict):
        if isinstance(node.get("sheet"), str) and node["sheet"].endswith(".png"):
            yield path, node
        for key, value in node.items():
            yield from descriptors(family, value, path + (key,))
    elif isinstance(node, list):
        for index, value in enumerate(node):
            yield from descriptors(family, value, path + (index,))


def rel(sheet_url: str) -> str:
    return sheet_url.replace("/static/", "", 1).lstrip("/")


# ------------------------------------------------------------------ expected
def packed_sheet(img: Img, fpd: int, ignored_tail: int = 0) -> tuple[np.ndarray, dict]:
    """Player layer sheet; the descriptor's ignored_tail_frames are left out."""
    count = img.frames - ignored_tail
    geometry = [img.frame_geometry(i) for i in range(count)]
    cw = max(g[0] for g in geometry)
    ch = max(g[1] for g in geometry)
    columns = max(1, fpd)
    rows = -(-count // columns)
    sheet = np.zeros((ch * rows, cw * columns, 4), np.uint8)
    for i, (w, h, x, y) in enumerate(geometry):
        frame = img.decode_frame(i)
        cy, cx = (i // columns) * ch, (i % columns) * cw
        sheet[cy : cy + h, cx : cx + w] = frame[y : y + h, x : x + w]
    meta = dict(cell_width=cw, cell_height=ch, sheet_width=cw * columns, sheet_height=ch * rows,
                canvas_width=img.width, canvas_height=img.height, center_x=img.center_x,
                center_y=img.center_y, source_frame_count=img.frames, frames=[list(g) for g in geometry])
    return sheet, meta


def canvas_meta(img: Img, directions: int, body: bytes) -> dict:
    per = max(1, img.frames // directions)
    first = []
    for d in range(directions):
        index = d * per
        first.append(img.frame_geometry(index)[3] if index < img.frames else 0)
    digest = hashlib.sha256(body).hexdigest()
    return dict(frame_width=img.width, frame_height=img.height, frame_count=per * directions if img.frames >= directions else img.frames,
                source_frame_count=img.frames, trailing_frames=img.frames % directions if img.frames >= directions else 0,
                frames_per_direction=per, center_x=img.center_x, center_y=img.center_y,
                first_frame_offset_y_by_direction=first, quad_offsets=[list(q) for q in img.quad_offsets],
                image_digest=digest, source_sha256=digest)


def expected_for(job: dict) -> tuple[np.ndarray, dict]:
    img = Img(job["body"])
    if job["layout"] == "packed":
        return packed_sheet(img, job["fpd"], job.get("tail", 0))
    if job["layout"] == "portrait":
        return img.decode_frame(0), {}
    sheet = actor_sheet(img, job["directions"])
    return sheet, canvas_meta(img, job["directions"], job["body"])


def check_job(job: dict) -> dict:
    expected, meta = expected_for(job)
    path = REPO / "assets" / job["sheet"]
    if not path.exists():
        result = dict(same=False, exact=False, reason="missing")
    else:
        shipped = np.asarray(Image.open(path).convert("RGBA"))
        result = compare(shipped, expected)
    backup = Path(job["backup_root"]) / job["sheet"] if job.get("backup_root") else None
    if backup is not None and backup.exists():
        result["backup_exact"] = compare(np.asarray(Image.open(backup).convert("RGBA")), expected)["exact"]
    else:
        result["backup_exact"] = None
    result["meta"] = meta
    return result


def decide(result: dict, sheet: str, changed: set[str], skip: set[str]) -> tuple[bool, str]:
    """(keep, why) for one checked sheet."""
    if result.get("exact"):
        return True, "exact"
    if sheet in changed:
        return False, "changed-since-baseline"
    if sheet in skip:
        return False, "skip-listed-regenerated"
    if result.get("backup_exact") is None:
        return False, "no-pre-compression-backup"
    if not result["backup_exact"]:
        return False, "backup-not-original"
    if result.get("size_mismatch") or result.get("alpha_class_diff_pixels", 1):
        return False, "outside-compression-band"
    return True, "compressed-original"


def git_changed_since(rev: str) -> set[str]:
    out = subprocess.run(["git", "-C", str(REPO), "diff", "--name-only", "--relative", rev, "--", "assets"],
                         check=True, capture_output=True, text=True).stdout
    return {line[len("assets/"):] for line in out.splitlines() if line.startswith("assets/")}


def skip_entries(text: str) -> set[str]:
    return {line.strip() for line in text.splitlines() if line.strip() and not line.startswith("#")}


def write_job(job: dict) -> dict:
    from original_art import compress

    expected, meta = expected_for(job)
    path = REPO / "assets" / job["sheet"]
    old_sha = hashlib.sha256(path.read_bytes()).hexdigest() if path.exists() else None
    old_bytes = path.stat().st_size if path.exists() else 0
    info = compress(expected, path)
    final = np.asarray(Image.open(path).convert("RGBA"))
    verify = compare(final, expected)
    return dict(sheet=job["sheet"], old_sha256=old_sha, new_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                old_bytes=old_bytes, new_bytes=path.stat().st_size, verify=verify, **info)


# ------------------------------------------------------------------ main
def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--source", type=Path, required=True)
    ap.add_argument("--report", type=Path, required=True)
    ap.add_argument("--families", nargs="+", default=list(ACTOR_MANIFESTS), choices=list(ACTOR_MANIFESTS))
    ap.add_argument("--backup-root", type=Path, help="pre-compression copy of assets/ (2026-11-15)")
    ap.add_argument("--baseline-rev", default=BASELINE_REV)
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--unify-only", action="store_true",
                    help="only make sheets exported from the same source .Img byte-identical")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 2))
    args = ap.parse_args(argv)

    resolver = Resolver(args.source)
    manifests = {f: json.loads(ACTOR_MANIFESTS[f].read_text(encoding="utf-8")) for f in args.families}
    sheets: dict[str, dict] = {}
    problems: list[dict] = []
    for family, manifest in manifests.items():
        for path, node in descriptors(family, manifest):
            sheet = rel(node["sheet"])
            ref = virtual_path(node)
            if ref is None:
                problems.append(dict(family=family, sheet=sheet, path=list(map(str, path)), problem="no-source-reference"))
                continue
            layout = "packed" if "cell_width" in node else "canvas"
            entry = sheets.setdefault(sheet, dict(sheet=sheet, family=family, ref=ref, layout=layout,
                                                  directions=node.get("directions", 8),
                                                  fpd=node.get("frames_per_direction", 1),
                                                  tail=node.get("ignored_tail_frames", 0), users=[]))
            entry["users"].append((family, path))
            if entry["ref"].replace("\\", "/").casefold().lstrip("/") != ref.replace("\\", "/").casefold().lstrip("/"):
                entry.setdefault("conflicts", []).append(ref)
            if family == "npcs" and isinstance(node.get("portrait"), str):
                portrait = rel(node["portrait"])
                sheets.setdefault(portrait, dict(sheet=portrait, family=family, ref=ref, layout="portrait",
                                                 directions=1, fpd=1, users=[]))
    jobs, missing = [], []
    for sheet, entry in sorted(sheets.items()):
        if entry.get("conflicts"):
            problems.append(dict(sheet=sheet, problem="users-disagree", refs=[entry["ref"], *entry["conflicts"]]))
            continue
        body, origin = resolver.resolve(entry["ref"])
        if body is None:
            missing.append(dict(sheet=sheet, ref=entry["ref"], problem=origin))
            continue
        entry["archive"] = origin
        jobs.append(dict(sheet=sheet, body=body, layout=entry["layout"], directions=entry["directions"],
                         fpd=entry["fpd"], tail=entry.get("tail", 0), backup_root=str(args.backup_root) if args.backup_root else None))
    print(f"sheets {len(sheets)}; resolvable {len(jobs)}; unresolved {len(missing)}; problems {len(problems)}", flush=True)
    if args.unify_only:
        with ProcessPoolExecutor(args.jobs) as pool:
            unified = unify_same_source(jobs, pool)
        args.report.write_text(json.dumps(dict(unified=unified), ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
        return 0

    with ProcessPoolExecutor(args.jobs) as pool:
        results = dict(zip((j["sheet"] for j in jobs), pool.map(check_job, jobs, chunksize=2)))
        changed = git_changed_since(args.baseline_rev)
        skip_path = TOOLS / "fix_actor_alpha_skip.txt"
        baseline_skip = subprocess.run(["git", "-C", str(REPO), "show", f"{args.baseline_rev}:./tools/fix_actor_alpha_skip.txt"],
                                       capture_output=True, text=True).stdout
        skip = skip_entries(skip_path.read_text(encoding="utf-8")) | skip_entries(baseline_skip)
        for sheet, result in results.items():
            result["keep"], result["why"] = decide(result, sheet, changed, skip)
        differ = [j for j in jobs if not results[j["sheet"]]["keep"]]
        written = []
        if args.apply and differ:
            for info in pool.map(write_job, differ, chunksize=1):
                written.append(info)
                print(f"restored {info['sheet']} {info['old_bytes']} -> {info['new_bytes']} {info['method']}"
                      f" same={info['verify']['same']}", flush=True)

    # Geometry drift (descriptor fields that disagree with the .Img header).
    drift = []
    for sheet, entry in sheets.items():
        result = results.get(sheet)
        if not result or not result["meta"]:
            continue
        meta = result["meta"]
        for family, path in entry["users"]:
            node = manifests[family]
            for key in path:
                node = node[key]
            keys = ("cell_width", "cell_height", "sheet_width", "sheet_height", "canvas_width", "canvas_height",
                    "center_x", "center_y", "source_frame_count", "frames") if entry["layout"] == "packed" else CANVAS_KEYS
            changed = {k: [node[k], meta[k]] for k in keys if k in node and k in meta and node[k] != meta[k]}
            if changed:
                drift.append(dict(sheet=sheet, family=family, path=list(map(str, path)), changed=sorted(changed)))
                if args.apply:
                    for k in changed:
                        node[k] = meta[k]

    if args.apply:
        by_sheet = {w["sheet"]: w for w in written}
        for family, manifest in manifests.items():
            for _, node in descriptors(family, manifest):
                w = by_sheet.get(rel(node["sheet"]))
                if w and "sheet_sha256" in node:
                    node["sheet_sha256"] = w["new_sha256"]
            path = ACTOR_MANIFESTS[family]
            text = path.read_text(encoding="utf-8")
            indent = 2 if text.lstrip().startswith("{\n") else None
            path.write_text(json.dumps(manifest, ensure_ascii=False, indent=indent) + ("\n" if text.endswith("\n") else ""),
                            encoding="utf-8")
        update_pins({w["sheet"]: (w["new_sha256"], w["new_bytes"]) for w in written})
        with ProcessPoolExecutor(args.jobs) as pool:
            unify_same_source(jobs, pool)

    summary = collections.defaultdict(collections.Counter)
    for sheet, entry in sheets.items():
        r = results.get(sheet)
        summary[entry["family"]][(r["why"] if r else "unresolved")] += 1
        summary[entry["family"]][f"layout:{entry['layout']}"] += 1
    report = dict(apply=args.apply, summary=summary, unresolved=missing, problems=problems, drift=drift,
                  written=written,
                  differs=[dict(sheet=j["sheet"], family=sheets[j["sheet"]]["family"], ref=sheets[j["sheet"]]["ref"],
                                archive=sheets[j["sheet"]].get("archive"),
                                **{k: v for k, v in results[j["sheet"]].items() if k != "meta"}) for j in differ])
    args.report.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    for family, counter in summary.items():
        print(family, dict(counter))
    print(f"differs {len(differ)}; written {len(written)}; drift {len(drift)}")
    return 0


def unify_same_source(jobs: list[dict], pool) -> list[dict]:
    """Sheets exported from the same .Img with the same layout get the same bytes.

    The original client draws one image for every consumer (for example the
    source-123 monster and its pet copy), so their shipped sheets must be
    byte-identical (server snapshot test source-123). A group whose members
    differ is re-exported once and that file is copied to every member.
    """
    groups = collections.defaultdict(list)
    for job in jobs:
        key = (hashlib.sha256(job["body"]).hexdigest(), job["layout"], job["directions"], job["fpd"])
        groups[key].append(job)
    done, by_path = [], {}
    todo = [g for g in groups.values()
            if len(g) > 1 and len({(REPO / "assets" / j["sheet"]).read_bytes() for j in g}) > 1]
    for group, info in zip(todo, pool.map(write_job, [g[0] for g in todo], chunksize=1)):
        data = (REPO / "assets" / group[0]["sheet"]).read_bytes()
        for job in group:
            path = REPO / "assets" / job["sheet"]
            if path.read_bytes() != data:
                path.write_bytes(data)
            by_path[job["sheet"]] = (info["new_sha256"], len(data))
        done.append(dict(sheets=[j["sheet"] for j in group], sha256=info["new_sha256"]))
        print(f"unified {[j['sheet'] for j in group]}", flush=True)
    update_pins(by_path)
    print(f"unified {len(done)} same-source groups")
    return done


def update_pins(by_path: dict[str, tuple[str, int]]) -> None:
    """Update sha256/bytes/sheet_sha256 pins of descriptors that NAME a rewritten file.

    `by_path` maps an asset-relative path to (new sha256, new bytes). Pins are
    matched by the node's own `url`/`sheet`, never by old digest alone:
    distinct files can share bytes (for example empty frames).
    """
    if not by_path:
        return
    files = sorted((REPO / "assets").rglob("*.json")) + [REPO / "data/items/mounts.json"]
    for manifest_path in files:
        text = manifest_path.read_text(encoding="utf-8")
        if not any(Path(p).name in text for p in by_path):
            continue
        manifest = json.loads(text)
        replaced = 0

        def walk(node):
            nonlocal replaced
            if isinstance(node, dict):
                url = node.get("url") or node.get("sheet")
                hit = by_path.get(rel(url)) if isinstance(url, str) else None
                if hit:
                    for key in ("sha256", "sheet_sha256"):
                        if isinstance(node.get(key), str) and node[key] != hit[0]:
                            node[key] = hit[0]
                            replaced += 1
                    if isinstance(node.get("bytes"), int) and node["bytes"] != hit[1]:
                        node["bytes"] = hit[1]
                for value in node.values():
                    walk(value)
            elif isinstance(node, list):
                for item in node:
                    walk(item)

        walk(manifest)
        if replaced:
            indent = 2 if text.lstrip().startswith("{\n") else None
            manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=indent)
                                     + ("\n" if text.endswith("\n") else ""), encoding="utf-8")
            print(f"updated {replaced} pins in {manifest_path.relative_to(REPO)}")


if __name__ == "__main__":
    sys.exit(main())
