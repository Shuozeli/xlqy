#!/usr/bin/env python3
"""Add source `[衣服] 死亡=` sheets and `尸体` flags to the extracted NPC manifest.

Source: blade2 KmNpc::Load reads `尸体` (default 1) and the `死亡` clothes
image. KmGame::RecvNpcDie (GameMain.cpp:1503-1523) fades a `尸体=0` actor out
while DoDie holds the last `死亡` frame (KmNpc::OnDie). ACT_ITEM treasure chests
use this for their opened-lid image (`\\Image\\资源\\宝箱\\NNN_2.Img`).

The tool is idempotent. It only adds `corpse_persists: false` to visuals whose
CHR declares `尸体=0`, and a `actions.死亡` sheet when that CHR's death image
differs from its idle image. Sheets are written as the decoded full source
canvas, exactly like the existing idle sheets.

Usage:
    uv run --with pillow tools/npc_death_action_source.py \
        --source /path/to/仙侣奇缘2 --assets assets
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from item_icon_source import normalize_virtual_path, read_big_archive  # noqa: E402
import img_decode  # noqa: E402  (../img_decode.py, the shared .Img decoder)


def ini_value(text: str, section: str, key: str) -> str:
    current = ""
    for raw in text.splitlines():
        line = raw.strip()
        if line.startswith("[") and line.endswith("]"):
            current = line[1:-1]
        elif current == section and line.startswith(key + "="):
            return line[len(key) + 1 :].strip()
    return ""


def load_entries(source: Path, pattern: str) -> dict:
    """Overlay archives low to high (`char.big` then `char2.big`)."""
    entries = {}
    for path in sorted(source.glob(pattern)):
        entries.update(read_big_archive(path).by_path)
    return entries


def decode_sheet(raw: bytes):
    with tempfile.TemporaryDirectory() as scratch:
        path = Path(scratch) / "source.Img"
        path.write_bytes(raw)
        image = img_decode.ImgFile(path)
        if image.frames != 1:
            raise ValueError("death sheets are only extracted for single-frame source images")
        _, _, _, offset_y = image.frame_geometry(0)
        return image, image.decode_frame(0), offset_y


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--assets", type=Path, required=True)
    args = parser.parse_args()
    chrs = load_entries(args.source, "char*.big")
    images = load_entries(args.source, "image*.big")
    manifest_path = args.assets / "npcs/manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    changed = 0
    for visual in manifest["visuals"].values():
        entry = chrs.get(normalize_virtual_path(visual["chr_file"]))
        if entry is None:
            continue
        raw_chr = entry.read_bytes()
        try:
            text = raw_chr.decode("utf-8")
        except UnicodeDecodeError:
            text = raw_chr.decode("gbk")
        if ini_value(text, "Init", "尸体") != "0":
            continue
        visual["corpse_persists"] = False
        death_ref = ini_value(text, "衣服", "死亡")
        idle_ref = ini_value(text, "衣服", "站立")
        if not death_ref or death_ref.casefold() == idle_ref.casefold():
            continue
        source = images.get(normalize_virtual_path(death_ref))
        if source is None:
            # Multi-direction actor deaths live in npc*.big and belong to the
            # actor atlas pipeline; this tool only extracts static objects.
            print(f"skip {visual['character_name']}: {death_ref} is not a static image")
            continue
        raw = source.read_bytes()
        image, frame, offset_y = decode_sheet(raw)
        sheet_id = hashlib.sha256(raw).hexdigest()[:16]
        frame.save(args.assets / f"npcs/sheets/{sheet_id}.png")
        visual.setdefault("actions", {})["死亡"] = {
            "sheet": f"/static/npcs/sheets/{sheet_id}.png",
            "frame_width": image.width,
            "frame_height": image.height,
            "frame_count": 1,
            "directions": 1,
            "frames_per_direction": 1,
            "frame_ms": visual.get("frame_ms", 160),
            "center_x": image.center_x,
            "center_y": image.center_y,
            "first_frame_offset_y_by_direction": [offset_y],
            "quad_offsets": [list(pair) for pair in image.quad_offsets],
            "image_ref": death_ref,
            "source_digest": hashlib.sha256(raw).hexdigest(),
        }
        changed += 1
    manifest_path.write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(f"death actions: {changed}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
