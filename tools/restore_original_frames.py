#!/usr/bin/env python3
"""Verify (and restore) that every shipped single-frame PNG is the original art.

Companion of tools/restore_original_art.py (actor sheets) for per-frame PNGs:
  - UI and skill manifests (assets/ui/*/manifest.json, assets/skills/manifest.json):
    every frame `url` under an image whose source is named by `virtual_path`,
    `intended_path`, the manifest's `source_resolution.declared_virtual_path`,
    an `originalxlqy2/extracted_big/<archive>/<path>` or
    `仙侣奇缘2/<archive>.big/<path>` source path, or a face.big FileId;
  - map-object frames named by path: assets/png/source/<path>_fNNN.png and
    assets/img/<path>_fNNN.png are frame NNN of \\<path>.img and
    \\image\\<path>.img.
Each frame is the full .Img canvas decoded with the engine alpha rule.
Sources are resolved BY NAME (tools/original_art.py Resolver); recorded
game_data/* paths are positional and mislabelled, so they are never used.

Decision per file is the same as restore_original_art.decide (exact, or an
unchanged 2026-11-15 compressed original whose pre-compression copy is exact).
Frames whose index is beyond the .Img frame count do not exist in the original
game; with --apply they are deleted when no manifest/data file names them
(map objects play TmImgHead.Frames frames, tools/map_object_animation_source.py).

    uv run --with pillow --with numpy python tools/restore_original_frames.py \
        --source ~/projects/xlqy/仙侣奇缘2 --backup-root <assets-backup-20261115> \
        --report report.json [--apply]
"""

from __future__ import annotations

import argparse
import collections
import hashlib
import json
import os
import re
import subprocess
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
ASSETS = REPO / "assets"
sys.path.insert(0, str(TOOLS))

from original_art import Img, Resolver, compare  # noqa: E402
from restore_original_art import BASELINE_REV, decide, git_changed_since, skip_entries, update_pins  # noqa: E402

# Deliberate, user-decided edits of original art (not regenerated); kept.
KEEP_EDITED = {
    # 2026-11-15 chat emotes removed (user decision); cc23d2f17 painted out
    # only the emote button on the original chat bar.
    "ui/game-hud/main-panel_f000.png": "chat-emote-button-painted-out",
}
FRAME_RE = re.compile(r"^(?P<stem>.+)_f(?P<index>\d{3})\.png$")
SOURCE_KEYS = ("virtual_path", "intended_path")


def source_ref(node: dict, manifest: dict) -> tuple[str, str] | None:
    """('path', virtual) or ('id', '<archive>:<hex FileId>') for an image node."""
    for key in SOURCE_KEYS:
        if isinstance(node.get(key), str) and node[key]:
            return "path", node[key]
    sp = node.get("source_path")
    if isinstance(sp, str):
        parts = sp.split("/")
        if len(parts) > 3 and parts[:2] == ["originalxlqy2", "extracted_big"]:
            return "path", "/" + "/".join(parts[3:])
        if len(parts) > 2 and parts[0] == "仙侣奇缘2" and parts[1].endswith(".big"):
            return "path", "/" + "/".join(parts[2:])
        if parts[0] == "game_data":
            declared = (manifest.get("source_resolution") or {}).get("declared_virtual_path")
            if declared:
                return "path", declared
            return "unresolvable", sp
    if isinstance(node.get("source_archive"), str) and isinstance(node.get("source_entry_id"), str):
        return "id", f"{Path(node['source_archive']).stem}:{node['source_entry_id']}"
    return None


def manifest_frames():
    """Yield (manifest path, frame node, url, index, source ref)."""
    paths = sorted(ASSETS.glob("ui/*/manifest.json")) + [ASSETS / "skills/manifest.json"]
    for path in paths:
        manifest = json.loads(path.read_text(encoding="utf-8"))

        def walk(node, ref):
            if isinstance(node, dict):
                own = source_ref(node, manifest)
                ref = own or ref
                url = node.get("url")
                if isinstance(url, str) and url.endswith(".png") and ref:
                    yield path, node, url, int(node.get("index", 0)), ref
                for value in node.values():
                    yield from walk(value, ref)
            elif isinstance(node, list):
                for value in node:
                    yield from walk(value, ref)

        yield from walk(manifest, None)


def path_frames():
    for root, prefix in (("png/source", ""), ("img", "/image")):
        for png in sorted((ASSETS / root).rglob("*.png")):
            m = FRAME_RE.match(png.name)
            if not m:
                continue
            relative = png.parent.relative_to(ASSETS / root).as_posix()
            virtual = f"{prefix}/{relative}/{m['stem']}.img"
            yield png.relative_to(ASSETS).as_posix(), int(m["index"]), virtual


def check_job(job: dict) -> dict:
    try:
        img = Img(job["body"])
    except ValueError as error:
        return dict(keep=True, why=f"source-not-img: {error}", exact=False)
    if job["index"] >= img.frames:
        return dict(keep=False, why="beyond-source-frames", source_frames=img.frames, exact=False)
    expected = img.decode_frame(job["index"])
    path = ASSETS / job["file"]
    result = compare(np.asarray(Image.open(path).convert("RGBA")), expected)
    backup = Path(job["backup_root"]) / job["file"] if job.get("backup_root") else None
    result["backup_exact"] = (compare(np.asarray(Image.open(backup).convert("RGBA")), expected)["exact"]
                              if backup is not None and backup.exists() else None)
    result["source_frames"] = img.frames
    return result


def write_job(job: dict) -> dict:
    from original_art import compress

    expected = Img(job["body"]).decode_frame(job["index"])
    path = ASSETS / job["file"]
    old_sha = hashlib.sha256(path.read_bytes()).hexdigest()
    old_bytes = path.stat().st_size
    info = compress(expected, path)
    verify = compare(np.asarray(Image.open(path).convert("RGBA")), expected)
    return dict(file=job["file"], old_sha256=old_sha, new_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                old_bytes=old_bytes, new_bytes=path.stat().st_size, verify=verify, **info)


def referenced_anywhere(relpath: str) -> list[str]:
    needle = relpath
    hits = subprocess.run(["grep", "-rlF", "--include=*.json", "--include=*.fbs", needle, str(ASSETS), str(REPO / "data")],
                          capture_output=True, text=True).stdout.split()
    return [str(Path(h).relative_to(REPO)) for h in hits]


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--source", type=Path, required=True)
    ap.add_argument("--backup-root", type=Path)
    ap.add_argument("--baseline-rev", default=BASELINE_REV)
    ap.add_argument("--report", type=Path, required=True)
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 2))
    args = ap.parse_args(argv)

    resolver = Resolver(args.source)
    by_id = {}
    for name, archive in resolver.archives.items():
        for entry in archive.entries:
            by_id[f"{Path(name).stem}:{entry.file_id:08x}"] = entry

    files: dict[str, dict] = {}
    problems = []
    for manifest, node, url, index, (kind, ref) in manifest_frames():
        rel = url.replace("/static/", "", 1).lstrip("/")
        files.setdefault(rel, dict(file=rel, index=index, kind=kind, ref=ref, family=rel.split("/")[0],
                                   manifest=str(manifest.relative_to(REPO))))
    for rel, index, virtual in path_frames():
        files.setdefault(rel, dict(file=rel, index=index, kind="path", ref=virtual, family=rel.split("/")[0]))

    jobs = []
    for rel, f in sorted(files.items()):
        if not (ASSETS / rel).exists():
            problems.append(dict(file=rel, problem="missing-file"))
            continue
        if f["kind"] == "unresolvable":
            problems.append(dict(file=rel, problem="no-virtual-path", ref=f["ref"]))
            continue
        if f["kind"] == "id":
            entry = by_id.get(f["ref"].lower())
            body, origin = (entry.read_bytes(), entry.archive) if entry else (None, "missing-id")
            if entry:
                f["resolved_name"] = entry.virtual_path
        else:
            body, origin = resolver.resolve(f["ref"])
        if body is None:
            problems.append(dict(file=rel, problem=origin, ref=f["ref"]))
            continue
        f["archive"] = origin
        jobs.append(dict(file=rel, index=f["index"], body=body,
                         backup_root=str(args.backup_root) if args.backup_root else None))
    print(f"frames {len(files)}; resolvable {len(jobs)}; problems {len(problems)}", flush=True)

    changed = git_changed_since(args.baseline_rev)
    baseline_skip = subprocess.run(["git", "-C", str(REPO), "show", f"{args.baseline_rev}:./tools/fix_actor_alpha_skip.txt"],
                                   capture_output=True, text=True).stdout
    skip = skip_entries((TOOLS / "fix_actor_alpha_skip.txt").read_text(encoding="utf-8")) | skip_entries(baseline_skip)
    with ProcessPoolExecutor(args.jobs) as pool:
        results = dict(zip((j["file"] for j in jobs), pool.map(check_job, jobs, chunksize=16)))
        for rel, r in results.items():
            if r.get("why") != "beyond-source-frames" and not r.get("why", "").startswith("source-not-img"):
                r["keep"], r["why"] = decide(r, rel, changed, skip)
                if not r["keep"] and rel in KEEP_EDITED:
                    r["keep"], r["why"] = True, "user-edit:" + KEEP_EDITED[rel]
        restore = [j for j in jobs if not results[j["file"]]["keep"] and results[j["file"]]["why"] != "beyond-source-frames"]
        # A non-.Img source (bitmap fonts) cannot be compared; it is reported, not rewritten.
        written = list(pool.map(write_job, restore, chunksize=4)) if args.apply and restore else []

    deleted, kept_extra = [], []
    for rel, r in sorted(results.items()):
        if r["why"] != "beyond-source-frames":
            continue
        refs = referenced_anywhere(rel)
        if refs:
            kept_extra.append(dict(file=rel, referenced_by=refs))
        elif args.apply:
            (ASSETS / rel).unlink()
            deleted.append(rel)
        else:
            deleted.append(rel)
    if args.apply:
        update_pins({w["file"]: (w["new_sha256"], w["new_bytes"]) for w in written})

    summary = collections.defaultdict(collections.Counter)
    for rel, f in files.items():
        r = results.get(rel)
        summary[f["family"]][r["why"] if r else "problem"] += 1
    report = dict(apply=args.apply, summary=summary, problems=problems, written=written,
                  beyond_source_deleted=deleted, beyond_source_referenced=kept_extra,
                  restore=[dict(file=j["file"], ref=files[j["file"]]["ref"], archive=files[j["file"]].get("archive"),
                                **results[j["file"]]) for j in restore])
    args.report.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    for family, counter in summary.items():
        print(family, dict(counter))
    print(f"restore {len(restore)}; written {len(written)}; beyond-source {'deleted' if args.apply else 'to delete'} "
          f"{len(deleted)}; beyond-source referenced {len(kept_extra)}; problems {len(problems)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
