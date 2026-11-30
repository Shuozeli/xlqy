#!/usr/bin/env python3
"""Generate inventory icons directly from canonical item BIG archives.

Normal writes require the checked-in source lock to match the selected archives,
catalogue, patch order, source IMG bytes, and decoded pixels. Updating that lock
is explicit so archive or provenance changes receive their own review. All PNGs
are built in a staging directory before the live directory is replaced.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import tempfile
import uuid
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from asset_registry_declaration import load as load_registry_declaration

from item_icon_image import DecodedIcon, decode_frame_zero
from item_icon_source import (
    BigArchive,
    ItemOverlay,
    build_overlay,
    item_archive_order,
    normalize_virtual_path,
    read_big_archive,
    sha256_bytes,
    sha256_file,
)


MAPPING_ALGORITHM = "utf8-ascii-lower-fnv1a32-direct-big-entry-v2"
PNG_ENCODER = "Pillow-12.3.0 optimize=true; oxipng-10.2.1 -o 2 --strip safe"


def strict_json_loads(raw: str, label: str) -> dict[str, Any]:
    def reject_duplicates(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
        result: dict[str, Any] = {}
        for key, value in pairs:
            if key in result:
                raise ValueError(f"{label}: duplicate JSON key {key!r}")
            result[key] = value
        return result

    value = json.loads(raw, object_pairs_hook=reject_duplicates)
    if not isinstance(value, dict):
        raise ValueError(f"{label}: root must be an object")
    return value


def encoded_json(value: dict[str, Any]) -> bytes:
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode("utf-8")


def stable_visual_id(normalized_image_base: str) -> str:
    digest = hashlib.sha256(normalized_image_base.encode("utf-8")).hexdigest()
    return f"item-visual/{digest[:16]}"


@dataclass(frozen=True)
class CatalogueContract:
    resolved: dict[str, str]
    missing: dict[str, str]


@dataclass(frozen=True)
class SourceSnapshot:
    lock: dict[str, Any]
    overlay: ItemOverlay
    decoded: dict[str, DecodedIcon]
    contract: CatalogueContract


def catalogue_contract(catalogue: dict[str, Any]) -> CatalogueContract:
    visuals = catalogue.get("visual_assets")
    if not isinstance(visuals, list):
        raise ValueError("catalogue visual_assets must be a list")
    resolved: dict[str, str] = {}
    missing: dict[str, str] = {}
    seen_paths: set[str] = set()
    for visual in visuals:
        visual_id = visual.get("id", "")
        normalized_base = normalize_virtual_path(
            visual.get("normalized_image_base", "")
        )
        expected_id = stable_visual_id(normalized_base)
        if visual_id != expected_id:
            raise ValueError(
                f"unstable item visual ID {visual_id!r}; expected {expected_id}"
            )
        if visual_id in resolved or visual_id in missing:
            raise ValueError(f"duplicate item visual ID: {visual_id}")
        states = visual.get("states")
        if not isinstance(states, list) or len(states) < 2:
            raise ValueError(f"{visual_id}: inventory state index 1 is absent")
        state = states[1]
        virtual_path = normalize_virtual_path(state.get("virtual_path", ""))
        expected_path = f"{normalized_base}_2.img"
        if virtual_path != expected_path:
            raise ValueError(
                f"{visual_id}: inventory path {virtual_path!r} != {expected_path!r}"
            )
        if virtual_path in seen_paths:
            raise ValueError(f"duplicate inventory visual path: {virtual_path}")
        seen_paths.add(virtual_path)
        status = state.get("status")
        if status == "resolved":
            resolved[visual_id] = virtual_path
        elif status == "missing":
            missing[visual_id] = virtual_path
        else:
            raise ValueError(f"{visual_id}: unsupported inventory status {status!r}")
    return CatalogueContract(resolved=resolved, missing=missing)


def _mapping_digest(archive: BigArchive) -> str:
    rows = [
        [entry.virtual_path, f"0x{entry.file_id:08x}", entry.payload_sha256()]
        for entry in sorted(archive.entries, key=lambda value: value.virtual_path)
    ]
    canonical = json.dumps(rows, ensure_ascii=False, separators=(",", ":")).encode()
    return sha256_bytes(canonical)


def _archive_record(archive: BigArchive, source_root: Path) -> dict[str, Any]:
    return {
        "archive": archive.name,
        "path": archive.path.relative_to(source_root).as_posix(),
        "big_sha256": archive.sha256,
        "entry_count": len(archive.entries),
        "filename_encoding": "utf-8",
        "filename_list_sha256": archive.filename_list_sha256,
        "path_file_id_content_sha256": _mapping_digest(archive),
    }


def build_source_snapshot(
    source_root: Path,
    config_path: Path,
    catalogue_path: Path,
) -> SourceSnapshot:
    catalogue_bytes = catalogue_path.read_bytes()
    catalogue = strict_json_loads(catalogue_bytes.decode("utf-8"), "catalogue")
    contract = catalogue_contract(catalogue)
    archive_names = item_archive_order(config_path)
    archives = [
        read_big_archive(source_root / "仙侣奇缘2" / f"{name}.big", name)
        for name in archive_names
    ]
    overlay = build_overlay(archives)

    decoded: dict[str, DecodedIcon] = {}
    inventory_visuals = []
    for visual_id, virtual_path in contract.resolved.items():
        entry = overlay.by_path.get(virtual_path)
        if entry is None:
            raise ValueError(
                f"resolved catalogue path is absent from BIG overlay: {virtual_path}"
            )
        icon = decode_frame_zero(entry.read_bytes())
        decoded[visual_id] = icon
        inventory_visuals.append(
            {
                "id": visual_id,
                "virtual_path": virtual_path,
                "archive": entry.archive,
                "file_id": f"0x{entry.file_id:08x}",
                "archive_entry_ordinal": entry.index_ordinal,
                "source_img_sha256": entry.payload_sha256(),
                "frame_index": 0,
                "source_pixel_sha256": icon.pixel_sha256,
                "width": icon.width,
                "height": icon.height,
            }
        )
    unexpectedly_present = {
        visual_id: path
        for visual_id, path in contract.missing.items()
        if path in overlay.by_path
    }
    if unexpectedly_present:
        raise ValueError(
            "catalogue marks BIG-backed inventory visuals missing: "
            f"{unexpectedly_present}"
        )

    collisions = [
        {
            "virtual_path": row.virtual_path,
            "shadowed_archive": row.shadowed_archive,
            "shadowed_file_id": f"0x{row.shadowed_file_id:08x}",
            "shadowed_sha256": row.shadowed_sha256,
            "winner_archive": row.winner_archive,
            "winner_file_id": f"0x{row.winner_file_id:08x}",
            "winner_sha256": row.winner_sha256,
            "content_changed": row.content_changed,
        }
        for row in overlay.collisions
    ]
    source_lock = {
        "schema_version": 1,
        "contract": MAPPING_ALGORITHM,
        "source_config": {
            "path": config_path.relative_to(source_root).as_posix(),
            "sha256": sha256_file(config_path),
            "patch_semantics": "base precedes patches; later [Patch] entry wins",
        },
        "catalogue": {
            "path": "xlqy3/data/items/catalogue.json",
            "sha256": sha256_bytes(catalogue_bytes),
            "visual_count": len(contract.resolved) + len(contract.missing),
        },
        "archive_overlay_order_low_to_high": archive_names,
        "archives": [_archive_record(archive, source_root) for archive in archives],
        "overlay": {
            "unique_path_count": len(overlay.by_path),
            "collision_count": len(collisions),
            "content_changing_collision_count": sum(
                row["content_changed"] for row in collisions
            ),
            "collisions": collisions,
        },
        "resolved_inventory_count": len(inventory_visuals),
        "missing_inventory_count": len(contract.missing),
        "missing_inventory_visuals": [
            {"id": visual_id, "virtual_path": path}
            for visual_id, path in contract.missing.items()
        ],
        "inventory_visuals": inventory_visuals,
    }
    return SourceSnapshot(
        lock=source_lock,
        overlay=overlay,
        decoded=decoded,
        contract=contract,
    )


def validate_registry(registry_path: Path, contract: CatalogueContract) -> None:
    registry = load_registry_declaration(registry_path)
    if not isinstance(registry, dict) or not all(
        isinstance(key, str) and isinstance(value, str)
        for key, value in registry.items()
    ):
        raise ValueError("asset registry must be a string-to-string object")
    actual = {
        key: value for key, value in registry.items() if key.startswith("item-visual/")
    }
    expected = {
        visual_id: f"items/{visual_id.removeprefix('item-visual/')}.png"
        for visual_id in contract.resolved
    }
    if actual != expected:
        missing = sorted(set(expected) - set(actual))
        extra = sorted(set(actual) - set(expected))
        wrong = sorted(
            key for key in set(actual) & set(expected) if actual[key] != expected[key]
        )
        raise ValueError(
            f"item asset registry mismatch; missing={missing}, extra={extra}, wrong={wrong}"
        )


def build_manifest(
    snapshot: SourceSnapshot,
    source_lock_bytes: bytes,
    staged_assets: Path,
) -> dict[str, Any]:
    lock_by_id = {row["id"]: row for row in snapshot.lock["inventory_visuals"]}
    entries = []
    for visual_id in snapshot.contract.resolved:
        source = lock_by_id[visual_id]
        filename = f"{visual_id.removeprefix('item-visual/')}.png"
        target = staged_assets / filename
        snapshot.decoded[visual_id].image.save(target, format="PNG", optimize=True)
        # Lossless re-deflate (2026-11-15 asset size pass); pixels are unchanged.
        subprocess.run(["oxipng", "-o", "2", "--strip", "safe", "-q", str(target)], check=True)
        entries.append(
            {
                **source,
                "png": f"items/{filename}",
                "png_sha256": sha256_file(target),
            }
        )
    actual = {path.name for path in staged_assets.glob("*.png")}
    expected = {
        f"{visual_id.removeprefix('item-visual/')}.png"
        for visual_id in snapshot.contract.resolved
    }
    if actual != expected:
        raise ValueError(
            f"staged item output mismatch; missing={sorted(expected - actual)}, extra={sorted(actual - expected)}"
        )
    return {
        "schema_version": 2,
        "mapping": MAPPING_ALGORITHM,
        "png_encoder": PNG_ENCODER,
        "source_lock": {
            "path": "xlqy-game/tools/item-icon-source-lock.json",
            "sha256": sha256_bytes(source_lock_bytes),
        },
        "archive_overlay_order": snapshot.lock["archive_overlay_order_low_to_high"],
        "resolved_count": len(entries),
        "missing_count": len(snapshot.contract.missing),
        "missing": snapshot.lock["missing_inventory_visuals"],
        "entries": entries,
    }


def directory_matches(expected: Path, actual: Path) -> bool:
    expected_files = {path.name: sha256_file(path) for path in expected.glob("*.png")}
    actual_files = {path.name: sha256_file(path) for path in actual.glob("*.png")}
    return expected_files == actual_files


def publish_bundle(
    staged_assets: Path,
    staged_manifest: Path,
    output_dir: Path,
    manifest_path: Path,
    staged_source_lock: Path | None = None,
    source_lock_path: Path | None = None,
) -> None:
    if (staged_source_lock is None) != (source_lock_path is None):
        raise ValueError("staged source lock and destination must be provided together")
    token = uuid.uuid4().hex
    artifacts = [
        (staged_assets, output_dir, True),
        (staged_manifest, manifest_path, False),
    ]
    if staged_source_lock is not None and source_lock_path is not None:
        artifacts.append((staged_source_lock, source_lock_path, False))
    backups: list[tuple[Path, Path, bool]] = []
    published: list[tuple[Path, bool]] = []

    def remove(path: Path, is_directory: bool) -> None:
        if not path.exists():
            return
        if is_directory:
            shutil.rmtree(path)
        else:
            path.unlink()

    try:
        for staged, destination, is_directory in artifacts:
            backup = destination.parent / f".{destination.name}.backup-{token}"
            if destination.exists():
                os.replace(destination, backup)
                backups.append((backup, destination, is_directory))
            os.replace(staged, destination)
            published.append((destination, is_directory))
    except BaseException:
        for destination, is_directory in reversed(published):
            remove(destination, is_directory)
        for backup, destination, _is_directory in reversed(backups):
            os.replace(backup, destination)
        raise
    else:
        for backup, _destination, is_directory in backups:
            remove(backup, is_directory)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", type=Path, required=True)
    parser.add_argument("--catalogue", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--source-lock", type=Path, required=True)
    parser.add_argument("--registry", type=Path, required=True)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--write", action="store_true")
    parser.add_argument("--refresh-source-lock", action="store_true")
    args = parser.parse_args()
    if args.refresh_source_lock and not args.write:
        parser.error("--refresh-source-lock requires --write")

    source_root = args.source_root.resolve()
    config_path = source_root / "仙侣奇缘2" / "xlqy2.ini"
    snapshot = build_source_snapshot(source_root, config_path, args.catalogue.resolve())
    candidate_lock_bytes = encoded_json(snapshot.lock)
    if args.refresh_source_lock:
        source_lock_bytes = candidate_lock_bytes
    elif not args.source_lock.is_file():
        raise ValueError("source lock is absent; refresh it explicitly")
    elif args.source_lock.read_bytes() != candidate_lock_bytes:
        raise ValueError(
            "canonical item sources differ from item-icon-source-lock.json; "
            "review before using --refresh-source-lock"
        )
    else:
        source_lock_bytes = args.source_lock.read_bytes()
    validate_registry(args.registry.resolve(), snapshot.contract)

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.manifest.parent.mkdir(parents=True, exist_ok=True)
    args.source_lock.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(
        prefix=f".{args.output.name}.stage-", dir=args.output.parent
    ) as temporary:
        temporary_root = Path(temporary)
        staged_assets = temporary_root / "assets"
        staged_assets.mkdir()
        manifest = build_manifest(snapshot, source_lock_bytes, staged_assets)
        staged_manifest = temporary_root / "item-icon-mapping.json"
        staged_manifest.write_bytes(encoded_json(manifest))
        staged_source_lock = temporary_root / "item-icon-source-lock.json"
        if args.refresh_source_lock:
            staged_source_lock.write_bytes(source_lock_bytes)
        if args.check:
            if (
                not args.manifest.is_file()
                or args.manifest.read_bytes() != staged_manifest.read_bytes()
            ):
                raise ValueError("checked-in item icon manifest is stale")
            if not args.output.is_dir() or not directory_matches(
                staged_assets, args.output
            ):
                raise ValueError("checked-in item icon PNG directory is stale")
        else:
            publish_bundle(
                staged_assets,
                staged_manifest,
                args.output,
                args.manifest,
                staged_source_lock if args.refresh_source_lock else None,
                args.source_lock if args.refresh_source_lock else None,
            )

    print(
        json.dumps(
            {
                "mode": "check" if args.check else "write",
                "resolved": len(snapshot.contract.resolved),
                "missing": len(snapshot.contract.missing),
                "collisions": len(snapshot.overlay.collisions),
                "output": str(args.output),
                "manifest": str(args.manifest),
            },
            ensure_ascii=False,
        )
    )


if __name__ == "__main__":
    main()
