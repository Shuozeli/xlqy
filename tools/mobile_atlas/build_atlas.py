"""Mobile atlas tool (docs/mobile-redesign.md §6.2, milestone M0 prototype).

Trims every frame of the original sprite sheets to its opaque box, keeps the
anchor and per-frame offsets from the existing sprite meta, downscales to
the mobile render scale and packs the frames into 2048x2048 WebP pages. The
metadata is a FlatBuffers art table (schema/mobile/art.fbs), never JSON.

    uv run --with pillow --with numpy --with flatbuffers \
        python tools/mobile_atlas/build_atlas.py --out mobile/public/atlas

Default set = the M0 prototype: three enemies (万年树妖 8000x4800, 山鸡
3200x1920, 蝙蝠 mixed 240x180 cells), the warrior-male player with
equipment 1 on mount 武士/001, and 杭州城 (tiles, ground and scene objects).

`--stats-only --set full` trims and packs the complete package without
encoding or writing pages, for the size extrapolation.
`--bake-ground 杭州城` also bakes that map's 1024x512 ground chunks in memory
and reports their WebP size (the offline-bake option of §6.2).
"""
from __future__ import annotations

import argparse
import hashlib
import io
import math
import os
import struct
import sys
import time
from collections import defaultdict
from dataclasses import dataclass
from multiprocessing import Pool
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import art_writer as aw  # noqa: E402
import map_resource  # noqa: E402
import sources as src  # noqa: E402
from pack import PagePacker  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent.parent
ASSETS = ROOT / "assets"
DATA = ROOT / "data"
PAD = 1  # transparent texels around every frame (bilinear filtering never bleeds)

Image.MAX_IMAGE_PIXELS = None


def png_size(path: Path) -> tuple[int, int] | None:
    try:
        with open(path, "rb") as fh:
            head = fh.read(24)
    except OSError:
        return None
    if head[:8] != b"\x89PNG\r\n\x1a\n":
        return None  # missing, or an LFS pointer that was never checked out
    return struct.unpack(">II", head[16:24])


@dataclass
class Trimmed:
    """One source frame after trimming and scaling (pixels may be omitted)."""
    bx: int
    by: int
    bw: int
    bh: int
    tw: int
    th: int
    digest: bytes
    pixels: bytes | None


def _scaled(w: int, h: int, scale: float) -> tuple[int, int]:
    return max(1, round(w * scale)), max(1, round(h * scale))


RESAMPLE = {
    "box": Image.Resampling.BOX,
    "bilinear": Image.Resampling.BILINEAR,
    "lanczos": Image.Resampling.LANCZOS,
}


def trim_image(job: tuple[str, list[tuple[int, int, int, int]], float, bool, str, int]) -> tuple[str, list[Trimmed | None], int]:
    """Worker: trims the cells of one source image. Returns (image, trims, decoded bytes)."""
    rel, rects, scale, keep_pixels, resample, snap = job
    path = ASSETS / rel
    try:
        img = Image.open(path)
        img.load()
    except (OSError, ValueError):
        return rel, [None] * len(rects), 0
    img = img.convert("RGBA")
    arr = np.asarray(img)
    decoded = arr.nbytes
    out: list[Trimmed | None] = []
    for x, y, w, h in rects:
        cell = arr[max(0, y):min(arr.shape[0], y + h), max(0, x):min(arr.shape[1], x + w)]
        if cell.size == 0:
            out.append(None)
            continue
        alpha = cell[..., 3]
        rows = np.flatnonzero(alpha.any(axis=1))
        if rows.size == 0:
            out.append(None)
            continue
        cols = np.flatnonzero(alpha.any(axis=0))
        by, bx = int(rows[0]), int(cols[0])
        bh, bw = int(rows[-1]) - by + 1, int(cols[-1]) - bx + 1
        crop = np.ascontiguousarray(cell[by:by + bh, bx:bx + bw])
        # Offsets are relative to the requested rectangle even when it starts off-image.
        bx += max(0, x) - x
        by += max(0, y) - y
        tw, th = _scaled(bw, bh, scale)
        if (tw, th) != (bw, bh):
            scaled = np.array(Image.fromarray(crop, "RGBA").resize((tw, th), RESAMPLE[resample]))
            if snap:
                # The sources use a handful of alpha levels (shadows at 63/95/128...);
                # resampling adds near-0/near-255 fringe values that only cost bytes.
                a = scaled[..., 3]
                a[a <= snap] = 0
                a[a >= 255 - snap] = 255
        else:
            scaled = crop
        raw = scaled.tobytes()
        digest = hashlib.blake2b(raw + struct.pack("<II", tw, th), digest_size=16).digest()
        out.append(Trimmed(bx, by, bw, bh, tw, th, digest, raw if keep_pixels else None))
    return rel, out, decoded


@dataclass
class GroupResult:
    name: str
    sprites: int = 0
    frames: int = 0
    unique_frames: int = 0
    empty_frames: int = 0
    images: int = 0
    missing_images: int = 0
    decoded_bytes: int = 0
    png_bytes: int = 0
    trimmed_source_px: int = 0
    atlas_texels: int = 0
    pages: int = 0
    efficiency: float = 0.0
    webp_bytes: int = 0
    lossless_bytes: int = 0
    seconds: float = 0.0


def encode_webp(page: np.ndarray, quality: int, lossless: bool = False, alpha_quality: int = 100) -> bytes:
    buf = io.BytesIO()
    mode = "RGBA" if page.shape[2] == 4 else "RGB"
    params = {"lossless": True, "quality": 100, "method": 4} if lossless else {
        "quality": quality, "method": 4, "alpha_quality": alpha_quality}
    Image.fromarray(page, mode).save(buf, "WEBP", exact=False, **params)
    return buf.getvalue()


def trim_sprite(job: tuple[list[tuple[str, list[tuple[int, int, int, int]]]], float, bool, str, int]):
    """Worker: trims every source image of one sprite."""
    images, scale, keep, resample, snap = job
    return [trim_image((rel, rects, scale, keep, resample, snap)) for rel, rects in images]


class PageWriter:
    """Composes and encodes pages once the packer has closed them, so a full
    build holds only the open pages' frames in memory."""

    def __init__(self, name: str, args, page_base: int, out_pages: list[aw.OutPage], res: GroupResult):
        self.name, self.args, self.base, self.out_pages, self.res = name, args, page_base, out_pages, res
        self.pending: dict[int, list[tuple[aw.Frame, Trimmed]]] = defaultdict(list)
        self.flushed = 0

    def add(self, frame: aw.Frame, t: Trimmed) -> None:
        self.pending[frame.page - self.base].append((frame, t))

    def flush(self, upto: int) -> None:
        while self.flushed < upto:
            index = self.flushed
            page = np.zeros((self.args.page, self.args.page, 4), dtype=np.uint8)
            for frame, t in self.pending.pop(index, []):
                page[frame.v:frame.v + t.th, frame.u:frame.u + t.tw] = \
                    np.frombuffer(t.pixels, dtype=np.uint8).reshape(t.th, t.tw, 4)
            data = encode_webp(page, self.args.quality, alpha_quality=self.args.alpha_quality)
            if self.args.lossless_ref:
                self.res.lossless_bytes += len(encode_webp(page, 100, lossless=True))
            self.res.webp_bytes += len(data)
            file = f"pages/{self.name}-{index:03d}.webp"
            if not self.args.measure_only:
                out_dir = Path(self.args.out) / "pages"
                out_dir.mkdir(parents=True, exist_ok=True)
                (Path(self.args.out) / file).write_bytes(data)
            self.out_pages.append(aw.OutPage(file, self.args.page, self.args.page, len(data),
                                             hashlib.sha256(data).digest()))
            self.flushed += 1


def build_group(name: str, sprites: list[src.Sprite], args, pool: Pool,
                page_base: int, out_pages: list[aw.OutPage]) -> tuple[GroupResult, list[aw.OutSprite], list]:
    started = time.time()
    res = GroupResult(name, sprites=len(sprites))
    keep = not args.stats_only
    jobs = []
    for sp in sprites:
        by_image: dict[str, list[tuple[int, int, int, int]]] = defaultdict(list)
        for action in sp.actions:
            for cell in action.cells:
                if cell is not None:
                    rect = (cell.x, cell.y, cell.w, cell.h)
                    if rect not in by_image[cell.image]:
                        by_image[cell.image].append(rect)
        jobs.append((list(by_image.items()), args.scale, keep, args.resample, args.alpha_snap))
    seen_images: set[str] = set()
    packer = PagePacker(args.page)
    writer = PageWriter(name, args, page_base, out_pages, res)
    placed: dict[bytes, aw.Frame] = {}
    out_sprites: list[aw.OutSprite] = []
    per_sprite = []
    def batched():
        # Bounded look-ahead: workers trim the next few sprites while this
        # process packs and encodes, without buffering a whole group's pixels.
        step = max(1, args.jobs * 2)
        for i in range(0, len(jobs), step):
            yield from pool.map(trim_sprite, jobs[i:i + step], chunksize=1)

    for sp, job, results in zip(sprites, jobs, batched()):
        trims: dict[tuple, Trimmed | None] = {}
        for (rel, rects), (_, out, decoded) in zip(job[0], results):
            if rel not in seen_images:
                seen_images.add(rel)
                res.images += 1
                res.decoded_bytes += decoded
                res.missing_images += decoded == 0
                p = ASSETS / rel
                res.png_bytes += p.stat().st_size if p.exists() else 0
            for rect, t in zip(rects, out):
                trims[(rel,) + rect] = t
        texels = 0
        # Tallest frames first within a sprite: fewer skyline gaps.
        for t in sorted((t for t in trims.values() if t is not None), key=lambda t: (-t.th, -t.tw)):
            if t.digest in placed:
                continue
            spot = packer.place(t.tw + 2 * PAD, t.th + 2 * PAD)
            frame = aw.Frame(page_base + spot.page, spot.x + PAD, spot.y + PAD, t.tw, t.th)
            placed[t.digest] = frame
            if keep:
                writer.add(frame, t)
            res.atlas_texels += t.tw * t.th
            texels += t.tw * t.th
        actions = []
        for action in sp.actions:
            frames = []
            for cell in action.cells:
                res.frames += 1
                t = None if cell is None else trims[(cell.image, cell.x, cell.y, cell.w, cell.h)]
                if t is None:
                    res.empty_frames += 1
                    frames.append(aw.Frame())
                    continue
                res.trimmed_source_px += t.bw * t.bh
                base = placed[t.digest]
                frames.append(aw.Frame(base.page, base.u, base.v, base.w, base.h,
                                       cell.ox + t.bx, cell.oy + t.by, t.bw, t.bh))
            actions.append(aw.OutAction(action.name, action.directions, action.frames_per_direction,
                                        action.frame_ms, frames, action.first_frame_offset_y, action.source))
        out_sprites.append(aw.OutSprite(sp.key, src.KIND[sp.kind], actions))
        per_sprite.append((sp.key, texels))
        if keep:
            writer.flush(max(0, len(packer.pages) - packer.open_pages))
    if keep:
        writer.flush(len(packer.pages))
    res.unique_frames = len(placed)
    res.pages = len(packer.pages)
    res.efficiency = packer.efficiency()
    res.seconds = time.time() - started
    return res, out_sprites, per_sprite


# ---------------------------------------------------------------- ground bake

_BAKE: dict = {}


def _bake_init(res: map_resource.MapResource, chunk_w: int, chunk_h: int, scale: float, quality: int):
    _BAKE.update(res=res, cw=chunk_w, ch=chunk_h, scale=scale, quality=quality, cache={})


def _bake_image(rel: str):
    cache = _BAKE["cache"]
    if rel not in cache:
        try:
            cache[rel] = Image.open(ASSETS / rel).convert("RGBA")
        except (OSError, ValueError):
            cache[rel] = None
    return cache[rel]


def bake_chunk(origin: tuple[int, int]) -> tuple[int, int, int]:
    res = _BAKE["res"]
    cw, ch = _BAKE["cw"], _BAKE["ch"]
    x0, y0 = origin
    canvas = Image.new("RGBA", (cw, ch), (0, 0, 0, 255))
    tile_dir = map_resource.package_path(res.tile_base.removeprefix("assets/"))
    cell_w = res.world_width / res.tile_columns
    cell_h = res.world_height / res.tile_rows
    c0, c1 = int(x0 // cell_w), int(math.ceil((x0 + cw) / cell_w))
    r0, r1 = int(y0 // cell_h), int(math.ceil((y0 + ch) / cell_h))
    for row in range(max(0, r0), min(res.tile_rows, r1)):
        for col in range(max(0, c0), min(res.tile_columns, c1)):
            encoded = res.tile_indices[row * res.tile_columns + col]
            if encoded == 0:
                continue
            tile = _bake_image(f"{tile_dir}/{res.tile_names[encoded - 1]}.png")
            if tile is not None:
                canvas.paste(tile, (int(col * cell_w - x0), int(row * cell_h - y0)), tile)
    for o in res.ground_objects:
        if o.frame_count > 1 or o.x2 <= x0 or o.y2 <= y0 or o.x1 >= x0 + cw or o.y1 >= y0 + ch:
            continue
        img = _bake_image(map_resource.package_path(o.sprite))
        if img is not None:
            canvas.paste(img, (o.x1 - x0, o.y1 - y0), img)
    tw, th = _scaled(cw, ch, _BAKE["scale"])
    small = np.asarray(canvas.convert("RGB").resize((tw, th), Image.Resampling.LANCZOS))
    return x0, y0, len(encode_webp(small, _BAKE["quality"]))


def bake_ground(map_name: str, args) -> dict:
    path, res = map_resource.find(ASSETS / "maps", map_name)
    cw, ch = 1024, 512
    origins = [(x, y) for y in range(0, res.world_height, ch) for x in range(0, res.world_width, cw)]
    started = time.time()
    with Pool(args.jobs, initializer=_bake_init, initargs=(res, cw, ch, args.scale, args.quality)) as pool:
        sizes = list(pool.imap_unordered(bake_chunk, origins, chunksize=8))
    total = sum(s for _, _, s in sizes)
    tw, th = _scaled(cw, ch, args.scale)
    return {"map": map_name, "chunks": len(origins), "bytes": total, "texels": len(origins) * tw * th,
            "world_px": res.world_width * res.world_height, "seconds": time.time() - started}


# ---------------------------------------------------------------- sets

def prototype_groups(extra: list[str]) -> tuple[dict[str, list[src.Sprite]], list[src.Composite]]:
    groups: dict[str, list[src.Sprite]] = {}
    groups["enemies"] = [src.actor_sprite(DATA, "enemies", n) for n in ("万年树妖", "山鸡", "蝙蝠")]
    player, comps = src.player_variant(ASSETS, DATA, "warrior-male", "1")
    groups["player"] = player
    mount, mcomps = src.mount_with_rider(DATA, "武士/001", "武士/男", "1")
    groups["mount"] = mount
    _, res = map_resource.find(ASSETS / "maps", "杭州城")
    sizes = lambda rel: png_size(ASSETS / rel)  # noqa: E731
    groups["hz-npcs"] = src.map_npcs(ASSETS, DATA, res)
    if extra:
        groups["extra"] = src.sprites_by_key(DATA, extra)
    groups["hz-ground"], _ = src.map_sprites(ASSETS, res, sizes, "ground")
    groups["hz-scene"], _ = src.map_sprites(ASSETS, res, sizes, "scene")
    return groups, comps + mcomps


def full_groups() -> tuple[dict[str, list[src.Sprite]], list[src.Composite]]:
    groups: dict[str, list[src.Sprite]] = {}
    for cat in ("enemies", "npcs", "pets", "summons"):
        groups[cat] = src.actor_sprites(DATA, cat)
    groups["player"], comps = src.all_players(ASSETS, DATA)
    groups["mount"], mcomps = src.all_mounts(DATA)
    groups["fx"] = src.skill_fx(ASSETS)
    sizes = lambda rel: png_size(ASSETS / rel)  # noqa: E731
    seen: dict[str, src.Sprite] = {}
    for path in sorted((ASSETS / "maps").glob("*.fbs")):
        try:
            res = map_resource.read(path)
        except Exception:  # noqa: BLE001 - not a typed map frame
            continue
        for sp in src.map_sprites(ASSETS, res, sizes)[0]:
            seen.setdefault(sp.key, sp)
    groups["maps"] = list(seen.values())
    return groups, comps + mcomps


def report_line(r: GroupResult) -> str:
    mb = lambda n: f"{n / 1e6:.1f} MB"  # noqa: E731
    return (f"{r.name:12s} sprites {r.sprites:5d} frames {r.frames:7d} unique {r.unique_frames:7d} "
            f"empty {r.empty_frames:6d} images {r.images:6d} (missing {r.missing_images}) "
            f"src PNG {mb(r.png_bytes)} decoded {mb(r.decoded_bytes)} | trimmed {r.trimmed_source_px / 1e6:.1f} Mpx "
            f"atlas {r.atlas_texels / 1e6:.1f} Mtexel pages {r.pages} eff {r.efficiency:.2f} "
            f"GPU {mb(r.pages * 4 * 2048 * 2048)} | webp {mb(r.webp_bytes)}"
            + (f" lossless {mb(r.lossless_bytes)}" if r.lossless_bytes else "") + f" | {r.seconds:.0f}s")


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", required=True, help="output directory (art.xlart + pages/)")
    ap.add_argument("--set", choices=["prototype", "full"], default="prototype")
    ap.add_argument("--scale", type=float, default=0.84, help="atlas texels per source pixel")
    ap.add_argument("--page", type=int, default=2048)
    ap.add_argument("--quality", type=int, default=84, help="lossy WebP quality (alpha stays lossless)")
    ap.add_argument("--lossless-ref", action="store_true", help="also measure lossless WebP pages")
    ap.add_argument("--stats-only", action="store_true", help="trim and pack only; write and encode nothing")
    ap.add_argument("--measure-only", action="store_true", help="encode pages to measure them but write nothing")
    ap.add_argument("--per-sprite", type=int, default=0, help="print the N largest sprites of each group")
    ap.add_argument("--bake-ground", default="", help="bake this map's ground chunks in memory and report sizes")
    ap.add_argument("--resample", choices=sorted(RESAMPLE), default="box")
    ap.add_argument("--alpha-snap", type=int, default=4, help="alpha <= N -> 0 and >= 255-N -> 255 after scaling")
    ap.add_argument("--alpha-quality", type=int, default=100, help="WebP alpha quality (100 = lossless alpha)")
    ap.add_argument("--extra", default="", help="comma-separated extra actor keys (npcs/<id>, enemies/<id>)")
    ap.add_argument("--only", default="", help="comma-separated group names to build")
    ap.add_argument("--jobs", type=int, default=max(1, min(6, (os.cpu_count() or 2) - 2)))
    args = ap.parse_args(argv)

    extra = [k for k in args.extra.split(",") if k]
    groups, composites = prototype_groups(extra) if args.set == "prototype" else full_groups()
    if args.only:
        wanted = set(args.only.split(","))
        groups = {k: v for k, v in groups.items() if k in wanted}
    out = Path(args.out)
    if not (args.stats_only or args.measure_only):
        out.mkdir(parents=True, exist_ok=True)
    pages: list[aw.OutPage] = []
    sprites: list[aw.OutSprite] = []
    results = []
    with Pool(args.jobs) as pool:
        page_base = 0
        for name, group in groups.items():
            r, s, per_sprite = build_group(name, group, args, pool, page_base, pages)
            page_base += r.pages
            sprites += s
            results.append(r)
            print(report_line(r), flush=True)
            if args.per_sprite and r.atlas_texels:
                rate = (r.webp_bytes / r.atlas_texels) if r.webp_bytes else 0.0
                for key, texels in sorted(per_sprite, key=lambda x: -x[1])[:args.per_sprite]:
                    print(f"    {key:48s} {texels / 1e6:6.2f} Mtexel  ~{texels * rate / 1e6:5.2f} MB")
    total = GroupResult("TOTAL")
    for r in results:
        for f in ("sprites", "frames", "unique_frames", "empty_frames", "images", "missing_images", "decoded_bytes",
                  "png_bytes", "trimmed_source_px", "atlas_texels", "pages", "webp_bytes", "lossless_bytes", "seconds"):
            setattr(total, f, getattr(total, f) + getattr(r, f))
    total.efficiency = total.atlas_texels / max(1, total.pages * args.page * args.page)
    print(report_line(total))
    if not (args.stats_only or args.measure_only):
        comps = [aw.OutComposite(c.key, c.layers, c.directions, c.frames_per_direction, c.orders) for c in composites]
        table = aw.build(args.scale, pages, sprites, comps, [])
        (out / "art.xlart").write_bytes(table)
        print(f"art table: {out / 'art.xlart'} ({len(table)} bytes, {len(sprites)} sprites, "
              f"{len(comps)} composites, {len(pages)} pages)")
    if args.bake_ground:
        g = bake_ground(args.bake_ground, args)
        print(f"ground bake {g['map']}: {g['chunks']} chunks of 1024x512 world px, "
              f"{g['texels'] / 1e6:.0f} Mtexel, webp {g['bytes'] / 1e6:.1f} MB "
              f"({g['bytes'] / g['chunks'] / 1e3:.1f} KB/chunk, {g['bytes'] / g['world_px'] * 1e6:.0f} B per world Mpx), "
              f"{g['seconds']:.0f}s")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
