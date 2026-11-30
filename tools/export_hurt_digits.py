#!/usr/bin/env python3
"""Export the KmHurtEffect digit sets and the 经验 label from the original archives.

`KmHurtEffect::Init` (blade2/src/KmEffect.cpp) loads `\\Face\\数字<Type>.img`
(Type 1 = local damage, 2 = one-point loss, 3 = experience, 4 = other actors)
and, for experience, `\\Face\\经验.img`. `DrawHurt` draws frame `digit` of the
digit image with `KmImgFile::DrawTrans`, which anchors the image centre.

- every .Img is resolved BY NAME through the archives listed in xlqy2.ini,
  patch archives first (tools/original_art.py Resolver: face2 before face);
- frames are the full .Img canvas decoded with the engine alpha rule and
  written with the 2026-11-15 lossy compression (original_art.compress);
- the manifest pins the source sha256 and each written sha256/bytes.

    uv run --with pillow --with numpy python tools/export_hurt_digits.py \\
        --source ~/projects/xlqy/仙侣奇缘2
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
OUT = REPO / "assets" / "ui" / "hurt-numbers"
sys.path.insert(0, str(TOOLS))

from original_art import Img, Resolver, compress  # noqa: E402

ARCHIVES = {"face", "face2"}
IMAGES = (
    ("digits-1", "\\Face\\数字1.img"),
    ("digits-2", "\\Face\\数字2.img"),
    ("digits-3", "\\Face\\数字3.img"),
    ("digits-4", "\\Face\\数字4.img"),
    ("exp-label", "\\Face\\经验.img"),
)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    args = parser.parse_args()
    resolver = Resolver(args.source.expanduser(), only=ARCHIVES)
    OUT.mkdir(parents=True, exist_ok=True)
    images = []
    for image_id, virtual in IMAGES:
        body, archive = resolver.resolve(virtual)
        if body is None:
            raise SystemExit(f"{virtual}: {archive}")
        img = Img(body)
        frames = []
        for index in range(img.frames):
            name = f"{image_id}_f{index:03d}.png"
            compress(img.decode_frame(index), OUT / name)
            data = (OUT / name).read_bytes()
            frames.append({"index": index, "file": name,
                           "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)})
        images.append({
            "id": image_id, "virtual_path": virtual, "archive": archive,
            "source_sha256": hashlib.sha256(body).hexdigest(),
            "width": img.width, "height": img.height,
            "center_x": img.center_x, "center_y": img.center_y,
            "frame_count": img.frames, "frames": frames,
        })
        print(f"{image_id}: {archive} {img.frames} frames {img.width}x{img.height} "
              f"centre=({img.center_x},{img.center_y})")
    manifest = {
        "schema_version": 1,
        "source": "blade2/src/KmEffect.cpp KmHurtEffect::Init/DrawHurt; "
                  "GameClient/Src/GameMain.cpp RecvSpcLife/RecvNpcLife/RecvNpcDie/RecvSpcExp",
        "contract": {
            "rendering": "full original IMG canvas per frame; alpha >= 192 is solid",
            "layout": "frame N of digits-<type> is digit N; 10 px per digit; DrawTrans anchors the canvas centre",
        },
        "images": images,
    }
    (OUT / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n",
                                       encoding="utf-8")


if __name__ == "__main__":
    main()
