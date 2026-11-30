#!/usr/bin/env python3
"""Pack Gemini "V1" regenerated frames into the shipped actor sprite sheets.

NOT APPLIED (2026-11-16 user decision): the game ships original art only;
every V1 pack was reverted by tools/restore_original_art.py. This tool is kept
for a later regeneration and is never run by any build, test or script; run
it by hand only after the user decides to ship regenerated art again.

    uv run --with pillow --with numpy python tools/pack_v1_sheets.py \
        --original-root <pre-pack backup of assets/> --v1-index <v1src_sha.tsv> \
        --report <out.json> [--families enemies pets summons npcs] \
        [--plan <dirs.txt> --v1-listing <v1files.txt>] [--v1-root <dir>] \
        [--npc-digest-index <npc_digest_index.tsv>] \
        [--only <chr key / sheet / image_ref glob> ...] [--dry-run] [--jobs N]

--plan lists the V1 directories needed by the candidate groups (from a remote
file listing, no frames required); fetch those with rsync into --v1-root, then
run without --plan.

V1 frames (<upscaled-root>/<archive>/<path>/<action>/fNNN.png)
were produced by upscale_runner.py compose_grid: the frame was cropped to its
alpha bbox, scaled (NEAREST) by r = min(116/w, 116/h, 4) to int sizes, centred
in a 128 px white cell at ((128-w')//2, (128-h')//2); Gemini's output grid was
sliced so each saved file is the same cell at ~2x. Empty frames were skipped,
files keep the original frame index. This tool inverts that geometry.

Rules:
- Every measurement is made against the PRE-PACK original read from
  --original-root (never against already packed RGB). A sheet missing from the
  backup is first copied there from assets/ (assumed pristine at that point).
- A V1 directory is matched to a sheet ONLY by the SHA-256 of its source .Img
  (--v1-index rows "<sha>\t<dir>") against the manifest image_digest; NPC
  sheets (no image_digest) take the image_digest of the enemy/pet/summon action
  with the same source_digest, or the --npc-digest-index SHA (the source .Img
  resolved by name in the original BIG archives); conflicting, missing or
  ambiguous matches are refused.
- The unit is the character, extended across families by source digest: all
  sheets of a character, plus every sheet (any family) sharing one of their
  digests, plus those sheets' characters, ... form one group (union-find).
  A group is packed only if EVERY sheet in it passes; otherwise every sheet in
  it stays byte-identical to the original (restored from the backup if needed).
- A sheet fails when it is in tools/fix_actor_alpha_skip.txt (V2 art), has no
  unique V1 match, has any non-empty frame without a V1 file, has unexpected
  geometry, or misses a quality gate.
- Alpha stays byte-for-byte identical to the original. V1 RGB is used only
  where alpha >= 0xC0; the original RGB is kept where alpha is 1..191.
- Quality gates (per sheet, over solid pixels = alpha >= 0xC0):
    white bleed  = solid pixels whose packed RGB has min channel >= 225 while
                   the original RGB has min channel < 200, as a fraction of all
                   solid pixels; fail if > 2 %.
    mean delta   = mean over solid pixels of the mean absolute R/G/B
                   difference (0..255); fail if > 60.
    silhouette   = IoU between the V1 non-white mask (min channel < 240)
                   inside the fitted rect and the frame's visible (alpha > 0)
                   mask; fail if < 0.5 (frame order / geometry mismatch).
- Packed sheets are written with the 2026-11-15 pipeline:
  pngquant --quality=60-90 --speed 3, exact-alpha palette repair, then
  oxipng -o 2 --strip safe (lossless oxipng fallback when pngquant cannot
  reach the quality floor, cannot keep alpha exact, or is larger).
- Deterministic and idempotent: the same backup + V1 frames give the same
  bytes; a file is only rewritten when its content would change.
"""

from __future__ import annotations

import argparse
import collections
import fnmatch
import json
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

FAMILIES = ("enemies", "pets", "summons", "npcs")
OPAQUE_FROM = 0xC0
GRID_CELL = 128
GRID_PAD = 6
WHITE_V1 = 225
WHITE_ORIG = 200
SILHOUETTE_WHITE = 240
MAX_WHITE_BLEED = 0.02
MAX_MEAN_DELTA = 60.0
MIN_SILHOUETTE_IOU = 0.5
QUALITY = "60-90"
REPO = Path(__file__).resolve().parents[1]
ASSETS = REPO / "assets"


# ---------------------------------------------------------------- geometry
def fit_rect(width: int, height: int, cell: int = GRID_CELL, pad: int = GRID_PAD) -> tuple[int, int, int, int]:
    """(left, top, fit_w, fit_h) of a w x h frame bbox inside the 128 px grid cell."""
    inner = cell - 2 * pad
    scale = min(inner / width, inner / height, 4)
    fit_w, fit_h = max(1, int(width * scale)), max(1, int(height * scale))
    return (cell - fit_w) // 2, (cell - fit_h) // 2, fit_w, fit_h


def alpha_bbox(alpha: np.ndarray) -> tuple[int, int, int, int] | None:
    ys, xs = np.nonzero(alpha)
    if not len(ys):
        return None
    return int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1


def restore_frame(cell: np.ndarray, v1: Image.Image) -> tuple[np.ndarray, np.ndarray]:
    """Return (packed RGBA cell, V1 non-white mask resampled to the bbox).

    `cell` is the current H x W x 4 uint8 cell; `v1` the generated cell image.
    Alpha is copied unchanged; RGB comes from V1 only where alpha >= 0xC0.
    """
    out = cell.copy()
    box = alpha_bbox(cell[..., 3])
    if box is None:
        return out, np.zeros(cell.shape[:2], bool)
    x0, y0, x1, y1 = box
    w, h = x1 - x0, y1 - y0
    left, top, fit_w, fit_h = fit_rect(w, h)
    v1 = v1.convert("RGB")
    sx, sy = v1.width / GRID_CELL, v1.height / GRID_CELL
    patch = v1.crop((round(left * sx), round(top * sy), round((left + fit_w) * sx), round((top + fit_h) * sy)))
    patch = np.asarray(patch.resize((w, h), Image.Resampling.LANCZOS), dtype=np.uint8)
    solid = cell[y0:y1, x0:x1, 3] >= OPAQUE_FROM
    region = out[y0:y1, x0:x1]
    region[solid, :3] = patch[solid]
    nonwhite = np.zeros(cell.shape[:2], bool)
    nonwhite[y0:y1, x0:x1] = patch.min(axis=2) < SILHOUETTE_WHITE
    return out, nonwhite



# ---------------------------------------------------------------- manifests
def load_skip() -> set[str]:
    text = (REPO / "tools" / "fix_actor_alpha_skip.txt").read_text(encoding="utf-8")
    return {line.strip() for line in text.splitlines() if line.strip() and not line.startswith("#")}


def iter_actions(visual: dict):
    if "actions" in visual:
        yield from visual["actions"].items()
    else:
        yield "", visual


def load_npc_index(path: Path | None) -> dict[str, str | None]:
    """NPC sheet -> source .Img SHA-256 from a named-BIG index TSV.

    Columns: sheet, image_ref, status, sha256, ... Only status 'matched' yields
    a digest; ambiguous / no_source / frame_mismatch rows map to None.
    """
    if path is None:
        return {}
    out: dict[str, str | None] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        cols = line.split("\t")
        if len(cols) >= 4:
            out[cols[0]] = cols[3] if cols[2] == "matched" and cols[3] else None
    return out


def user_conflict(entry: dict, digest: str | None, action: dict) -> str | None:
    """Why another user of an already-collected sheet disagrees with it, if it does.

    A shared sheet file must describe one image: same source digest and same
    cell geometry for every action that uses it.
    """
    if digest != entry["digest"]:
        return f"users disagree on digest: {entry['digest']} vs {digest}"
    for key in ("frame_width", "frame_height", "frames_per_direction"):
        if action[key] != entry[key]:
            return f"users disagree on {key}: {entry[key]} vs {action[key]}"
    return None


def collect(families, npc_index: dict[str, str | None] | None = None
            ) -> tuple[dict[str, dict], dict[tuple[str, str], list[str]]]:
    """Return (sheets by asset path, sheet paths by (family, chr key))."""
    npc_index = npc_index or {}
    manifests = {f: json.loads((ASSETS / f / "manifest.json").read_text(encoding="utf-8")) for f in FAMILIES}
    source_to_image: dict[str, set[str]] = collections.defaultdict(set)
    for family in ("enemies", "pets", "summons"):
        for visual in manifests[family]["visuals"].values():
            for _, action in iter_actions(visual):
                if action.get("source_digest") and action.get("image_digest"):
                    source_to_image[action["source_digest"]].add(action["image_digest"])
    sheets: dict[str, dict] = {}
    characters: dict[tuple[str, str], list[str]] = {}
    for family in families:
        for chr_key, visual in manifests[family]["visuals"].items():
            members = characters.setdefault((family, chr_key), [])
            for action_name, action in iter_actions(visual):
                sheet = action.get("sheet")
                if not sheet:
                    continue
                rel = sheet.replace("/static/", "", 1).lstrip("/")
                if rel not in members:
                    members.append(rel)
                entry = sheets.get(rel)
                digest = action.get("image_digest")
                if not digest and family == "npcs":
                    found = source_to_image.get(action.get("source_digest") or "", set())
                    via_source = next(iter(found)) if len(found) == 1 else None
                    via_index = npc_index.get(rel)
                    # Both routes must agree when both exist; a conflict is refused.
                    if via_source and via_index and via_source != via_index:
                        digest = None
                    else:
                        digest = via_source or via_index
                if entry is None:
                    entry = sheets[rel] = dict(
                        sheet=rel,
                        family=family,
                        frame_width=action["frame_width"],
                        frame_height=action["frame_height"],
                        frames_per_direction=action["frames_per_direction"],
                        image_ref=action.get("image_ref"),
                        digest=digest,
                        users=[],
                        conflict=None,
                    )
                elif entry["conflict"] is None:
                    entry["conflict"] = user_conflict(entry, digest, action)
                entry["users"].append(f"{family}:{chr_key}:{action_name}")
    return sheets, {k: v for k, v in characters.items() if v}


def group_sheets(characters: dict, digest_of: dict[str, str | None]) -> list[list[str]]:
    """Union-find: sheets of one character, and sheets sharing a digest, share a group.

    Returns groups as sorted lists of sheet paths, sorted by first member.
    """
    parent: dict[str, str] = {}

    def find(x: str) -> str:
        parent.setdefault(x, x)
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    def union(a: str, b: str) -> None:
        ra, rb = find(a), find(b)
        if ra != rb:
            parent[max(ra, rb)] = min(ra, rb)

    for members in characters.values():
        for sheet in members:
            find(sheet)
            union(members[0], sheet)
    first_by_digest: dict[str, str] = {}
    for sheet in sorted(digest_of):
        digest = digest_of[sheet]
        find(sheet)
        if digest:
            union(first_by_digest.setdefault(digest, sheet), sheet)
    groups: dict[str, list[str]] = collections.defaultdict(list)
    for sheet in parent:
        groups[find(sheet)].append(sheet)
    return sorted((sorted(g) for g in groups.values()), key=lambda g: g[0])


def packable_groups(groups: list[list[str]], sheet_ok: dict[str, bool]) -> set[str]:
    """All-or-nothing: the sheets of groups whose every member passed."""
    return {s for g in groups if all(sheet_ok.get(s, False) for s in g) for s in g}


def frames_present(sheet: Path, entry: dict) -> list[int] | str:
    """Indices of non-empty frames of the original sheet, or a geometry error."""
    with Image.open(sheet) as im:
        alpha = np.asarray(im.convert("RGBA"))[..., 3]
    fw, fh, per = entry["frame_width"], entry["frame_height"], entry["frames_per_direction"]
    rows, cols = alpha.shape[0] // fh, alpha.shape[1] // fw
    if cols != per or rows * fh != alpha.shape[0] or cols * fw != alpha.shape[1]:
        return f"geometry: sheet {alpha.shape[1]}x{alpha.shape[0]} is not {per}x{fw} by k*{fh}"
    out = []
    for index in range(rows * cols):
        y, x = (index // cols) * fh, (index % cols) * fw
        if alpha[y : y + fh, x : x + fw].any():
            out.append(index)
    return out


# ---------------------------------------------------------------- packing
def pack_sheet(current: np.ndarray, entry: dict, v1_dir: Path) -> dict:
    fw, fh, per = entry["frame_width"], entry["frame_height"], entry["frames_per_direction"]
    rows, cols = current.shape[0] // fh, current.shape[1] // fw
    if cols != per or rows * fh != current.shape[0] or cols * fw != current.shape[1]:
        return dict(status="rejected", reason=f"sheet {current.shape[1]}x{current.shape[0]} != {per}x{fw} by k*{fh}")
    packed = current.copy()
    missing, frames = [], 0
    inter = union = 0
    for index in range(rows * cols):
        y, x = (index // cols) * fh, (index % cols) * fw
        cell = current[y : y + fh, x : x + fw]
        if alpha_bbox(cell[..., 3]) is None:
            continue
        path = v1_dir / f"f{index:03d}.png"
        if not path.exists():
            missing.append(index)
            continue
        with Image.open(path) as v1:
            out, nonwhite = restore_frame(cell, v1)
        packed[y : y + fh, x : x + fw] = out
        visible = cell[..., 3] > 0
        inter += int((visible & nonwhite).sum())
        union += int((visible | nonwhite).sum())
        frames += 1
    if missing:
        return dict(status="partial", reason=f"{len(missing)} non-empty frames lack V1 files", missing=missing[:20])
    solid = current[..., 3] >= OPAQUE_FROM
    n_solid = int(solid.sum())
    old = current[..., :3][solid].astype(np.int16)
    new = packed[..., :3][solid].astype(np.int16)
    mean_delta = float(np.abs(old - new).mean()) if n_solid else 0.0
    bleed = int(((new.min(axis=1) >= WHITE_V1) & (old.min(axis=1) < WHITE_ORIG)).sum())
    metrics = dict(
        frames=frames,
        solid_pixels=n_solid,
        mean_rgb_delta=round(mean_delta, 3),
        white_bleed_pct=round(100.0 * bleed / max(1, n_solid), 3),
        silhouette_iou=round(inter / max(1, union), 4),
    )
    reasons = []
    if metrics["white_bleed_pct"] > MAX_WHITE_BLEED * 100:
        reasons.append(f"white bleed {metrics['white_bleed_pct']}% > {MAX_WHITE_BLEED * 100}%")
    if mean_delta > MAX_MEAN_DELTA:
        reasons.append(f"mean RGB delta {mean_delta:.1f} > {MAX_MEAN_DELTA}")
    if metrics["silhouette_iou"] < MIN_SILHOUETTE_IOU:
        reasons.append(f"silhouette IoU {metrics['silhouette_iou']} < {MIN_SILHOUETTE_IOU}")
    if reasons:
        return dict(status="rejected", reason="; ".join(reasons), **metrics)
    assert np.array_equal(packed[..., 3], current[..., 3])
    return dict(status="packed", packed=packed, **metrics)


# ---------------------------------------------------------------- compression
def read_palette(path: str):
    q = Image.open(path)
    q.load()
    if q.mode != "P":
        return None
    idx = np.asarray(q).copy()
    pal = np.array(q.getpalette("RGBA"), dtype=np.uint8).reshape(-1, 4)[: int(idx.max()) + 1].copy()
    trns = q.info.get("transparency")
    pal[:, 3] = 255
    if isinstance(trns, (bytes, bytearray)):
        t = np.frombuffer(trns, np.uint8)[: len(pal)]
        pal[: len(t), 3] = t
    elif isinstance(trns, int) and trns < len(pal):
        pal[trns, 3] = 0
    return idx, pal


def repair_exact_alpha(src: np.ndarray, idx: np.ndarray, pal: np.ndarray):
    """Remap pixels so every decoded alpha equals the source alpha exactly."""
    pal[pal[:, 3] >= OPAQUE_FROM, 3] = 255  # source never has 192..254 (engine rule)
    bad = pal[idx][..., 3] != src[..., 3]
    if not bad.any():
        return idx, pal, 0
    ys, xs = np.nonzero(bad)
    want = src[ys, xs, 3]
    absent = [v for v in np.unique(want) if not (pal[:, 3] == v).any()]
    if len(pal) + len(absent) > 256:
        return len(absent)  # caller retries pngquant with fewer colours
    for value in absent:
        mean = src[ys, xs][want == value][:, :3].mean(axis=0).astype(np.uint8)
        pal = np.vstack([pal, np.array([*mean, value], np.uint8)])
    px = src[ys, xs, :3].astype(np.int32)
    for value in np.unique(want):
        sel = np.nonzero(want == value)[0]
        cand = np.nonzero(pal[:, 3] == value)[0]
        cp = pal[cand, :3].astype(np.int32)
        for start in range(0, len(sel), 65536):
            chunk = sel[start : start + 65536]
            d = ((px[chunk][:, None, :] - cp[None, :, :]) ** 2).sum(-1)
            idx[ys[chunk], xs[chunk]] = cand[d.argmin(1)]
    return idx, pal, int(bad.sum())


def compress(packed: np.ndarray, out_path: Path) -> dict:
    with tempfile.TemporaryDirectory() as tmp:
        raw = os.path.join(tmp, "raw.png")
        Image.fromarray(packed, "RGBA").save(raw)
        lossless = os.path.join(tmp, "lossless.png")
        shutil.copyfile(raw, lossless)
        subprocess.run(["oxipng", "-o", "2", "--strip", "safe", "-q", lossless], check=True)
        best, method, fixed = lossless, "lossless", 0
        q = os.path.join(tmp, "q.png")
        colours, rc, repaired = 256, None, None
        while colours >= 16:
            rc = subprocess.run(
                ["pngquant", f"--quality={QUALITY}", "--speed", "3", "--strip", "--force", "--output", q,
                 str(colours), raw]
            ).returncode
            if rc != 0 or (read := read_palette(q)) is None:
                break
            repaired = repair_exact_alpha(packed, *read)
            if not isinstance(repaired, int):
                break
            colours = min(colours - 8, 256 - repaired - 4)  # leave room for the absent alpha values
            repaired = None
        if repaired is not None:
            idx, pal, fixed = repaired
            pq = os.path.join(tmp, "pq.png")
            im = Image.fromarray(idx.astype(np.uint8), "P")
            im.putpalette(pal[:, :3].ravel().tolist())
            im.save(pq, transparency=pal[:, 3].tobytes())
            subprocess.run(["oxipng", "-o", "2", "--strip", "safe", "-q", pq], check=True)
            if os.path.getsize(pq) < os.path.getsize(lossless):
                best, method = pq, "pngquant" if colours == 256 else f"pngquant-{colours}"
            else:
                method, fixed = "lossless-smaller", 0
        elif rc == 99:
            method = "lossless-quality-floor"
        elif rc != 0:
            method = f"lossless-pngquant-{rc}"
        else:
            method = "lossless-alpha-unrepairable"
        final = np.asarray(Image.open(best).convert("RGBA"))
        if not np.array_equal(final[..., 3], packed[..., 3]):
            raise RuntimeError(f"alpha changed while compressing {out_path}")
        tmp_out = out_path.with_suffix(".png.tmp")
        shutil.copyfile(best, tmp_out)
        os.replace(tmp_out, out_path)
        return dict(method=method, alpha_pixels_repaired=fixed)



# ---------------------------------------------------------------- workers
def _evaluate(job: tuple[dict, str, str]) -> dict:
    entry, source, v1_dir = job
    current = np.asarray(Image.open(source).convert("RGBA"))
    result = pack_sheet(current, entry, Path(v1_dir))
    result.pop("packed", None)
    return result


def _write(job: tuple[dict, str, str, str]) -> dict:
    entry, source, v1_dir, target = job
    current = np.asarray(Image.open(source).convert("RGBA"))
    result = pack_sheet(current, entry, Path(v1_dir))
    packed = result.pop("packed", None)
    if packed is None:  # cannot happen for a sheet that passed evaluation
        raise RuntimeError(f"{entry['sheet']} no longer passes: {result}")
    target_path = Path(target)
    staged = target_path.with_name(target_path.name + ".v1pack")
    info = compress(packed, staged)
    new_bytes = staged.read_bytes()
    if target_path.exists() and target_path.read_bytes() == new_bytes:
        staged.unlink()
        info["written"] = False
    else:
        os.replace(staged, target_path)
        info["written"] = True
    final = np.asarray(Image.open(target_path).convert("RGBA"))
    info["alpha_identical"] = bool(np.array_equal(final[..., 3], current[..., 3]))
    info["bytes_after"] = len(new_bytes)
    return info


def _present(job: tuple[dict, str]):
    entry, source = job
    return frames_present(Path(source), entry)


# ---------------------------------------------------------------- main
def classify_reason(reason: str) -> str:
    for prefix, code in (("white bleed", "white_bleed"), ("mean RGB", "mean_delta"), ("silhouette", "silhouette"),
                         ("sheet ", "geometry")):
        if reason.startswith(prefix):
            return code
    return reason.split(":", 1)[0].split(" ", 1)[0]


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--families", nargs="+", default=list(FAMILIES), choices=FAMILIES)
    ap.add_argument("--only", nargs="*", default=[], help="fnmatch globs on sheet path/stem, image_ref or family:chr:action")
    ap.add_argument("--original-root", required=True, type=Path, help="pre-pack backup laid out like assets/")
    ap.add_argument("--v1-root", type=Path, help="local copy of upscaled/ (<archive>/<path>/<action>/fNNN.png)")
    ap.add_argument("--v1-index", required=True, type=Path, help="TSV '<source .Img sha256>\\t<v1 dir>'")
    ap.add_argument("--npc-digest-index", type=Path,
                    help="TSV sheet/image_ref/status/sha256 from named BIG entries, for NPC sheets without image_digest")
    ap.add_argument("--v1-listing", type=Path, help="remote listing '<dir>/fNNN.png <bytes>' (for --plan)")
    ap.add_argument("--plan", type=Path, help="write the V1 dirs needed by candidate groups and exit")
    ap.add_argument("--report", required=True, type=Path)
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 2))
    args = ap.parse_args(argv)
    if not args.plan and not args.v1_root:
        ap.error("--v1-root is required unless --plan is given")

    by_hash: dict[str, list[str]] = collections.defaultdict(list)
    for line in args.v1_index.read_text(encoding="utf-8").splitlines():
        if line.strip():
            sha, d = line.split("\t", 1)
            by_hash[sha].append(d)
    skip = load_skip()
    sheets, characters = collect(args.families, load_npc_index(args.npc_digest_index))
    groups = group_sheets(characters, {s: e["digest"] for s, e in sheets.items()})
    if args.only:
        def hit(s: str) -> bool:
            e = sheets[s]
            names = [s, Path(s).stem, e.get("image_ref") or ""] + e["users"]
            return any(fnmatch.fnmatchcase(n, p) for p in args.only for n in names)
        groups = [g for g in groups if any(hit(s) for s in g)]
    scope = sorted(s for g in groups for s in g)

    # Pre-pack backup: every sheet we may touch must exist in --original-root.
    for s in scope:
        backup = args.original_root / s
        if s not in skip and not backup.exists() and (ASSETS / s).exists():
            backup.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ASSETS / s, backup)

    # Static checks.
    result: dict[str, dict] = {}
    v1_of: dict[str, str] = {}
    for s in scope:
        e = sheets[s]
        if s in skip:
            result[s] = dict(ok=False, reason="v2_skip")
        elif e.get("conflict"):
            result[s] = dict(ok=False, reason="conflicting_users: " + e["conflict"])
        elif not (args.original_root / s).exists():
            result[s] = dict(ok=False, reason="missing_sheet")
        elif not e["digest"]:
            result[s] = dict(ok=False, reason="no_digest")
        elif len(by_hash.get(e["digest"], [])) != 1:
            n = len(by_hash.get(e["digest"], []))
            result[s] = dict(ok=False, reason="no_v1" if n == 0 else f"ambiguous_v1: {n} dirs")
        else:
            v1_of[s] = by_hash[e["digest"]][0]
            result[s] = dict(ok=True, v1=v1_of[s])
    candidates = [g for g in groups if all(result[s]["ok"] for s in g)]

    with ProcessPoolExecutor(args.jobs) as pool:
        if args.plan:
            listing: dict[str, set[int]] = collections.defaultdict(set)
            for line in args.v1_listing.read_text(encoding="utf-8").splitlines():
                path = line.rsplit(" ", 1)[0]
                d, f = path.rsplit("/", 1)
                listing[d].add(int(f[1:4]))
            todo = [s for g in candidates for s in g]
            present = dict(zip(todo, pool.map(_present, [(sheets[s], str(args.original_root / s)) for s in todo], chunksize=4)))
            for s in todo:
                p = present[s]
                if isinstance(p, str):
                    result[s] = dict(ok=False, reason=p)
                elif missing := sorted(set(p) - listing.get(v1_of[s], set())):
                    result[s] = dict(ok=False, reason=f"partial: {len(missing)} frames without V1")
            ok_groups = [g for g in candidates if all(result[s]["ok"] for s in g)]
            dirs = sorted({v1_of[s] for g in ok_groups for s in g})
            args.plan.write_text("".join(d + "\n" for d in dirs), encoding="utf-8")
            print(f"groups {len(groups)}; statically ok {len(candidates)}; complete {len(ok_groups)}; "
                  f"sheets {sum(map(len, ok_groups))}; V1 dirs {len(dirs)} -> {args.plan}")
            return 0

        todo = []
        for g in candidates:
            for s in g:
                if not (args.v1_root / v1_of[s]).is_dir():
                    result[s] = dict(ok=False, reason="v1_not_fetched")
                else:
                    todo.append(s)
        jobs = [(sheets[s], str(args.original_root / s), str(args.v1_root / v1_of[s])) for s in todo]
        for s, r in zip(todo, pool.map(_evaluate, jobs, chunksize=2)):
            status = r.pop("status")
            result[s].update(r)
            if status != "packed":
                result[s]["ok"] = False
        packable = packable_groups(groups, {s: r["ok"] for s, r in result.items()})

        writes = sorted(packable) if not args.dry_run else []
        jobs = [(sheets[s], str(args.original_root / s), str(args.v1_root / v1_of[s]), str(ASSETS / s)) for s in writes]
        for s, info in zip(writes, pool.map(_write, jobs, chunksize=1)):
            result[s].update(info)
            print(f"packed {s} {info['method']} {result[s]['mean_rgb_delta']} {info['bytes_after']}", flush=True)

    restored = []
    for s in scope:
        result[s]["bytes_before"] = (args.original_root / s).stat().st_size if (args.original_root / s).exists() else None
        if s in packable or s in skip or args.dry_run:
            continue
        original, target = args.original_root / s, ASSETS / s
        if original.exists() and (not target.exists() or target.read_bytes() != original.read_bytes()):
            shutil.copy2(original, target)
            restored.append(s)

    # Character report.
    group_of = {s: i for i, g in enumerate(groups) for s in g}
    chars = []
    for (family, key), members in sorted(characters.items()):
        members = [s for s in members if s in group_of]
        if not members:
            continue
        g = groups[group_of[members[0]]]
        failing = {s: result[s].get("reason", "") for s in g if not result[s]["ok"]}
        own = {s: r for s, r in failing.items() if s in members}
        bleed_band = bool(failing) and all(
            r.startswith("white bleed") and "mean RGB" not in r and "silhouette" not in r
            and result[s]["white_bleed_pct"] <= 4.0 for s, r in failing.items())
        chars.append(dict(
            family=family, chr=key, packed=not failing, sheets=members,
            reason=None if not failing else (next(iter(own.values())) if own else "linked: " + next(iter(failing.values()))),
            failing=failing, bleed_band_only=bleed_band))
    rows = [dict(sheet=s, family=sheets[s]["family"], users=sheets[s]["users"][:6], packed=s in packable,
                 restored=s in restored, **result[s]) for s in scope]
    summary = collections.defaultdict(collections.Counter)
    for c in chars:
        summary[c["family"]]["packed" if c["packed"] else "original"] += 1
        if not c["packed"]:
            summary[c["family"]]["why:" + classify_reason(c["reason"])] += 1
    report = dict(dry_run=args.dry_run, families=args.families, groups=len(groups), packable_sheets=len(packable),
                  restored=restored, summary=summary, characters=chars, sheets=rows)
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    for family, counter in summary.items():
        print(family, dict(counter.most_common()))
    print(f"packable sheets {len(packable)}; restored {len(restored)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
