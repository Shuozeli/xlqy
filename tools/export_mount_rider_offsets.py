#!/usr/bin/env python3
"""Add source first-frame OffsetY to every mounted rider clothes layer.

The original draws a mounted character's name, 帮派[称号], chat and life bar
relative to `m_Image[0]` -- the rider's 衣服 image of the current 骑站/骑行
action -- not relative to the mount or the composite canvas
(blade2/src/KmObj.cpp:168-221 `KmObj::DrawName`, KmMpc.cpp:140-163
`KmMpc::DrawMenpai`):

    Y = m_Y - MapY - 20 - m_Z - Image->GetCenterY() + Frame(m_Dir * m_DirFrm)->OffsetY

`m_Z` is 60 while mounted (blade2/src/KmNpc.cpp:2100). This tool records the
per-direction `OffsetY` of frame `direction * frames_per_direction` of each
rider clothes `.Img` as `first_frame_offset_y_by_direction` (the same key the
actor manifests use, tools/restore_original_art.py CANVAS_KEYS) so the server
can place the overhead labels on the mounted composite.

Usage:
    uv run --with numpy --with pillow python -I tools/export_mount_rider_offsets.py \
        --source /path/to/original-client [--check]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / "tools"))

from original_art import Img, Resolver  # noqa: E402
from restore_original_art import virtual_path  # noqa: E402

MOUNTS = REPO / "data/items/mounts.json"
KEY = "first_frame_offset_y_by_direction"


def offsets(resolver: Resolver, layer: dict, cache: dict) -> list[int]:
    virtual = virtual_path(layer)
    if virtual is None:
        raise SystemExit(f"layer has no source image: {layer['sheet']}")
    if virtual not in cache:
        body, archive = resolver.resolve(virtual)
        if body is None:
            raise SystemExit(f"{virtual}: {archive}")
        if hashlib.sha256(body).hexdigest() != layer["source_sha256"]:
            raise SystemExit(f"{virtual}: source digest drifted")
        img = Img(body)
        directions = layer["directions"]
        per = img.frames // directions
        if per != layer["frames_per_direction"] or img.center_y != layer["center_y"]:
            raise SystemExit(f"{virtual}: frame grid or hotspot drifted")
        cache[virtual] = [img.frame_geometry(d * per)[3] for d in range(directions)]
    return cache[virtual]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args(argv)
    resolver = Resolver(args.source, only={f"hero{i}" for i in range(1, 10)})
    text = MOUNTS.read_text(encoding="utf-8")
    manifest = json.loads(text)
    cache: dict[str, list[int]] = {}
    changed = 0
    for rider in manifest["rider_visuals"].values():
        for action in rider["actions"].values():
            layers = [action["clothes"], *action["equipment_layers"]["clothes"].values()]
            for layer in layers:
                value = offsets(resolver, layer, cache)
                if layer.get(KEY) != value:
                    layer[KEY] = value
                    changed += 1
    if args.check:
        print(f"{changed} rider clothes layers differ")
        return 1 if changed else 0
    if changed:
        MOUNTS.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"updated {changed} rider clothes layers from {len(cache)} source images")
    return 0


if __name__ == "__main__":
    sys.exit(main())
