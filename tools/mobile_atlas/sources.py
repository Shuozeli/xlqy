"""Source frames of the original art, read from the existing sprite meta.

Every source frame becomes a `Cell`: a rectangle on a source image plus the
offset of that rectangle's top-left corner from the sprite's anchor, in
source (= world) pixels. Trimming then only has to add the opaque box's
position inside the rectangle.

Layouts in the package (no new conventions):

* enemy / NPC / pet / summon sheets (`data/sprites/actor_sprites.json`):
  `frames` columns x `dirs` rows of `fw` x `fh` cells; the anchor is
  `(cx, cy)` inside each cell.
* player layers (`assets/player/manifest.json`, "packed cells"): cell
  `(frame * cell_width, direction * cell_height)` holds a `w` x `h` image
  that sits at `(left, top)` on a 320x240 canvas anchored at
  `(center_x, center_y)`; `frames[i] = [w, h, left, top]`.
* mounts and riders (`data/items/mounts.json`): full-canvas cells like the
  actor sheets, anchored at `(center_x, center_y)`; riders are composited
  with the mount by `layer_orders` (`"210"` = paint layer 2, then 1, then 0).
* skill FX (`assets/skills/manifest.json`): one file per frame on the full
  image canvas, anchored at `(center_x, center_y)`.
* map scene/ground objects and tiles (typed map frames): one file per frame,
  drawn with its top-left corner at the object's `(x1, y1)`.
"""
from __future__ import annotations

import json
import re
from dataclasses import dataclass, field
from pathlib import Path

import map_resource

KIND = {
    "enemies": 0, "npcs": 1, "pets": 2, "summons": 3, "player": 4, "mount": 5, "rider": 6,
    "fx": 7, "scene": 8, "ground": 9, "tile": 10,
}


@dataclass
class Cell:
    image: str  # assets-relative path
    x: int
    y: int
    w: int
    h: int
    ox: int  # source px from the anchor to the rectangle's top-left
    oy: int


@dataclass
class Action:
    name: str
    directions: int
    frames_per_direction: int
    frame_ms: int
    cells: list[Cell | None]
    first_frame_offset_y: list[int] = field(default_factory=list)
    source: str = ""


@dataclass
class Sprite:
    key: str
    kind: str  # a KIND key
    actions: list[Action]


@dataclass
class Composite:
    key: str
    layers: list[str]
    directions: int
    frames_per_direction: int
    orders: list[list[int]]  # per frame, layer ids in paint order


def _static(path: str) -> str:
    return path.removeprefix("/static/").lstrip("/")


def _grid_action(name: str, image: str, fw: int, fh: int, dirs: int, frames: int,
                 cx: int, cy: int, frame_ms: int, ffo: list[int] | None = None) -> Action:
    cells = [Cell(image, f * fw, d * fh, fw, fh, -cx, -cy) for d in range(dirs) for f in range(frames)]
    return Action(name, dirs, frames, frame_ms, cells, list(ffo or []), image)


def actor_sprites(data: Path, category: str) -> list[Sprite]:
    """Enemies, NPCs or pets/summons, one sprite per base sheet id."""
    table = json.loads((data / "sprites" / "actor_sprites.json").read_text(encoding="utf-8"))
    section = {"enemies": "enemies", "npcs": "npcs"}.get(category, "supplemental")
    seen: dict[str, Sprite] = {}
    for entry in table[section].values():
        cat = entry["category"]
        if cat != category:
            continue
        key = f"{cat}/{entry['id']}"
        if key in seen:
            continue
        actions = entry.get("actions") or [dict(entry, name="站立")]
        out = []
        for a in sorted(actions, key=lambda a: a["name"]):
            image = f"{a['category']}/sheets/{a['id']}.png"
            out.append(_grid_action(a["name"], image, int(a["fw"]), int(a["fh"]), a["dirs"], a["frames"],
                                    int(a["cx"]), int(a["cy"]), a["frame_ms"],
                                    a.get("first_frame_offset_y_by_direction")))
        seen[key] = Sprite(key, cat, out)
    return list(seen.values())


def actor_sprite(data: Path, category: str, name: str) -> Sprite:
    """One enemy/NPC by its source name or chr key (actor_sprites.json)."""
    table = json.loads((data / "sprites" / "actor_sprites.json").read_text(encoding="utf-8"))
    section = {"enemies": "enemies", "npcs": "npcs"}.get(category, "supplemental")
    entry = table[section].get(name)
    if entry is None:
        raise KeyError(f"{category} {name!r} is not in actor_sprites.json")
    wanted = f"{entry['category']}/{entry['id']}"
    for sprite in actor_sprites(data, category):
        if sprite.key == wanted:
            return sprite
    raise KeyError(wanted)


def _packed_action(name: str, layer: dict, dirs: int, fpd: int, frame_ms: int, ffo: list[int]) -> Action:
    image = _static(layer["sheet"])
    cw, ch = layer["cell_width"], layer["cell_height"]
    cx, cy = layer["center_x"], layer["center_y"]
    cells: list[Cell | None] = []
    for i in range(dirs * fpd):
        d, f = divmod(i, fpd)
        frame = layer["frames"][i] if i < len(layer["frames"]) else None
        if not frame or frame[0] <= 0 or frame[1] <= 0:
            cells.append(None)
            continue
        w, h, left, top = frame
        cells.append(Cell(image, f * cw, d * ch, w, h, left - cx, top - cy))
    return Action(name, dirs, fpd, frame_ms, cells, ffo, image)


def player_variant(assets: Path, data: Path, variant: str, equipment: str = "1") -> tuple[list[Sprite], list[Composite]]:
    """One player variant's layers for every action (equipment id `equipment`, plus shadows)."""
    manifest = json.loads((assets / "player" / "manifest.json").read_text(encoding="utf-8"))
    offsets = json.loads((data / "sprites" / "player_action_offsets.json").read_text(encoding="utf-8"))
    ffo_by_action = {e["action"]: e["offsets"] for e in offsets["entries"]
                     if e["variant"] == variant and str(e["cloth"]) == equipment}
    actions = manifest["variants"][variant]["actions"]
    layers: dict[str, list[Action]] = {}
    composites = []
    for name, a in actions.items():
        fpd = a["frames_per_direction"]
        dirs = a["frame_count"] // fpd
        chosen: dict[str, dict] = {}
        for kind, layer in a["layers"].items():
            chosen[kind] = layer
        for kind, by_id in a.get("equipment_layers", {}).items():
            if kind in ("clothes", "weapon") and equipment in by_id:
                chosen[kind] = by_id[equipment]
        names = []
        for kind, layer in chosen.items():
            lkey = f"player/{variant}/{kind}" + ("" if kind == "shadow" else f"-{int(equipment):03d}")
            layers.setdefault(lkey, []).append(
                _packed_action(name, layer, dirs, fpd, a["frame_ms"], ffo_by_action.get(name, [])))
            names.append((kind, lkey))
        ids = {kind: i for i, (kind, _) in enumerate(names)}
        orders = []
        for i in range(dirs * fpd):
            # Declared paint order per frame (shadow, clothes, weapon), as the PC renderer plans it.
            order = a["layer_orders"][i] if i < len(a.get("layer_orders", [])) else [k for k, _ in names]
            orders.append([ids[k] for k in order if k in ids])
        composites.append(Composite(f"player/{variant}/{name}", [k for _, k in names], dirs, fpd, orders))
    sprites = [Sprite(k, "player", sorted(v, key=lambda x: x.name)) for k, v in layers.items()]
    return sprites, composites


def mount_with_rider(data: Path, mount_key: str, rider_key: str, equipment: str = "1") -> tuple[list[Sprite], list[Composite]]:
    """A mount (e.g. "武士/001") with a rider (e.g. "武士/男"): mount body + rider layers."""
    decl = json.loads((data / "items" / "mounts.json").read_text(encoding="utf-8"))
    mount = decl["visuals"][mount_key]
    rider = decl["rider_visuals"][rider_key]
    slug_m = mount_key.replace("/", "-")
    slug_r = rider_key.replace("/", "-")
    body = []
    rider_layers: dict[str, list[Action]] = {}
    composites = []
    for name in ("骑站", "骑行"):
        m = mount["actions"][name]
        fpd = m["frames_per_direction"]
        body.append(_grid_action(name, _static(m["sheet"]), m["frame_width"], m["frame_height"], m["directions"],
                                 fpd, m["center_x"], m["center_y"], 160 if name == "骑站" else 80))
        r = rider["actions"][name]
        keys = []
        for kind in ("clothes", "weapon"):
            layer = r.get("equipment_layers", {}).get(kind, {}).get(equipment) or r[kind]
            lkey = f"rider/{slug_r}/{kind}-{int(equipment):03d}"
            rider_layers.setdefault(lkey, []).append(_grid_action(
                name, _static(layer["sheet"]), layer["frame_width"], layer["frame_height"], layer["directions"],
                layer["frames_per_direction"], layer["center_x"], layer["center_y"], 160 if name == "骑站" else 80,
                layer.get("first_frame_offset_y_by_direction")))
            keys.append(lkey)
        layer_keys = [keys[0], keys[1], f"mount/{slug_m}"]  # ids 0 clothes, 1 weapon, 2 mount
        orders = [[int(c) for c in s] for s in decl["layer_orders"][f"{rider_key}/{name}"]]
        composites.append(Composite(f"mount/{slug_m}-{rider_key.split('/')[1]}/{name}", layer_keys,
                                    m["directions"], fpd, orders))
    sprites = [Sprite(f"mount/{slug_m}", "mount", body)]
    sprites += [Sprite(k, "rider", v) for k, v in rider_layers.items()]
    return sprites, composites


def all_mounts(data: Path) -> tuple[list[Sprite], list[Composite]]:
    decl = json.loads((data / "items" / "mounts.json").read_text(encoding="utf-8"))
    sprites: dict[str, Sprite] = {}
    composites = []
    for mkey in decl["visuals"]:
        prof = mkey.split("/")[0]
        for rkey in decl["rider_visuals"]:
            if not rkey.startswith(prof + "/"):
                continue
            for equipment in [str(i) for i in range(1, 12)]:
                try:
                    s, c = mount_with_rider(data, mkey, rkey, equipment)
                except (KeyError, TypeError):
                    continue
                for sp in s:
                    sprites.setdefault(sp.key, sp)
                composites += c
    return list(sprites.values()), composites


def all_players(assets: Path, data: Path) -> tuple[list[Sprite], list[Composite]]:
    manifest = json.loads((assets / "player" / "manifest.json").read_text(encoding="utf-8"))
    sprites: dict[str, Sprite] = {}
    composites = []
    for variant in manifest["variants"]:
        for equipment in [str(i) for i in range(1, 12)]:
            s, c = player_variant(assets, data, variant, equipment)
            for sp in s:
                sprites.setdefault(sp.key, sp)
            composites += c
        # Weapon glows (武器特效) of every class.
        for name, a in manifest["variants"][variant]["actions"].items():
            fpd = a["frames_per_direction"]
            for cls, layer in a.get("equipment_layers", {}).get("weapon_effect", {}).items():
                key = f"player/{variant}/weapon_effect-{int(cls):03d}"
                sp = sprites.setdefault(key, Sprite(key, "player", []))
                sp.actions.append(_packed_action(name, layer, a["frame_count"] // fpd, fpd, a["frame_ms"], []))
    return list(sprites.values()), composites


def skill_fx(assets: Path) -> list[Sprite]:
    manifest = json.loads((assets / "skills" / "manifest.json").read_text(encoding="utf-8"))
    out: dict[str, Sprite] = {}
    for group in ("skills", "observed_skills", "actor_effects", "map_effects"):
        for skill in manifest.get(group, []):
            actions = []
            for stage, img in sorted((skill.get("images") or {}).items()):
                frames = img.get("frames") or []
                if not frames:
                    continue
                dirs = img.get("directions") or 1
                fpd = img.get("frames_per_direction") or len(frames)
                cells: list[Cell | None] = []
                for i in range(dirs * fpd):
                    f = frames[i] if i < len(frames) else None
                    cells.append(Cell(_static(f["url"]), 0, 0, img["width"], img["height"],
                                      -img["center_x"], -img["center_y"]) if f else None)
                actions.append(Action(stage, dirs, fpd, img.get("frame_ms") or 80, cells, [], img.get("source_path", "")))
            if actions:
                key = f"fx/{skill['id']}"
                out.setdefault(key, Sprite(key, "fx", actions))
    return list(out.values())


_FRAME = re.compile(r"_f(\d{3})\.png$")


def _object_sprite(path: str, frame_count: int, frame_interval: int, kind: str, sizes) -> Sprite | None:
    """A map object's frames; `sizes(path)` returns the image's (w, h) or None when missing."""
    base = _FRAME.sub("", path)
    n = max(1, frame_count)
    cells: list[Cell | None] = []
    for f in range(n):
        frame_path = _FRAME.sub(f"_f{f:03d}.png", path) if _FRAME.search(path) else path
        size = sizes(frame_path)
        cells.append(Cell(frame_path, 0, 0, size[0], size[1], 0, 0) if size else None)
    if not any(cells):
        return None
    # KmObj::NextFrame advances when its post-incremented 40 ms tick exceeds `interval`.
    frame_ms = 40 * (max(0, frame_interval) + 1)
    return Sprite(base, kind, [Action("static", 1, n, frame_ms, cells, [], path)])


def _spatial_order(res: map_resource.MapResource, sprites: list[Sprite], block: int = 2048) -> list[Sprite]:
    """Order a map's sprites by where they are first used (block-row order), so
    the atlas pages hold neighbourhoods and a view needs few of them."""
    first: dict[str, tuple[int, int]] = {}
    for o in res.ground_objects + res.scene_objects:
        key = _FRAME.sub("", map_resource.package_path(o.sprite))
        bx, by = o.x1 // block, o.y1 // block
        rank = (by, bx if by % 2 == 0 else -bx)  # serpentine rows keep neighbours adjacent
        if key not in first or rank < first[key]:
            first[key] = rank
    return sorted(sprites, key=lambda s: first.get(s.key, (1 << 30, 0)))


def map_sprites(assets: Path, res: map_resource.MapResource, sizes, part: str = "all") -> tuple[list[Sprite], dict]:
    """Tiles, ground objects and/or scene objects of one map, keyed by `assets/`-relative path.

    `part`: "ground" (tiles + ground objects, the inputs of the ground chunks),
    "scene" (Y-sorted scene objects) or "all"."""
    sprites: dict[str, Sprite] = {}
    tile_dir = map_resource.package_path(res.tile_base.removeprefix("assets/"))
    for name in (res.tile_names if part in ("all", "ground") else []):
        path = f"{tile_dir}/{name}.png"
        size = sizes(path)
        if size:
            key = path.removesuffix(".png")
            sprites[key] = Sprite(key, "tile", [Action("static", 1, 1, 0, [Cell(path, 0, 0, size[0], size[1], 0, 0)], [], path)])
    stats = {"ground_static": 0, "ground_animated": 0, "scene_static": 0, "scene_animated": 0}
    parts = {"all": ("ground", "scene"), "ground": ("ground",), "scene": ("scene",)}[part]
    for kind, objects in (("ground", res.ground_objects), ("scene", res.scene_objects)):
        if kind not in parts:
            continue
        for o in objects:
            path = map_resource.package_path(o.sprite)
            key = _FRAME.sub("", path)
            stats[f"{kind}_{'animated' if o.frame_count > 1 else 'static'}"] += 1
            if key in sprites:
                continue
            sp = _object_sprite(path, o.frame_count, o.frame_interval, kind, sizes)
            if sp:
                sprites[key] = sp
    tiles = [s for s in sprites.values() if s.kind == "tile"]
    objects = _spatial_order(res, [s for s in sprites.values() if s.kind != "tile"])
    return tiles + objects, stats


def map_npcs(assets: Path, data: Path, res: map_resource.MapResource) -> list[Sprite]:
    """NPC sprites of a map's static `npc_placements`, matched by the visual's
    source character name (assets/npcs/manifest.json). Placements whose chr
    is only resolved by the server are added with `--extra` keys."""
    manifest = json.loads((assets / "npcs" / "manifest.json").read_text(encoding="utf-8"))
    names = set(res.npc_names)
    ids = {_static(v["sheet"]).rsplit("/", 1)[1].removesuffix(".png")
           for v in manifest["visuals"].values() if v.get("character_name") in names}
    return [s for s in actor_sprites(data, "npcs") if s.key.split("/", 1)[1] in ids]


def sprites_by_key(data: Path, keys: list[str]) -> list[Sprite]:
    """Actor sprites by atlas key ("npcs/<id>", "enemies/<id>", "pets/<id>")."""
    out = []
    for category in sorted({k.split("/", 1)[0] for k in keys}):
        out += [s for s in actor_sprites(data, category) if s.key in keys]
    return out
