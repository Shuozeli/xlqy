#!/usr/bin/env python3
"""Export the original equipment effects (武器特效 / 衣服特效) into the package.

The selected client has exactly two equipment visuals keyed by the item class
`m_Class` (1 法, 2 宝, 3 仙, 4 神; 0 凡 has none), blade2/src/KmNpc.cpp
UpdateEquip/UpdateAction:

- weapon glow `\\hero\\特效\\武器\\<职业>\\<法|宝|仙|神>\\<性别>\\<动作>.Img` for the
  seven actions that exist (站立 跑步 攻01 攻02 法术 骑站 骑行), drawn with the
  body frame index right after the weapon layer (KmObj.cpp:118-140);
- clothes aura `\\hero\\特效\\衣服\\%03d.img` (15 frames, no direction), drawn
  after every body layer with its own loop counter (KmObj.cpp:144-155, 441-457).

Every image is resolved BY NAME through the archives of xlqy2.ini, patch
archives first (tools/original_art.py Resolver), decoded with the engine
alpha rule (DrawAlpha is per-pixel alpha, not additive) and written with the
2026-11-15 lossy compression (original_art.compress). Layouts:

- weapon glow: the player "packed cells" layout (restore_original_art
  packed_sheet), 10 columns x 8 directions, at
  assets/player/<variant>/<stem>-weapon-effect-<class>.png. The five body
  actions are declared in assets/player/manifest.json
  `equipment_layers.weapon_effect.<class>`; 骑站/骑行 in data/items/mounts.json
  `rider_visuals.<职业>/<性别>.actions.<动作>.weapon_effect.<class>`.
- clothes aura: canvas cells, 15 columns x 1 row, at
  assets/player/effects/clothes-<class>.png, declared in the player manifest
  root `cloth_effects.<class>`.

New files are added to assets/asset-registry.json. --check re-derives every
declaration and compares each shipped sheet with a fresh export.

    uv run --with pillow --with numpy python tools/export_equipment_effects.py \\
        --source ~/projects/xlqy/仙侣奇缘2 [--check]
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
REPO = TOOLS.parent
sys.path.insert(0, str(TOOLS))

from original_art import Img, Resolver, actor_sheet, compare  # noqa: E402
from restore_original_art import packed_sheet  # noqa: E402

PLAYER_MANIFEST = REPO / "assets/player/manifest.json"
MOUNT_MANIFEST = REPO / "data/items/mounts.json"
REGISTRY = REPO / "assets/asset-registry.json"
SOURCE_PREFIX = "originalxlqy2/extracted_big"
# Patch archives (xlqy2.ini [Patch]) plus the one main archive holding 特效.
ARCHIVES = {"face2", "item2", "item3", "talk2", "char2", "item4", "map1", "2012", "hero4"}
VARIANTS = {
    "warrior-male": ("武士", "男"),
    "warrior-female": ("武士", "女"),
    "taoist-male": ("道士", "男"),
    "taoist-female": ("道士", "女"),
    "mage-male": ("法师", "男"),
    "mage-female": ("法师", "女"),
}
CLASSES = {1: "法", 2: "宝", 3: "仙", 4: "神"}
BODY_ACTIONS = {"站立": "stand", "跑步": "run", "攻01": "attack-1", "攻02": "attack-2", "法术": "spell"}
RIDE_ACTIONS = {"骑站": "ride-stand", "骑行": "ride-run"}
AURA_FRAMES = 15
BASE62 = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"


def sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def read(resolver: Resolver, virtual: str) -> tuple[bytes, str]:
    body, origin = resolver.resolve(virtual)
    if body is None:
        raise ValueError(f"{virtual}: {origin}")
    return body, Path(origin).stem.lower()


def source_path(virtual: str, archive: str) -> str:
    parts = virtual.lstrip("/").split("/")
    return "/".join([SOURCE_PREFIX, archive, parts[0].lower(), *parts[1:]])


def weapon_layer(resolver: Resolver, variant: str, cls: int, action: str, stem: str, center: tuple[int, int]):
    """(descriptor without sheet_sha256, sheet pixels, output path) of one glow."""
    profession, sex = VARIANTS[variant]
    virtual = f"/hero/特效/武器/{profession}/{CLASSES[cls]}/{sex}/{action}.img"
    body, archive = read(resolver, virtual)
    img = Img(body)
    if (img.width, img.height, img.frames) != (320, 240, 80):
        raise ValueError(f"{virtual}: expected a 320x240 80-frame body-grid image")
    if (img.center_x, img.center_y) != center:
        # The compositor places every layer on one shared canvas centre.
        raise ValueError(f"{virtual}: centre {(img.center_x, img.center_y)} differs from the body {center}")
    sheet, meta = packed_sheet(img, 10)
    filename = f"{stem}-weapon-effect-{cls}.png"
    descriptor = {
        "sheet": f"/static/player/{variant}/{filename}",
        "sheet_sha256": None,
        "frames_per_direction": 10,
        "sheet_width": meta["sheet_width"],
        "sheet_height": meta["sheet_height"],
        "cell_width": meta["cell_width"],
        "cell_height": meta["cell_height"],
        "canvas_width": meta["canvas_width"],
        "canvas_height": meta["canvas_height"],
        "center_x": meta["center_x"],
        "center_y": meta["center_y"],
        "source": source_path(virtual, archive),
        "source_bytes": len(body),
        "source_sha256": sha256(body),
        "source_frame_count": img.frames,
        "ignored_tail_frames": 0,
        "frames": meta["frames"],
    }
    return descriptor, sheet, REPO / "assets/player" / variant / filename


def aura_layer(resolver: Resolver, cls: int):
    virtual = f"/hero/特效/衣服/{cls:03d}.img"
    body, archive = read(resolver, virtual)
    img = Img(body)
    if img.frames != AURA_FRAMES:
        raise ValueError(f"{virtual}: expected {AURA_FRAMES} frames, found {img.frames}")
    sheet = actor_sheet(img, 1)
    filename = f"clothes-{cls:03d}.png"
    descriptor = {
        "sheet": f"/static/player/effects/{filename}",
        "sheet_sha256": None,
        "sheet_width": img.width * AURA_FRAMES,
        "sheet_height": img.height,
        "frame_width": img.width,
        "frame_height": img.height,
        "frame_count": AURA_FRAMES,
        "directions": 1,
        "frames_per_direction": AURA_FRAMES,
        "center_x": img.center_x,
        "center_y": img.center_y,
        "source": source_path(virtual, archive),
        "source_bytes": len(body),
        "source_sha256": sha256(body),
    }
    return descriptor, sheet, REPO / "assets/player/effects" / filename


def registry_id(path: str, taken: set[str]) -> str:
    seed = f"asset:{path}".encode("utf-8")
    while True:
        value = int.from_bytes(hashlib.sha256(seed).digest(), "big")
        ident = ""
        for _ in range(6):
            value, digit = divmod(value, 62)
            ident += BASE62[digit]
        if ident not in taken:
            return ident
        seed += b"+"


def plan(resolver: Resolver, player: dict, mounts: dict):
    """Every (container, key, descriptor, sheet, path) the declarations need."""
    jobs = []
    for variant, (profession, sex) in VARIANTS.items():
        actions = player["variants"][variant]["actions"]
        rider = mounts["rider_visuals"][f"{profession}/{sex}"]["actions"]
        for cls in CLASSES:
            for action, stem in BODY_ACTIONS.items():
                weapon = actions[action]["layers"]["weapon"]
                center = (weapon["center_x"], weapon["center_y"])
                container = actions[action]["equipment_layers"].setdefault("weapon_effect", {})
                jobs.append((container, str(cls), *weapon_layer(resolver, variant, cls, action, stem, center)))
            for action, stem in RIDE_ACTIONS.items():
                weapon = rider[action]["weapon"]
                center = (weapon["center_x"], weapon["center_y"])
                container = rider[action].setdefault("weapon_effect", {})
                jobs.append((container, str(cls), *weapon_layer(resolver, variant, cls, action, stem, center)))
    auras = player.setdefault("cloth_effects", {})
    for cls in CLASSES:
        jobs.append((auras, str(cls), *aura_layer(resolver, cls)))
    return jobs


def write_json(path: Path, value: dict) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--source", type=Path, required=True, help="original client directory with xlqy2.ini")
    parser.add_argument("--check", action="store_true", help="verify the shipped declarations and sheets")
    args = parser.parse_args(argv)

    resolver = Resolver(args.source, only=ARCHIVES)
    player = json.loads(PLAYER_MANIFEST.read_text(encoding="utf-8"))
    mounts = json.loads(MOUNT_MANIFEST.read_text(encoding="utf-8"))
    if args.check:
        expected_player = json.loads(json.dumps(player))
        expected_mounts = json.loads(json.dumps(mounts))
        failures = []
        jobs = plan(resolver, expected_player, expected_mounts)
        for container, key, descriptor, sheet, path in jobs:
            current = container.get(key)
            if not isinstance(current, dict):
                failures.append(f"{descriptor['sheet']}: not declared")
                continue
            digest = sha256(path.read_bytes()) if path.exists() else None
            if current.get("sheet_sha256") != digest:
                failures.append(f"{descriptor['sheet']}: sheet_sha256 pin differs")
            if {k: v for k, v in current.items() if k != "sheet_sha256"} != {
                k: v for k, v in descriptor.items() if k != "sheet_sha256"
            }:
                failures.append(f"{descriptor['sheet']}: declaration differs from the source")
            if path.exists():
                result = compare(np.asarray(Image.open(path).convert("RGBA")), sheet)
                if not result["same"]:
                    failures.append(f"{descriptor['sheet']}: {result['reason']}")
        print(f"checked {len(jobs)} sheets; {len(failures)} failures")
        for failure in failures:
            print(failure)
        return 1 if failures else 0

    from original_art import compress

    registry = json.loads(REGISTRY.read_text(encoding="utf-8"))
    entries = registry["entries"]
    known = set(entries.values())
    jobs = plan(resolver, player, mounts)
    for container, key, descriptor, sheet, path in jobs:
        path.parent.mkdir(parents=True, exist_ok=True)
        compress(sheet, path)
        final = np.asarray(Image.open(path).convert("RGBA"))
        if not compare(final, sheet)["same"]:
            raise RuntimeError(f"{path}: compressed sheet left the original band")
        descriptor["sheet_sha256"] = sha256(path.read_bytes())
        container[key] = descriptor
        relative = descriptor["sheet"].removeprefix("/static/")
        if relative not in known:
            entries[registry_id(relative, set(entries))] = relative
            known.add(relative)
        print(f"wrote {relative} {path.stat().st_size} bytes")
    registry["entries"] = dict(sorted(entries.items()))
    write_json(PLAYER_MANIFEST, player)
    write_json(MOUNT_MANIFEST, mounts)
    REGISTRY.write_text(json.dumps(registry, ensure_ascii=False, separators=(",", ":")) + "\n", encoding="utf-8")
    print(f"exported {len(jobs)} sheets")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
