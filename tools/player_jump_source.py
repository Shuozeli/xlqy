#!/usr/bin/env python3
"""Export the original 跳跃 (jump) player sheets into assets/player.

The selected client loads one character action exactly like 跑步
(blade2/src/KmNpc.cpp UpdateAction): the clothes and weapon layers come from
the equipment visual's `/char/主角/衣服|武器/<职业>/<性别>/<id>.txt` [衣服]/[武器]
row, the frame interval from the clothes file's [时间] row (absent = 0), and
the per-frame layer order from `/char/主角/动作/<职业>/<性别>/<动作>.act`.
The 跑步 manifest entry carries no shadow layer, so neither does 跳跃.

Sheets use the player "packed cells" layout of tools/restore_original_art.py
and the same lossy-but-alpha-exact compression. Before writing anything the
tool re-derives every shipped 跑步 entry with the same code and requires the
result to equal the manifest (all fields except the compressed sheet digest),
so 跳跃 provably follows the 跑步 pipeline.

    uv run --with pillow --with numpy python tools/player_jump_source.py \
        --source-root ~/projects/xlqy/仙侣奇缘2 [--check]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
sys.path.insert(0, str(TOOLS))

from original_art import Img, Resolver, compare, compress  # noqa: E402
from restore_original_art import packed_sheet  # noqa: E402

MANIFEST = ROOT / "assets/player/manifest.json"
VARIANTS = {
    "warrior-male": ("武士", "男"),
    "warrior-female": ("武士", "女"),
    "taoist-male": ("道士", "男"),
    "taoist-female": ("道士", "女"),
    "mage-male": ("法师", "男"),
    "mage-female": ("法师", "女"),
}
FILE_STEMS = {"跑步": "run", "跳跃": "jump"}
LAYER_SECTIONS = {"clothes": ("衣服", "衣服"), "weapon": ("武器", "武器")}
LAYER_INDICES = {"0": "clothes", "1": "weapon"}
EQUIPMENT_IDS = range(1, 12)
SOURCE_PREFIX = "originalxlqy2/extracted_big"
TICK_MS = 40


def sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def ini(raw: bytes) -> dict[str, dict[str, str]]:
    sections: dict[str, dict[str, str]] = {}
    current = None
    for line in raw.decode("utf-8").replace("\r\n", "\n").split("\n"):
        line = line.strip()
        if line.startswith("[") and line.endswith("]"):
            current = sections.setdefault(line[1:-1], {})
        elif current is not None and "=" in line:
            key, value = line.split("=", 1)
            current[key.strip()] = value.strip()
    return sections


def read(resolver: Resolver, virtual: str) -> tuple[bytes, str]:
    body, origin = resolver.resolve(virtual)
    if body is None:
        raise ValueError(f"{virtual}: {origin}")
    return body, Path(origin).stem.lower()


def layer_orders(act: bytes, frames_per_direction: int) -> list[list[str]]:
    table = ini(act)
    orders = []
    for direction in range(8):
        rows = table[str(direction)]
        for frame in range(frames_per_direction):
            digits = rows[str(frame)]
            orders.append([LAYER_INDICES[digit] for digit in digits])
    return orders


def layer_source(image_path: str, archive: str) -> str:
    parts = image_path.lstrip("\\").split("\\")
    return "/".join([SOURCE_PREFIX, archive, parts[0].lower(), *parts[1:]])


def layer(resolver: Resolver, variant: str, kind: str, equipment: int, action: str):
    profession, sex = VARIANTS[variant]
    folder, section = LAYER_SECTIONS[kind]
    txt, _ = read(resolver, f"/char/主角/{folder}/{profession}/{sex}/{equipment:03}.txt")
    image_path = ini(txt)[section][action]
    body, archive = read(resolver, image_path.replace("\\", "/"))
    img = Img(body)
    if img.frames % 8 or (img.width, img.height) != (320, 240):
        raise ValueError(f"unexpected source geometry for {image_path}")
    per = img.frames // 8
    sheet, meta = packed_sheet(img, per)
    suffix = "" if equipment == 1 else f"-{equipment:03}"
    filename = f"{FILE_STEMS[action]}-{kind}{suffix}.png"
    descriptor = {
        "sheet": f"/static/player/{variant}/{filename}",
        "sheet_sha256": None,
        "frames_per_direction": per,
        "sheet_width": meta["sheet_width"],
        "sheet_height": meta["sheet_height"],
        "cell_width": meta["cell_width"],
        "cell_height": meta["cell_height"],
        "canvas_width": meta["canvas_width"],
        "canvas_height": meta["canvas_height"],
        "center_x": meta["center_x"],
        "center_y": meta["center_y"],
        "source": layer_source(image_path, archive),
        "source_bytes": len(body),
        "source_sha256": sha256(body),
        "source_frame_count": img.frames,
        "ignored_tail_frames": 0,
        "frames": meta["frames"],
    }
    return descriptor, sheet, ROOT / "assets/player" / variant / filename


def interval(resolver: Resolver, variant: str, action: str) -> int:
    profession, sex = VARIANTS[variant]
    values = set()
    for equipment in EQUIPMENT_IDS:
        txt, _ = read(resolver, f"/char/主角/衣服/{profession}/{sex}/{equipment:03}.txt")
        values.add(int(ini(txt).get("时间", {}).get(action, "0")))
    if len(values) != 1:
        raise ValueError(f"{variant}/{action}: equipment files disagree on 时间 {values}")
    return values.pop()


def derive(resolver: Resolver, variant: str, action: str):
    profession, sex = VARIANTS[variant]
    act_path = f"/char/主角/动作/{profession}/{sex}/{action}.act"
    act, archive = read(resolver, act_path)
    equipment: dict[str, dict[str, object]] = {kind: {} for kind in LAYER_SECTIONS}
    sheets = []
    for kind in LAYER_SECTIONS:
        for index in EQUIPMENT_IDS:
            descriptor, sheet, path = layer(resolver, variant, kind, index, action)
            equipment[kind][str(index)] = descriptor
            sheets.append((descriptor, sheet, path))
    per = equipment["clothes"]["1"]["frames_per_direction"]
    if any(d["frames_per_direction"] != per for kind in equipment.values() for d in kind.values()):
        raise ValueError(f"{variant}/{action}: layers disagree on frames per direction")
    ticks = interval(resolver, variant, action)
    entry = {
        "frame_count": per * 8,
        "frames_per_direction": per,
        "interval": ticks,
        "frame_ms": (ticks + 2) * TICK_MS,
        "order_source": f"{SOURCE_PREFIX}/{archive}{act_path}",
        "order_source_sha256": sha256(act),
        "layer_orders": layer_orders(act, per),
        "layers": {kind: equipment[kind]["1"] for kind in LAYER_SECTIONS},
        "equipment_layers": equipment,
    }
    return entry, sheets


def without_digests(node):
    if isinstance(node, dict):
        return {k: without_digests(v) for k, v in node.items() if k != "sheet_sha256"}
    if isinstance(node, list):
        return [without_digests(v) for v in node]
    return node


def verify_sheet(descriptor: dict, sheet: np.ndarray, path: Path) -> None:
    if not path.is_file():
        raise ValueError(f"missing sheet {path}")
    if sha256(path.read_bytes()) != descriptor["sheet_sha256"]:
        raise ValueError(f"sheet digest pin drift: {path}")
    result = compare(np.asarray(Image.open(path).convert("RGBA")), sheet)
    if not result["same"] or result["alpha_diff_pixels"]:
        raise ValueError(f"sheet is not the original art: {path}: {result['reason']}")


def rebuild(source_root: Path, check: bool) -> None:
    resolver = Resolver(source_root)
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    for variant in VARIANTS:
        actions = manifest["variants"][variant]["actions"]
        run, _ = derive(resolver, variant, "跑步")
        if without_digests(run) != without_digests(actions["跑步"]):
            raise ValueError(f"{variant}: 跑步 re-derivation disagrees with the manifest")
        jump, sheets = derive(resolver, variant, "跳跃")
        current = actions.get("跳跃")
        if check:
            if current is None or without_digests(current) != without_digests(jump):
                raise ValueError(f"player manifest drift: {variant}/跳跃")
            for kind, layers in current["equipment_layers"].items():
                for index, descriptor in layers.items():
                    expected = next(s for d, s, _ in sheets if d["sheet"] == descriptor["sheet"])
                    verify_sheet(descriptor, expected, ROOT / "assets" / descriptor["sheet"][len("/static/"):])
            continue
        for descriptor, sheet, path in sheets:
            path.parent.mkdir(parents=True, exist_ok=True)
            compress(sheet, path)
            descriptor["sheet_sha256"] = sha256(path.read_bytes())
            verify_sheet(descriptor, sheet, path)
        rebuilt = {}
        for name, value in actions.items():
            if name == "跳跃":
                continue
            rebuilt[name] = value
            if name == "跑步":
                rebuilt["跳跃"] = jump
        manifest["variants"][variant]["actions"] = rebuilt
        print(f"{variant}: 跳跃 interval={jump['interval']} frame_ms={jump['frame_ms']} "
              f"frames/dir={jump['frames_per_direction']} sheets={len(sheets)}", flush=True)
    if not check:
        MANIFEST.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--source-root", type=Path, required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    rebuild(args.source_root, args.check)
    print("player jump source assets verified" if args.check else "player jump source assets rebuilt")
    return 0


if __name__ == "__main__":
    sys.exit(main())
