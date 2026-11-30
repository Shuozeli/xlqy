#!/usr/bin/env python3
"""Export the original 武士 大招 (warrior ultimate) sheets into assets/player.

In the selected client (`blade2/src/KmSpc.cpp:335-338`, `KmNpc.cpp:398-401`,
`KmNpc.cpp:1927-1969`), a warrior (`m_Profession == 0`) casting a skill whose
level section declares `大招 = 1..7` calls `KmNpc::GreatAction()`, which loads:

    \\Hero\\大招\\武士\\<男|女>\\<cloth:03d>\\<action:03d>.img

as `m_Image[0]` and clears `m_Image[1..]` (the baked sprite already includes
the character, weapon, and slash VFX; no separate weapon or shadow layer).
The action table `/char/主角/动作/武士/动作.ini` marks sections `[1]..[7]` with
`大招=1`, and `KmNpc::OnMagic` plays the frames with `法术`'s interval (`0`,
i.e. `80 ms/frame`).

Sheets use the player "packed cells" layout of `tools/restore_original_art.py`
and the same lossy-but-alpha-exact compression (`tools/original_art.py`).

    python3 tools/player_ultimate_source.py --source-root <original-game-dir> [--check]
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
}
ULTIMATE_IDS = range(1, 8)
EQUIPMENT_IDS = range(1, 12)
SOURCE_PREFIX = "originalxlqy2/extracted_big"
TICK_MS = 40
INTERVAL_TICKS = 0


def sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def action_key(action_id: int) -> str:
    return f"ultimate-{action_id:02}"


def read(resolver: Resolver, virtual: str) -> tuple[bytes, str]:
    body, origin = resolver.resolve(virtual)
    if body is None:
        raise ValueError(f"{virtual}: {origin}")
    return body, Path(origin).stem.lower()


def verify_action_ini(resolver: Resolver) -> None:
    raw, _ = read(resolver, "/char/主角/动作/武士/动作.ini")
    sections: dict[str, dict[str, str]] = {}
    current = None
    for line in raw.decode("utf-8", errors="replace").replace("\r\n", "\n").split("\n"):
        line = line.strip()
        if line.startswith("[") and line.endswith("]"):
            current = sections.setdefault(line[1:-1], {})
        elif current is not None and "=" in line:
            key, value = line.split("=", 1)
            current[key.strip()] = value.strip()
    for action_id in ULTIMATE_IDS:
        section = sections.get(str(action_id), {})
        # Original char.big stores 动作.ini with UTF-8 bytes re-encoded via GBK ("大招" -> "澶ф嫑").
        if section.get("大招") != "1" and section.get("澶ф嫑") != "1":
            raise ValueError(f"武士/动作.ini missing 大招=1 for [{action_id}]: {section}")


def layer_source(virtual_path: str, archive: str) -> str:
    parts = [part for part in virtual_path.strip("/").split("/") if part]
    return "/".join([SOURCE_PREFIX, archive, parts[0].lower(), *parts[1:]])


def build_layer(resolver: Resolver, variant: str, equipment: int, action_id: int):
    profession, sex = VARIANTS[variant]
    virtual = f"/hero/大招/{profession}/{sex}/{equipment:03}/{action_id:03}.img"
    body, archive = read(resolver, virtual)
    img = Img(body)
    if img.frames % 8 or (img.width, img.height) != (320, 240):
        raise ValueError(f"unexpected source geometry for {virtual}")
    per = img.frames // 8
    sheet, meta = packed_sheet(img, per)
    filename = f"ultimate-{action_id:02}-clothes-{equipment:03}.png"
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
        "source": layer_source(virtual, archive),
        "source_bytes": len(body),
        "source_sha256": sha256(body),
        "source_frame_count": img.frames,
        "ignored_tail_frames": 0,
        "frames": meta["frames"],
    }
    return descriptor, sheet, ROOT / "assets/player" / variant / filename


def derive(resolver: Resolver, variant: str, action_id: int):
    equipment: dict[str, object] = {}
    sheets = []
    for index in EQUIPMENT_IDS:
        descriptor, sheet, path = build_layer(resolver, variant, index, action_id)
        equipment[str(index)] = descriptor
        sheets.append((descriptor, sheet, path))
    per = equipment["1"]["frames_per_direction"]
    if any(d["frames_per_direction"] != per for d in equipment.values()):
        raise ValueError(f"{variant}/{action_key(action_id)}: clothes disagree on frames/dir")
    frame_count = per * 8
    entry = {
        "source_action_id": action_id,
        "source_behavior": "warrior-great-action",
        "frame_count": frame_count,
        "frames_per_direction": per,
        "interval": INTERVAL_TICKS,
        "frame_ms": (INTERVAL_TICKS + 2) * TICK_MS,
        "layer_orders": [["clothes"] for _ in range(frame_count)],
        "layers": {"clothes": equipment["1"]},
        "equipment_layers": {"clothes": equipment},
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
    verify_action_ini(resolver)
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    for variant in VARIANTS:
        actions = manifest["variants"][variant]["actions"]
        for action_id in ULTIMATE_IDS:
            key = action_key(action_id)
            entry, sheets = derive(resolver, variant, action_id)
            current = actions.get(key)
            if check:
                if current is None or without_digests(current) != without_digests(entry):
                    raise ValueError(f"player manifest drift: {variant}/{key}")
                for descriptor in current["equipment_layers"]["clothes"].values():
                    expected = next(s for d, s, _ in sheets if d["sheet"] == descriptor["sheet"])
                    verify_sheet(
                        descriptor,
                        expected,
                        ROOT / "assets" / descriptor["sheet"][len("/static/"):],
                    )
                continue
            for descriptor, sheet, path in sheets:
                path.parent.mkdir(parents=True, exist_ok=True)
                compress(sheet, path)
                descriptor["sheet_sha256"] = sha256(path.read_bytes())
                verify_sheet(descriptor, sheet, path)
            actions[key] = entry
            print(
                f"{variant}/{key}: frames/dir={entry['frames_per_direction']} "
                f"frame_ms={entry['frame_ms']} sheets={len(sheets)}",
                flush=True,
            )
    if not check:
        MANIFEST.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--source-root", type=Path, required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    rebuild(args.source_root, args.check)
    print(
        "player ultimate source assets verified"
        if args.check
        else "player ultimate source assets rebuilt"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
