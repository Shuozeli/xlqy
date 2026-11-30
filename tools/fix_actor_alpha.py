#!/usr/bin/env python3
"""Apply the original engine's alpha rule to exported actor sprite PNGs.

Source: blade/src/GmDrawImageAlpha.cpp (used by KmObj::DrawAlpha for every
actor, mount and pet). Paletted IMG runs carry an alpha byte; the engine
copies a run unblended when that byte is >= 0xC0 and otherwise blends at
(alpha >> 3) / 32. The exporters (img_decode.py) kept the raw byte as PNG
alpha, so pixels stored at 192 and 224 drew 75-88 % opaque instead of solid
and the ground showed through (most visible on mounts).

Every original character, mount, NPC and pet image is paletted (checked in
hero8/hero9/npc1/npc3), so the correction is: alpha >= 192 -> 255; lower
alpha already equals the engine's blend weight and is left unchanged.

    uv run --with pillow python tools/fix_actor_alpha.py [--check]

Rewrites PNGs in place under assets/{player,npcs,enemies,pets,mounts/sheets,
summons,ui,items,skills,img,tiles,png}
(except the regenerated Gemini V2 sheets listed in
tools/fix_actor_alpha_skip.txt, which keep their generated alpha)
and updates every `sha256`/`bytes`/`sheet_sha256` pin in the asset manifests
that names a rewritten file. --check only reports how many files would change.

2026-11-15: assets were lossily palette-quantized (pngquant, then oxipng).
That pipeline keeps every pixel in its source alpha class (0 / 1-191 /
192-255) and snaps palette alpha >= 192 to 255 for every file not in the skip
list, so --check must keep reporting 0. A file this tool fixes is re-saved as
RGBA (unquantized); re-run the quantizer on it if size matters.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

from PIL import Image

OPAQUE_FROM = 0xC0
ROOTS = ["player", "npcs", "enemies", "pets", "mounts/sheets", "summons", "ui", "items", "skills", "img", "tiles", "png"]
LUT = [255 if value >= OPAQUE_FROM else value for value in range(256)]


def fix_png(path: Path, check: bool) -> tuple[str, str] | None:
    """Return (old_sha, new_sha) when the file changes."""
    data = path.read_bytes()
    image = Image.open(path)
    image.load()
    # Since 2026-11-15 the shipped PNGs are palette-quantized (pngquant +
    # oxipng), so alpha usually lives in a tRNS chunk of a "P" image. Judge
    # the decoded RGBA pixels, not the storage mode, or such files would be
    # skipped silently.
    if image.mode != "RGBA":
        if image.mode not in ("P", "PA", "LA") and "transparency" not in image.info:
            return None
        image = image.convert("RGBA")
    alpha = image.getchannel("A")
    histogram = alpha.histogram()
    if not any(histogram[OPAQUE_FROM:255]):
        return None
    old_sha = hashlib.sha256(data).hexdigest()
    if check:
        return (old_sha, "")
    image.putalpha(alpha.point(LUT))
    image.save(path, format="PNG", optimize=False)
    return (old_sha, hashlib.sha256(path.read_bytes()).hexdigest())


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    assets = Path(__file__).resolve().parents[1] / "assets"
    skip_file = Path(__file__).with_name("fix_actor_alpha_skip.txt")
    skip = {
        line.strip()
        for line in skip_file.read_text(encoding="utf-8").splitlines()
        if line.strip() and not line.startswith("#")
    }
    changed: dict[str, str] = {}
    sizes_by_sha: dict[str, int] = {}
    files = 0
    for root in ROOTS:
        for path in sorted((assets / root).rglob("*.png")):
            if path.relative_to(assets).as_posix() in skip:
                continue
            files += 1
            result = fix_png(path, args.check)
            if result:
                changed[result[0]] = result[1]
                if not args.check:
                    sizes_by_sha[result[1]] = path.stat().st_size
    print(f"scanned {files} PNGs; {'would change' if args.check else 'changed'} {len(changed)}")
    if args.check or not changed:
        return 0
    sizes = {sha: size for sha, size in sizes_by_sha.items()}
    pins = 0
    for manifest_path in sorted(assets.rglob("*.json")):
        text = manifest_path.read_text(encoding="utf-8")
        if not any(old in text for old in changed):
            continue
        manifest = json.loads(text)
        replaced = 0

        def walk(node):
            nonlocal replaced
            if isinstance(node, dict):
                for key in ("sha256", "sheet_sha256"):
                    value = node.get(key)
                    if isinstance(value, str) and value in changed:
                        node[key] = changed[value]
                        if key == "sha256" and isinstance(node.get("bytes"), int):
                            node["bytes"] = sizes[changed[value]]
                        replaced += 1
                for value in node.values():
                    walk(value)
            elif isinstance(node, list):
                for item in node:
                    walk(item)

        walk(manifest)
        if replaced:
            indent = 2 if text.lstrip().startswith("{\n") else None
            manifest_path.write_text(
                json.dumps(manifest, ensure_ascii=False, indent=indent) + ("\n" if text.endswith("\n") else ""),
                encoding="utf-8",
            )
            pins += replaced
    print(f"updated {pins} hash pins in asset manifests")
    return 0


if __name__ == "__main__":
    sys.exit(main())
