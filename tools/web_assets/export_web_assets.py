#!/usr/bin/env python3
"""Export the web asset origin: a JSON-free copy of ``assets/`` plus its
typed content index (``assets/content-index.bin``, decoded by
``client/src/platform/package_assets/content_index``).

The export is what a static origin (serve-lib in tests, Cloudflare Pages in
production) serves to the on-demand web/Electron client. JSON declarations
stay behind: the client never fetches them and the origin never serves them.

    export_web_assets.py --assets assets --out <dir> [--copy]          # v1, one URL per file
    export_web_assets.py --assets assets --out <dir> --pack [--report <file>]  # v2, packed
    export_web_assets.py --assets assets --plan                        # print the packing plan

``--pack`` (index v2) groups the files the client uses together into
content-addressed packs (``assets/packs/<blake2b-128>.xpk``, the digest of
the bytes and of the member names) so the origin
stays under the Cloudflare Pages Free limits (20,000 files per deployment,
25 MiB per file; no Range requests, so a pack is always fetched whole):

* actor sheets (enemies/npcs/pets/mounts/summons/player), maps, audio, every
  file of at least 512 KiB, and every audio file stay single, at their own
  path (HTML audio streams them by URL);
* the enlarged copies of actor sheets are single too, except that the
  directions of one motion (``<motion>_0`` ... ``<motion>_7``) share a pack:
  an actor that turns needs them all, and there are thousands;
* map tiles pack per 16 consecutive tile numbers (``tiles/<map>/NNNN_f*``);
* skill effects pack per effect set (``<set>_fNNN`` frames + ``<set>_icon``);
* everything else (scene objects ``img/<area>/<object>``, UI, items) packs
  per directory; any pack over 4 MiB is split into ~2 MiB parts.

Each directory gets a small binary shard (``assets/index/<blake2b-128>.xwis``)
naming, for every file, its size, FNV-1a 64 checksum and either "single" or
(pack, offset). The root index lists the shard of each directory. All names
of packs and shards are content hashes, so they are immutable and an
unchanged pack is never uploaded twice. The export fails when the tree would
exceed the Pages limits. ``--report`` writes a test-only JSON report (pack ->
directory/members) outside the served tree for the E2E traffic summary.

Files are hard-linked by default (``--copy`` copies). The index digest of a
directory changes whenever any file in it changes, so persistent browser
caches keyed by it invalidate per directory, never globally.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import struct
import sys
from dataclasses import dataclass, field
from pathlib import Path

MAGIC = b"XLQYWIX1"
VERSION = 1
PACKED_VERSION = 2
SHARD_MAGIC = b"XLQYWIS1"
SHARD_VERSION = 1
INDEX_NAME = "content-index.bin"
PACK_DIR = "packs"
SHARD_DIR = "index"
PACK_SUFFIX = ".xpk"
SHARD_SUFFIX = ".xwis"
SINGLE = 0xFFFFFFFF
# Cloudflare Pages Free: 20,000 files per deployment, 25 MiB per file.
PAGES_FILE_LIMIT = 20_000
PAGES_FILE_BYTES = 25 * 1024 * 1024
# Files kept outside assets/ in a deployment (page, wasm, js, _headers...).
PAGE_FILE_RESERVE = 32
STANDALONE_BYTES = 512 * 1024
PACK_SPLIT_BYTES = 4 * 1024 * 1024
PACK_PART_BYTES = 2 * 1024 * 1024
TILE_GROUP = 16
# Lone images below this share per-directory packs of at most SMALL_PACK_BYTES.
SMALL_FILE_BYTES = 64 * 1024
SMALL_PACK_BYTES = 256 * 1024
SINGLE_ROOTS = {"enemies", "npcs", "pets", "mounts", "summons", "player", "maps", "audio"}
# The enlarged copies of those pictures (`tools/art_sets.py`) and their block
# pictures (`tools/block_pictures.py`).
ENLARGED_SINGLES = tuple(
    f"{copy}/{root}/" for copy in ("hd", "bc") for root in sorted(SINGLE_ROOTS))
AUDIO_SUFFIXES = (".wav", ".mp3", ".ogg", ".m4a", ".flac")
TILE_NAME = re.compile(r"^(\d+)_")
# The directions of one motion of an enlarged actor: `<motion>_0.webp` ...
DIRECTION = re.compile(r"^(.+)_\d{1,2}\.[^.]+$")
FRAME_SET = re.compile(r"^(.*?)(?:_f\d+|_icon)?\.[^.]+$")


@dataclass(frozen=True)
class AssetFile:
    relative: str
    size: int
    digest: bytes


@dataclass(frozen=True)
class Directory:
    path: str
    files: int
    size: int
    digest: bytes
    shard: bytes = b""  # blake2b-128 of the directory's shard (v2 only)
    shard_size: int = 0


@dataclass
class Pack:
    members: list[AssetFile] = field(default_factory=list)

    @property
    def size(self) -> int:
        return sum(item.size for item in self.members)


def fnv1a64(data: bytes) -> int:
    value = 0xCBF29CE484222325
    for byte in data:
        value ^= byte
        value = (value * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return value


def blake128(data: bytes) -> bytes:
    return hashlib.blake2b(data, digest_size=16).digest()


def pack_digest(directory: str, members: list[AssetFile], blob: bytes) -> bytes:
    """A pack's name: its bytes *and* which files of which directory it
    holds. Two units with identical bytes (duplicate images) still get two
    names, so one pack URL always unpacks into exactly one set of files and
    the client never fetches the same URL twice for different members."""
    hasher = hashlib.blake2b(digest_size=16)
    hasher.update(directory.encode() + b"\0")
    for item in members:
        hasher.update(item.relative.rsplit("/", 1)[1].encode() + b"\0")
    hasher.update(blob)
    return hasher.digest()


def served(relative: str) -> bool:
    name = relative.rsplit("/", 1)[-1]
    return (
        not name.startswith(".")
        and not name.lower().endswith(".json")
        and name != INDEX_NAME
        and "/" in relative  # package-root files are not part of the origin
    )


def scan(assets: Path) -> list[AssetFile]:
    files = []
    for root, dirs, names in os.walk(assets):
        dirs.sort()
        for name in sorted(names):
            path = Path(root) / name
            relative = path.relative_to(assets).as_posix()
            if not served(relative) or not path.is_file() or path.is_symlink():
                continue
            hasher = hashlib.blake2b(digest_size=16)
            with path.open("rb") as handle:
                for block in iter(lambda: handle.read(1 << 20), b""):
                    hasher.update(block)
            files.append(AssetFile(relative, path.stat().st_size, hasher.digest()))
    roots = {item.relative.split("/", 1)[0] for item in files}
    clash = roots & {PACK_DIR, SHARD_DIR}
    if clash:
        raise SystemExit(f"asset directories {sorted(clash)} clash with the packed layout")
    return files


def grouped_by_directory(files: list[AssetFile]) -> dict[str, list[AssetFile]]:
    grouped: dict[str, list[AssetFile]] = {}
    for item in files:
        grouped.setdefault(item.relative.rsplit("/", 1)[0], []).append(item)
    for members in grouped.values():
        members.sort(key=lambda item: item.relative.rsplit("/", 1)[1].encode())
    return grouped


def directories(files: list[AssetFile]) -> list[Directory]:
    grouped = grouped_by_directory(files)
    result = []
    for path in sorted(grouped, key=lambda value: value.encode()):
        members = grouped[path]
        hasher = hashlib.blake2b(digest_size=16)
        for item in members:
            hasher.update(item.relative.rsplit("/", 1)[1].encode() + b"\0")
            hasher.update(struct.pack("<Q", item.size) + item.digest)
        result.append(Directory(path, len(members), sum(i.size for i in members), hasher.digest()))
    return result


def encode_index(entries: list[Directory], version: int = VERSION) -> bytes:
    """Root index: v1 (directory entries) or v2 (+ shard digest and size)."""
    body = bytearray()
    release = hashlib.blake2b(digest_size=16)
    for entry in entries:
        path = entry.path.encode()
        if len(path) > 0xFFFF:
            raise ValueError(f"directory path too long: {entry.path}")
        body += struct.pack("<H", len(path)) + path
        body += struct.pack("<IQ", entry.files, entry.size) + entry.digest
        release.update(path + b"\0" + entry.digest)
        if version == PACKED_VERSION:
            if len(entry.shard) != 16:
                raise ValueError(f"v2 entry without shard: {entry.path}")
            body += entry.shard + struct.pack("<I", entry.shard_size)
    header = MAGIC + struct.pack(
        "<IIIQ",
        version,
        len(entries),
        sum(entry.files for entry in entries),
        sum(entry.size for entry in entries),
    )
    header += release.digest() + struct.pack("<Q", fnv1a64(bytes(body)))
    return bytes(header) + bytes(body)


# ------------------------------------------------------------- packing ----


def pack_unit(item: AssetFile) -> str | None:
    """The request unit a file is fetched with, or ``None`` for single."""
    directory, name = item.relative.rsplit("/", 1)
    root = item.relative.split("/", 1)[0]
    if (
        item.size >= STANDALONE_BYTES
        or root in SINGLE_ROOTS
        or name.lower().endswith(AUDIO_SUFFIXES)
    ):
        return None
    if directory.startswith(ENLARGED_SINGLES):
        direction = DIRECTION.match(name)
        return f"{directory}#d{direction.group(1)}" if direction else None
    if root == "tiles":
        tile = TILE_NAME.match(name)
        if tile:
            return f"{directory}#t{int(tile.group(1)) // TILE_GROUP}"
        return directory
    # Scene objects, skill effects, UI images: the frames of one image (and
    # a skill set's icon) are drawn together; siblings usually are not.
    frame_set = FRAME_SET.match(name)
    return f"{directory}#s{frame_set.group(1) if frame_set else name}"


def split(members: list[AssetFile], limit: int | None = None,
          part_bytes: int | None = None) -> list[list[AssetFile]]:
    """Members in order, cut into parts of about ``part_bytes`` once they
    exceed ``limit`` bytes in total."""
    limit = PACK_SPLIT_BYTES if limit is None else limit
    part_bytes = PACK_PART_BYTES if part_bytes is None else part_bytes
    if sum(item.size for item in members) <= limit:
        return [members]
    parts: list[list[AssetFile]] = [[]]
    current = 0
    for item in members:
        if parts[-1] and current + item.size > part_bytes:
            parts.append([])
            current = 0
        parts[-1].append(item)
        current += item.size
    return parts


def plan_packs(files: list[AssetFile]) -> tuple[dict[str, list[Pack]], list[AssetFile]]:
    """Directory -> its packs (members in name order), and single files."""
    units: dict[str, list[AssetFile]] = {}
    singles: list[AssetFile] = []
    for directory, members in grouped_by_directory(files).items():
        for item in members:
            unit = pack_unit(item)
            if unit is None:
                singles.append(item)
            else:
                units.setdefault(unit, []).append(item)
    packs: dict[str, list[Pack]] = {}
    small: dict[str, list[AssetFile]] = {}
    for unit in sorted(units, key=lambda value: value.encode()):
        members = units[unit]
        directory = unit.split("#", 1)[0]
        if len(members) == 1:
            # A lone image: small ones share a bounded pack per directory
            # (icons, UI pieces), larger ones are just a request.
            if members[0].size < SMALL_FILE_BYTES:
                small.setdefault(directory, []).append(members[0])
            else:
                singles.append(members[0])
            continue
        for part in split(members):
            if len(part) == 1:
                singles.append(part[0])
            else:
                packs.setdefault(directory, []).append(Pack(part))
    for directory, members in small.items():
        members.sort(key=lambda item: item.relative.encode())
        for part in split(members, SMALL_PACK_BYTES, SMALL_PACK_BYTES):
            if len(part) == 1:
                singles.append(part[0])
            else:
                packs.setdefault(directory, []).append(Pack(part))
    return packs, singles


def encode_shard(entry: Directory, members: list[AssetFile], packs: list[tuple[bytes, int]],
                 placement: dict[str, tuple[int, int]], checksums: dict[str, int]) -> bytes:
    """Shard v1 of one directory.

    ``magic "XLQYWIS1" | version u32 | file_count u32 | pack_count u32
    | directory digest [16] | body FNV-1a 64``; body: ``pack_count x
    (pack digest [16], bytes u32)`` then ``file_count x (name_len u16, name,
    size u32, fnv64 u64, pack u32 (0xFFFFFFFF = single), offset u32)`` with
    names strictly sorted by UTF-8 bytes.
    """
    body = bytearray()
    for digest, size in packs:
        body += digest + struct.pack("<I", size)
    for item in members:
        name = item.relative.rsplit("/", 1)[1].encode()
        pack, offset = placement.get(item.relative, (SINGLE, 0))
        body += struct.pack("<H", len(name)) + name
        body += struct.pack("<IQII", item.size, checksums[item.relative], pack, offset)
    header = SHARD_MAGIC + struct.pack("<III", SHARD_VERSION, len(members), len(packs))
    header += entry.digest + struct.pack("<Q", fnv1a64(bytes(body)))
    return bytes(header) + bytes(body)


def fnv_file(path: Path) -> int:
    return fnv1a64(path.read_bytes())


def place(source: Path, destination: Path, copy: bool) -> None:
    destination.parent.mkdir(parents=True, exist_ok=True)
    if copy:
        shutil.copyfile(source, destination)
    else:
        os.link(source, destination)


def check_limits(target: Path, reserve: int = PAGE_FILE_RESERVE) -> tuple[int, int, int]:
    """(files, bytes, largest) of a tree; exits when Pages Free would refuse it."""
    count = size = largest = 0
    oversized = []
    for root, _dirs, names in os.walk(target):
        for name in names:
            length = (Path(root) / name).stat().st_size
            count += 1
            size += length
            largest = max(largest, length)
            if length > PAGES_FILE_BYTES:
                oversized.append(str(Path(root, name).relative_to(target)))
    if oversized:
        raise SystemExit(f"files above 25 MiB cannot be served by Pages: {oversized[:5]}")
    if count + reserve > PAGES_FILE_LIMIT:
        raise SystemExit(
            f"{count} files (+{reserve} page files) exceed one Pages deployment ({PAGES_FILE_LIMIT})"
        )
    return count, size, largest


def export(assets: Path, out: Path, copy: bool) -> list[Directory]:
    """v1 export: every file at its own URL."""
    files = scan(assets)
    oversized = [item.relative for item in files if item.size > PAGES_FILE_BYTES]
    if oversized:
        raise SystemExit(f"files above 25 MiB cannot be served: {oversized[:5]}")
    target = out / "assets"
    if target.exists():
        shutil.rmtree(target)
    for item in files:
        place(assets / item.relative, target / item.relative, copy)
    entries = directories(files)
    (target / INDEX_NAME).write_bytes(encode_index(entries))
    return entries


def export_packed(assets: Path, out: Path, copy: bool, report: Path | None = None) -> dict:
    """v2 export: packs + shards + single files; enforces the Pages limits."""
    files = scan(assets)
    target = out / "assets"
    if target.exists():
        shutil.rmtree(target)
    packs, singles = plan_packs(files)
    checksums: dict[str, int] = {}
    for item in singles:
        place(assets / item.relative, target / item.relative, copy)
        checksums[item.relative] = fnv_file(assets / item.relative)
    placement: dict[str, tuple[int, int]] = {}
    directory_packs: dict[str, list[tuple[bytes, int]]] = {}
    pack_report: dict[str, dict] = {}
    written: set[bytes] = set()
    for directory in sorted(packs, key=lambda value: value.encode()):
        for number, pack in enumerate(packs[directory]):
            blob = bytearray()
            for item in pack.members:
                data = (assets / item.relative).read_bytes()
                placement[item.relative] = (number, len(blob))
                checksums[item.relative] = fnv1a64(data)
                blob += data
            digest = pack_digest(directory, pack.members, bytes(blob))
            directory_packs.setdefault(directory, []).append((digest, len(blob)))
            name = f"{PACK_DIR}/{digest.hex()}{PACK_SUFFIX}"
            if digest not in written:
                path = target / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(bytes(blob))
                written.add(digest)
            pack_report.setdefault(name, {"directory": directory, "bytes": len(blob), "members": []})
            pack_report[name]["members"] += [item.relative for item in pack.members]
    grouped = grouped_by_directory(files)
    entries = []
    for entry in directories(files):
        shard = encode_shard(
            entry, grouped[entry.path], directory_packs.get(entry.path, []), placement, checksums
        )
        digest = blake128(shard)
        path = target / SHARD_DIR / f"{digest.hex()}{SHARD_SUFFIX}"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(shard)
        entries.append(
            Directory(entry.path, entry.files, entry.size, entry.digest, digest, len(shard))
        )
    (target / INDEX_NAME).write_bytes(encode_index(entries, PACKED_VERSION))
    count, size, largest = check_limits(target)
    sizes = sorted(info["bytes"] for info in pack_report.values())
    summary = {
        "source_files": len(files),
        "source_bytes": sum(item.size for item in files),
        "directories": len(entries),
        "single_files": len(singles),
        "packs": len(written),
        "packed_files": len(placement),
        "files": count,
        "bytes": size,
        "largest": largest,
        "pack_median": sizes[len(sizes) // 2] if sizes else 0,
        "pack_p90": sizes[int(len(sizes) * 0.9)] if sizes else 0,
    }
    if report:
        report.parent.mkdir(parents=True, exist_ok=True)
        report.write_text(
            json.dumps({"summary": summary, "packs": pack_report}, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
    return summary


def pack_plan(files: list[AssetFile], target: int, standalone: int) -> dict:
    """Size-only comparison: pack small files of one directory into blobs of
    about ``target`` bytes; files of at least ``standalone`` bytes stay single."""
    blobs = 0
    singles = 0
    for members in grouped_by_directory(files).values():
        current = 0
        for item in members:
            if item.size >= standalone:
                singles += 1
                continue
            if current and current + item.size > target:
                blobs += 1
                current = 0
            current += item.size
        if current:
            blobs += 1
    return {
        "target": target,
        "standalone": standalone,
        "packed_blobs": blobs,
        "standalone_files": singles,
        "deployment_files": blobs + singles + len(grouped_by_directory(files)),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--assets", type=Path, required=True)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--copy", action="store_true")
    parser.add_argument("--pack", action="store_true", help="index v2 with request-unit packs")
    parser.add_argument("--report", type=Path, help="test-only JSON pack report (outside --out)")
    parser.add_argument("--plan", action="store_true")
    options = parser.parse_args()
    if options.plan:
        files = scan(options.assets)
        size = sum(item.size for item in files)
        print(f"files {len(files)} bytes {size} (Pages Free limit {PAGES_FILE_LIMIT} files)")
        packs, singles = plan_packs(files)
        all_packs = [pack for group in packs.values() for pack in group]
        print(
            f"request-unit packing: packs={len(all_packs)} single={len(singles)} "
            f"shards={len(grouped_by_directory(files))} "
            f"largest_pack={max((p.size for p in all_packs), default=0)}"
        )
        for target, standalone in ((256 << 10, 128 << 10), (1 << 20, 512 << 10)):
            plan = pack_plan(files, target, standalone)
            print(" ".join(f"{key}={value}" for key, value in plan.items()))
        return
    if not options.out:
        parser.error("--out is required unless --plan")
    if options.pack:
        if options.report and options.out.resolve() in options.report.resolve().parents:
            parser.error("--report must be outside --out (it is JSON and never served)")
        summary = export_packed(options.assets, options.out, options.copy, options.report)
        print(" ".join(f"{key}={value}" for key, value in summary.items()))
        return
    entries = export(options.assets, options.out, options.copy)
    print(
        f"exported {sum(e.files for e in entries)} files, {sum(e.size for e in entries)} bytes, "
        f"{len(entries)} directories -> {options.out / 'assets' / INDEX_NAME}"
    )
    if sum(e.files for e in entries) + 1 > PAGES_FILE_LIMIT:
        print(f"note: {sum(e.files for e in entries) + 1} files exceed one Pages deployment "
              f"({PAGES_FILE_LIMIT}); use --pack (docs/web-on-demand-assets.md)", file=sys.stderr)


if __name__ == "__main__":
    main()
