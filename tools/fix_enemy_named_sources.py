#!/usr/bin/env python3
"""Rebind enemy actions to the .Img the original client actually loads.

The historical exporter (export_enemy_visuals.py,
outside this repository) read `game_data/extracted`, whose file names were
paired with BIG entries by position and are therefore mislabelled. For some
actions the manifest `image_digest`, the geometry, or (for regenerated V2
sheets) the pixels came from a different image than the one named by the
action's CHR reference.

Original resolution (blade/src/KmBigFile.cpp DISK_FIRST -> OpenPack ->
KmBigList::Find; GameClient/Src/Main.cpp LoadBigFiles): `[Patch]` archives of
xlqy2.ini are searched first (last listed first), then `[File]` archives (last
listed first; the list is MRU-ordered at runtime, so a path present with
different content in two main archives is refused as ambiguous). Inside an
archive the entry is found by name; this tool joins names to entries with the
verified UTF-8 FNV-1a name/FileId bijection (tools/item_icon_source.py).

For every enemy action this tool:
  1. resolves the CHR by name and checks its [衣服] action reference equals the
     manifest image_ref (otherwise reports and leaves it alone);
  2. resolves that image by name and derives the exporter's descriptor fields
     (frame_width/height = canvas, frame_count = frames // directions *
     directions, trailing_frames, frames_per_direction, centre, first-frame
     offsets, quad offsets, image_digest = SHA-256 of the .Img);
  3. rewrites metadata that differs (action, and the visual-level mirror of
     the standing action);
  4. when the shipped sheet's silhouette does not match the named image
     (IoU < --reexport-below, default 0.5), re-exports the sheet in the
     exporter layout (canvas cells, frames_per_direction columns, rows =
     ceil(frames / columns)), with the engine alpha rule, then the 2026-11-15
     lossy step (pngquant 60-90 + exact alpha repair + oxipng), and removes
     the sheet from tools/fix_actor_alpha_skip.txt. A sheet is only rewritten
     when every action using it resolves to the same image.

    uv run --with pillow --with numpy python tools/fix_enemy_named_sources.py \
        --source ~/projects/xlqy/仙侣奇缘2 --report report.json [--apply]
"""

from __future__ import annotations

import argparse
import collections
import hashlib
import json
import math
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
sys.path.insert(0, str(TOOLS))
sys.path.insert(0, str(REPO.parent))

import img_decode  # noqa: E402  (../img_decode.py, the shared .Img decoder)
from item_icon_source import normalize_virtual_path, read_big_archive  # noqa: E402

GEOMETRY_KEYS = ("frame_width", "frame_height", "frame_count", "source_frame_count", "trailing_frames",
                 "frames_per_direction", "center_x", "center_y", "first_frame_offset_y_by_direction",
                 "quad_offsets", "image_digest")


def ini_sections(text: str) -> dict[str, list[tuple[str, str]]]:
    sections: dict[str, list[tuple[str, str]]] = collections.defaultdict(list)
    current = ""
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith((";", "#")):
            continue
        if line.startswith("[") and line.endswith("]"):
            current = line[1:-1].strip()
        elif "=" in line:
            key, value = line.split("=", 1)
            sections[current].append((key.strip(), value.strip()))
    return sections


def decode_text(raw: bytes) -> str:
    for encoding in ("utf-8", "gb18030"):
        try:
            return raw.decode(encoding)
        except UnicodeDecodeError:
            continue
    raise ValueError("undecodable CHR")


class Resolver:
    """Static model of KmBigList::Find over the archives listed in xlqy2.ini."""

    def __init__(self, source: Path):
        ini = ini_sections((source / "xlqy2.ini").read_bytes().decode("gb18030"))
        names = lambda section: [v for _, v in ini.get(section, []) if v.lower().endswith(".big")]  # noqa: E731
        self.order = list(reversed(names("Patch"))) + list(reversed(names("File")))
        self.patches = set(names("Patch"))
        self.archives = {}
        for name in self.order:
            path = source / name
            if path.exists():
                self.archives[name] = read_big_archive(path, name)

    def resolve(self, virtual: str) -> tuple[bytes | None, str]:
        path = normalize_virtual_path(virtual)
        hits = [(n, self.archives[n].by_path[path]) for n in self.order
                if n in self.archives and path in self.archives[n].by_path]
        if not hits:
            return None, "missing"
        first_name, first = hits[0]
        body = first.read_bytes()
        if first_name not in self.patches:
            others = {h.read_bytes() for _, h in hits[1:]}
            if any(o != body for o in others):
                return None, "ambiguous-main-archives"
        return body, first_name


def descriptor(body: bytes, directions: int) -> tuple[dict, "img_decode.ImgFile"]:
    with tempfile.NamedTemporaryFile(suffix=".Img") as handle:
        handle.write(body)
        handle.flush()
        img = img_decode.ImgFile(Path(handle.name))
    per = img.frames // directions
    return dict(
        frame_width=img.width,
        frame_height=img.height,
        frame_count=per * directions,
        source_frame_count=img.frames,
        trailing_frames=img.frames % directions,
        frames_per_direction=per,
        center_x=img.center_x,
        center_y=img.center_y,
        first_frame_offset_y_by_direction=[img.frame_geometry(d * per)[3] for d in range(directions)],
        quad_offsets=[list(v) for v in img.quad_offsets],
        image_digest=hashlib.sha256(body).hexdigest(),
    ), img


def export_sheet(img, directions: int) -> np.ndarray:
    """Exporter layout: canvas cells, per-direction columns, ceil(frames/columns) rows."""
    columns = max(1, img.frames // directions)
    rows = math.ceil(img.frames / columns)
    sheet = Image.new("RGBA", (img.width * columns, img.height * rows), (0, 0, 0, 0))
    for index in range(img.frames):
        sheet.alpha_composite(img.decode_frame(index), ((index % columns) * img.width, (index // columns) * img.height))
    return np.asarray(sheet)


def silhouette_iou(sheet_path: Path, expected: np.ndarray) -> float:
    current = Image.open(sheet_path).convert("RGBA")
    if current.size != (expected.shape[1], expected.shape[0]):
        current = current.resize((expected.shape[1], expected.shape[0]), Image.NEAREST)
    a = np.asarray(current)[..., 3] > 0
    b = expected[..., 3] > 0
    return float((a & b).sum() / max(1, (a | b).sum()))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--source", type=Path, required=True, help="original install with xlqy2.ini and *.big")
    ap.add_argument("--assets", type=Path, default=REPO / "assets")
    ap.add_argument("--report", type=Path, required=True)
    ap.add_argument("--reexport-below", type=float, default=0.5)
    ap.add_argument("--apply", action="store_true")
    args = ap.parse_args(argv)

    resolver = Resolver(args.source)
    manifest_path = args.assets / "enemies/manifest.json"
    text = manifest_path.read_text(encoding="utf-8")
    manifest = json.loads(text)
    skip_path = TOOLS / "fix_actor_alpha_skip.txt"

    rows, by_sheet = [], collections.defaultdict(list)
    for key, visual in manifest["visuals"].items():
        chr_body, chr_from = resolver.resolve(key)
        sections = ini_sections(decode_text(chr_body)) if chr_body else {}
        clothes = dict(sections.get("衣服", []))
        for action, layer in visual["actions"].items():
            row = dict(chr=key, action=action, sheet=layer["sheet"].replace("/static/", "", 1),
                       image_ref=layer["image_ref"], chr_archive=chr_from)
            rows.append(row)
            ref = clothes.get(action)
            if not ref or normalize_virtual_path(ref) != normalize_virtual_path(layer["image_ref"]):
                row["status"] = f"chr-reference-differs: {ref!r}"
                continue
            body, image_from = resolver.resolve(ref)
            if body is None:
                row["status"] = f"image-{image_from}"
                continue
            want, img = descriptor(body, layer["directions"])
            row.update(image_archive=image_from, correct_sha256=want["image_digest"])
            changed = {k: [layer.get(k), v] for k, v in want.items() if layer.get(k) != v}
            row["changed_fields"] = sorted(changed)
            row["status"] = "ok" if not changed else "metadata"
            by_sheet[row["sheet"]].append((row, want, img, layer))

    # Pixel check per sheet (all its users must agree on the image).
    sheet_actions = {}
    for sheet, users in sorted(by_sheet.items()):
        digests = {w["image_digest"] for _, w, _, _ in users}
        row0, want0, img0, layer0 = users[0]
        expected = export_sheet(img0, layer0["directions"])
        iou = silhouette_iou(args.assets / sheet, expected)
        dims = Image.open(args.assets / sheet).size == (expected.shape[1], expected.shape[0])
        action = "keep"
        if iou < args.reexport_below:
            action = "reexport" if len(digests) == 1 else "refused-users-disagree"
        for row, *_ in users:
            row.update(sheet_iou=round(iou, 4), sheet_dims_match=dims, sheet_action=action)
        sheet_actions[sheet] = (action, expected)

    skip = skip_path.read_text(encoding="utf-8").splitlines()
    removed, written = [], []
    if args.apply:
        from pack_v1_sheets import compress  # noqa: E402  (pngquant 60-90 + exact alpha + oxipng)

        for sheet, (action, expected) in sheet_actions.items():
            if action != "reexport":
                continue
            target = args.assets / sheet
            info = compress(np.ascontiguousarray(expected), target)
            written.append(dict(sheet=sheet, bytes=target.stat().st_size, **info))
            if sheet in skip:
                skip.remove(sheet)
                removed.append(sheet)
        for row, want, _, layer in (u for users in by_sheet.values() for u in users):
            for k in GEOMETRY_KEYS:
                layer[k] = want[k]
        for key, visual in manifest["visuals"].items():
            stand = visual["actions"].get("站立")
            if stand and visual.get("sheet") == stand["sheet"]:
                for k in GEOMETRY_KEYS:
                    if k in visual:
                        visual[k] = stand[k]
        new_text = json.dumps(manifest, ensure_ascii=False, indent=2 if text.lstrip().startswith("{\n") else None)
        manifest_path.write_text(new_text + ("\n" if text.endswith("\n") else ""), encoding="utf-8")
        skip_path.write_text("\n".join(skip) + "\n", encoding="utf-8")

    summary = collections.Counter(r["status"].split(":")[0] for r in rows)
    summary.update(f"sheet:{a}" for a, _ in sheet_actions.values())
    args.report.write_text(json.dumps(dict(apply=args.apply, summary=summary, reexported=written,
                                           removed_from_skip=removed, rows=rows),
                                      ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(dict(summary))
    return 0


if __name__ == "__main__":
    sys.exit(main())
