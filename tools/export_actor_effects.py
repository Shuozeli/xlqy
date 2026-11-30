#!/usr/bin/env python3
"""Export source KmEffect actor effects missing from assets/skills/manifest.json.

The selected skill exporter (xlqy3/tools/export_skill_effects.py) admits only
the task-VM AddEffect union plus 效果/升级; effects the server sends from code
(the login 效果/出生/001-004 of GameServer GameMain.cpp 6957-6960) and their
`附加` attachments (KmEffect::Activate adds `Init.附加` to the owner on SEND)
were never exported. This tool exports them with the same conventions:

- every TXT, .Img and .wav is resolved BY NAME through the archives listed in
  xlqy2.ini, patch archives first (tools/original_art.py Resolver);
- frames are the full .Img canvas decoded with the engine alpha rule
  (original_art.Img) and written with the 2026-11-15 lossy compression
  (original_art.compress); the manifest pins the written sha256/bytes;
- file names, source paths and entry fields match export_actor_effect:
  `<sha256("image:<source_path>")[:16]>_fNNN.png`, sounds
  `<sha256("sound:<source_path>")[:16]>.wav`, `follow` defaults to 1,
  `持续` to 1, an absent 时间.飞行 to 1 and frame_ms = (interval + 2) * 40.

    uv run --with pillow --with numpy python tools/export_actor_effects.py \\
        --source ~/projects/xlqy/仙侣奇缘2 [--apply] 效果/出生/001 ...

Without --apply it reports what would be exported. An attachment named by
`附加` is exported too and recorded as `attached_effect_id`.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import sys
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
ASSETS = REPO / "assets"
MANIFEST = ASSETS / "skills" / "manifest.json"
sys.path.insert(0, str(TOOLS))

from item_icon_source import normalize_virtual_path  # noqa: E402
from original_art import Img, Resolver, compress, ini_sections  # noqa: E402

ACTIVATION_MS = 40
# Archives that can hold skill TXT, effect images and effect sounds.
ARCHIVES = {"2012", "skill", "sound", "sound2", "magic1", "magic2", "magic3", "magic4", "magic5"}
# Login spawn effects (GmRandom(1, 4)), sent by server code, not the task VM.
DEFAULT_IDS = tuple(f"效果/出生/{index:03d}" for index in range(1, 5))
STATES = (("cast", "发出"), ("fly", "飞行"), ("explode", "爆炸"))


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def safe_id(value: str) -> str:
    return digest(value.encode("utf-8"))[:16]


def skill_id_from_virtual_path(value: str) -> str:
    normalized = value.strip().replace("/", "\\").lstrip("\\")
    if normalized.casefold().startswith("skill\\"):
        normalized = normalized[6:]
    if normalized.casefold().endswith(".txt"):
        normalized = normalized[:-4]
    return normalized.replace("\\", "/")


class Source:
    def __init__(self, root: Path):
        self.resolver = Resolver(root, only=ARCHIVES)

    def read(self, virtual: str) -> tuple[bytes, str] | None:
        """(body, repository source path) of the winning archive entry."""
        body, archive = self.resolver.resolve(virtual)
        if body is None:
            return None
        entry = self.resolver.archives[archive].by_path[normalize_virtual_path(virtual)]
        inner = entry.raw_path.decode("utf-8").replace("\\", "/").lstrip("/")
        return body, f"originalxlqy2/extracted_big/{Path(archive).stem}/{inner}"


def text(body: bytes) -> str:
    try:
        return body.decode("utf-8")
    except UnicodeDecodeError:
        return body.decode("gb18030")


def first(sections, name: str) -> dict[str, str]:
    values: dict[str, str] = {}
    for key, value in sections.get(name, []):
        values.setdefault(key, value)
    return values


def integer(section: dict[str, str], key: str, default: int, blank: int | None = None) -> int:
    if key not in section:
        return default
    value = section[key].strip()
    if not value:
        return default if blank is None else blank
    return int(value)


def export_frames(img_body: bytes, source_path: str, apply: bool) -> dict:
    img = Img(img_body)
    asset_id = safe_id(f"image:{source_path}")
    frames = []
    for index in range(img.frames):
        name = f"{asset_id}_f{index:03d}.png"
        out = ASSETS / "skills" / name
        if apply:
            compress(img.decode_frame(index), out)
        data = out.read_bytes() if out.exists() else b""
        frames.append({"index": index, "url": f"/static/skills/{name}", "sha256": digest(data), "bytes": len(data)})
    return {
        "source_path": source_path,
        "source_sha256": digest(img_body),
        "width": img.width,
        "height": img.height,
        "center_x": img.center_x,
        "center_y": img.center_y,
        "quad_offsets": [list(vertex) for vertex in img.quad_offsets],
        "frame_count": img.frames,
        "frames": frames,
    }


def export_sound(source: Source, virtual: str, apply: bool) -> dict | None:
    hit = source.read(virtual)
    if hit is None:
        return None
    body, source_path = hit
    name = f"{safe_id(f'sound:{source_path}')}.wav"
    out = ASSETS / "skills" / name
    if apply and (not out.exists() or out.read_bytes() != body):
        out.write_bytes(body)
    return {"status": "resolved", "source_path": source_path, "source_sha256": digest(body),
            "url": f"/static/skills/{name}", "sha256": digest(body), "bytes": len(body)}


def export_effect(source: Source, effect_id: str, template: dict, apply: bool) -> tuple[dict, str | None]:
    virtual = "\\Skill\\" + effect_id.replace("/", "\\") + ".txt"
    hit = source.read(virtual)
    if hit is None:
        raise SystemExit(f"{effect_id}: {virtual} is not in the original package")
    body, skill_path = hit
    sections = ini_sections(text(body))
    init, timing = first(sections, "Init"), first(sections, "时间")
    images, sounds_section = first(sections, "图像"), first(sections, "声音")
    effect = copy.deepcopy(template)
    move_code = integer(init, "运动", 0)
    interval = integer(timing, "飞行", 1, blank=0)
    effect.update(
        id=effect_id,
        name=init.get("名称", ""),
        profession=effect_id.split("/")[0],
        school=effect_id.split("/")[1],
        move_code=move_code,
        direction=integer(init, "方向", 1),
        position=integer(init, "位置", 0),
        state_frame_ms={stage: (integer(timing, key, 1, blank=0) + 2) * ACTIVATION_MS for stage, key in STATES},
        images={}, missing_images={}, sounds={}, missing_sounds={},
        source_skill_path=skill_path, source_skill_sha256=digest(body),
    )
    for stage, key in STATES:
        image_virtual = images.get(key, "")
        image_hit = source.read(image_virtual) if image_virtual else None
        if image_hit is None:
            effect["missing_images"][stage] = {"virtual_path": image_virtual,
                                               "status": "source-missing" if image_virtual else "no-source-asset"}
        else:
            frames = export_frames(image_hit[0], image_hit[1], apply)
            stage_interval = interval if stage == "fly" else integer(timing, key, 1, blank=0)
            directions = effect["direction"] if frames["frame_count"] % max(1, effect["direction"]) == 0 else 1
            effect["images"][stage] = {
                **frames, "stage": stage, "status": "resolved", "virtual_path": image_virtual,
                "directions": max(1, directions), "frames_per_direction": frames["frame_count"] // max(1, directions),
                "source_interval": stage_interval, "frame_ms": (stage_interval + 2) * ACTIVATION_MS,
            }
        sound_virtual = sounds_section.get(key, "")
        sound = export_sound(source, sound_virtual, apply) if sound_virtual else None
        if sound is None:
            effect["missing_sounds"][stage] = {"virtual_path": sound_virtual,
                                               "status": "source-missing" if sound_virtual else "no-source-asset"}
        else:
            effect["sounds"][stage] = {**sound, "stage": stage, "virtual_path": sound_virtual}
    attached = init.get("附加", "").strip()
    attached_id = skill_id_from_virtual_path(attached) if attached else None
    effect.update(
        actor_effect=True,
        actor_effect_supported=move_code in (0, 1) and "fly" in effect["images"],
        follow=integer(init, "跟随", 1),
        duration_seconds=integer(init, "持续", 1),
        actor_interval=interval,
        source_actor_effect_path=skill_path,
        source_actor_effect_sha256=digest(body),
    )
    if attached_id:
        effect["attached_effect_id"] = attached_id
    return effect, attached_id


def update_coverage(manifest: dict) -> None:
    coverage = manifest["coverage"]
    effects = manifest["actor_effects"]
    coverage["actor_effect_count"] = len(effects)
    coverage["drawable_actor_effect_count"] = sum(bool(e.get("actor_effect_supported")) for e in effects)
    images, frames, sounds = set(), set(), set()
    for key in ("skills", "observed_skills", "actor_effects", "map_effects"):
        for entry in manifest[key]:
            for image in entry.get("images", {}).values():
                images.add(image["source_path"])
                frames.update(frame["url"] for frame in image["frames"])
            sounds.update(sound["source_path"] for sound in entry.get("sounds", {}).values())
    coverage["unique_effect_image_count"] = len(images)
    coverage["unique_effect_frame_count"] = len(frames)
    coverage["unique_sound_count"] = len(sounds)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--source", type=Path, required=True)
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("ids", nargs="*", default=list(DEFAULT_IDS))
    args = ap.parse_args(argv)
    raw = MANIFEST.read_text(encoding="utf-8")
    manifest = json.loads(raw)
    template = next(e for e in manifest["actor_effects"] if e["id"] == "效果/升级/001")
    source = Source(args.source)
    queue, done = list(args.ids), {}
    while queue:
        effect_id = queue.pop(0)
        if effect_id in done:
            continue
        done[effect_id], attached = export_effect(source, effect_id, template, args.apply)
        if attached:
            queue.append(attached)
    for effect_id, effect in done.items():
        fly = effect["images"].get("fly", {})
        print(f"{effect_id}: fly {fly.get('frame_count', 0)} frames {fly.get('width')}x{fly.get('height')}"
              f" sounds={sorted(effect['sounds'])} attached={effect.get('attached_effect_id')}")
    if not args.apply:
        return 0
    effects = [e for e in manifest["actor_effects"] if e["id"] not in done] + list(done.values())
    manifest["actor_effects"] = sorted(effects, key=lambda e: e["id"].casefold())
    update_coverage(manifest)
    MANIFEST.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + ("\n" if raw.endswith("\n") else ""),
                        encoding="utf-8")
    print(f"wrote {len(done)} actor effects into {MANIFEST.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
