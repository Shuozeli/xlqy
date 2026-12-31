#!/usr/bin/env python3
"""Independently audit every XLQY inventory icon and its source contract."""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import struct
import sys
import tempfile
import zlib
from collections import Counter
from pathlib import Path
from typing import Any
from asset_registry_declaration import load as load_registry_declaration

from PIL import Image


BIG_MAGIC = 0x12345678
ZIP_MAGIC = 0x55AA55AA
BLOCK_SIZE = 0x10000
EXPECTED_MAPPING = "utf8-ascii-lower-fnv1a32-direct-big-entry-v2"
EXPECTED_PNG_ENCODER = "Pillow-12.3.0 optimize=true; oxipng-10.2.1 -o 2 --strip safe"
EXPECTED_ARCHIVE_ORDER = ["item", "item2", "item3", "item4"]
# Pictures the locked archives lack, found in a newer original client.
LATER_ORIGINALS = Path(__file__).with_name("item-icon-later-originals.json")


def sha256_bytes(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def normalize(value: str) -> str:
    return "/" + value.replace("\\", "/").strip("/").casefold()


def stable_visual_id(normalized_image_base: str) -> str:
    digest = hashlib.sha256(normalized_image_base.encode("utf-8")).hexdigest()
    return f"item-visual/{digest[:16]}"


def archive_file_id(virtual_path: str) -> int:
    raw_path = normalize(virtual_path).replace("/", "\\").encode("utf-8")
    value = 0x811C9DC5
    for byte in raw_path:
        if 0x41 <= byte <= 0x5A:
            byte += 0x20
        value = ((value ^ byte) * 0x01000193) & 0xFFFFFFFF
    return value


def archive_file_id_bytes(raw_path: bytes) -> int:
    value = 0x811C9DC5
    for byte in raw_path:
        if 0x41 <= byte <= 0x5A:
            byte += 0x20
        value = ((value ^ byte) * 0x01000193) & 0xFFFFFFFF
    return value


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


def pixel_sha256(image: Image.Image) -> str:
    rgba = image.convert("RGBA")
    digest = hashlib.sha256()
    digest.update(struct.pack(">II", rgba.width, rgba.height))
    digest.update(rgba.tobytes())
    return digest.hexdigest()


def add_failure(failures: list[dict[str, str]], code: str, detail: str) -> None:
    failures.append({"code": code, "detail": detail})


def catalogue_contract(
    catalogue: dict[str, Any], failures: list[dict[str, str]]
) -> tuple[dict[str, str], dict[str, str]]:
    resolved: dict[str, str] = {}
    missing: dict[str, str] = {}
    resolved_bases: set[str] = set()
    missing_bases: list[tuple[str, str]] = []
    seen_paths: set[str] = set()
    visuals = catalogue.get("visual_assets", [])
    if not isinstance(visuals, list):
        add_failure(failures, "catalogue_schema", "visual_assets is not a list")
        return resolved, missing
    for visual in visuals:
        if not isinstance(visual, dict):
            add_failure(failures, "catalogue_schema", "visual row is not an object")
            continue
        visual_id = visual.get("id", "")
        image_base = visual.get("normalized_image_base", "")
        if not isinstance(visual_id, str) or not isinstance(image_base, str):
            add_failure(
                failures, "catalogue_schema", "visual id/image base is not a string"
            )
            continue
        normalized_base = normalize(image_base)
        expected_id = stable_visual_id(normalized_base)
        if visual_id != expected_id:
            add_failure(
                failures, "catalogue_asset_id", f"{visual_id}: expected {expected_id}"
            )
        if visual_id in resolved or visual_id in missing:
            add_failure(failures, "duplicate_catalogue_id", visual_id)
        states = visual.get("states", [])
        if not isinstance(states, list) or len(states) < 2:
            add_failure(
                failures,
                "catalogue_inventory_state",
                f"{visual_id}: missing state index 1",
            )
            continue
        state = states[1]
        if not isinstance(state, dict):
            add_failure(
                failures, "catalogue_inventory_state", f"{visual_id}: not an object"
            )
            continue
        raw_virtual_path = state.get("virtual_path", "")
        if not isinstance(raw_virtual_path, str):
            add_failure(
                failures,
                "catalogue_inventory_path",
                f"{visual_id}: virtual path is not a string",
            )
            continue
        virtual_path = normalize(raw_virtual_path)
        expected_path = f"{normalized_base}_2.img"
        if virtual_path != expected_path:
            add_failure(
                failures,
                "catalogue_inventory_path",
                f"{visual_id}: expected {expected_path}, got {virtual_path}",
            )
        if virtual_path in seen_paths:
            add_failure(failures, "duplicate_catalogue_path", virtual_path)
        seen_paths.add(virtual_path)
        if state.get("status") == "resolved":
            resolved[visual_id] = virtual_path
            resolved_bases.add(normalized_base)
        elif state.get("status") == "missing":
            missing[visual_id] = virtual_path
            missing_bases.append((visual_id, normalized_base))
        else:
            add_failure(
                failures,
                "catalogue_state_status",
                f"{visual_id}: {state.get('status')!r}",
            )
    for visual_id, normalized_base in missing_bases:
        if (
            normalized_base.endswith(".img")
            and normalized_base.removesuffix(".img") in resolved_bases
        ):
            add_failure(
                failures,
                "catalogue_extension_alias",
                (
                    f"{visual_id}: {normalized_base} is a missing alias of resolved "
                    f"{normalized_base.removesuffix('.img')}"
                ),
            )
    return resolved, missing


def _unique_rows(
    rows: Any,
    field: str,
    failure_code: str,
    failures: list[dict[str, str]],
) -> dict[str, dict[str, Any]]:
    result: dict[str, dict[str, Any]] = {}
    if not isinstance(rows, list):
        add_failure(failures, failure_code, "rows are not a list")
        return result
    for row in rows:
        if not isinstance(row, dict):
            add_failure(failures, failure_code, "row is not an object")
            continue
        key = row.get(field, "")
        if key in result:
            add_failure(failures, failure_code, f"duplicate {field}: {key}")
        result[key] = row
    return result


def audit_later_originals(
    asset_dir: Path,
    expected_missing: dict[str, str],
    failures: list[dict[str, str]],
) -> set[str]:
    """Check the later pictures that are in the art folder; return their names."""
    names: set[str] = set()
    for entry in json.loads(LATER_ORIGINALS.read_text(encoding="utf-8"))["entries"]:
        visual_id = entry["id"]
        if expected_missing.get(visual_id) != entry["virtual_path"]:
            add_failure(failures, "later_original_not_missing", visual_id)
        png = asset_dir / Path(entry["png"]).name
        names.add(png.name)
        if png.is_file() and sha256_file(png) != entry["png_sha256"]:
            add_failure(failures, "later_original_sha256", visual_id)
    return names


def audit_mapping(
    catalogue: dict[str, Any],
    catalogue_sha256: str,
    source_lock: dict[str, Any],
    source_lock_sha256: str,
    manifest: dict[str, Any],
    registry: dict[str, Any],
    asset_dir: Path,
    source_root: Path | None = None,
    independent_decoder: Path | None = None,
) -> dict[str, Any]:
    failures: list[dict[str, str]] = []
    expected_resolved, expected_missing = catalogue_contract(catalogue, failures)

    if source_lock.get("schema_version") != 1:
        add_failure(failures, "source_lock_schema", "expected schema version 1")
    if source_lock.get("contract") != EXPECTED_MAPPING:
        add_failure(failures, "source_lock_contract", "unexpected source contract")
    if source_lock.get("archive_overlay_order_low_to_high") != EXPECTED_ARCHIVE_ORDER:
        add_failure(failures, "source_lock_archive_order", "unexpected archive order")
    source_config = source_lock.get("source_config", {})
    if source_config.get("path") != "仙侣奇缘2/xlqy2.ini":
        add_failure(failures, "source_lock_config_path", "unexpected config path")
    if source_config.get("patch_semantics") != (
        "base precedes patches; later [Patch] entry wins"
    ):
        add_failure(
            failures, "source_lock_patch_semantics", "unexpected patch semantics"
        )
    locked_catalogue = source_lock.get("catalogue", {})
    if locked_catalogue.get("sha256") != catalogue_sha256:
        add_failure(failures, "source_lock_catalogue", "catalogue SHA-256 changed")
    if locked_catalogue.get("visual_count") != len(expected_resolved) + len(
        expected_missing
    ):
        add_failure(failures, "source_lock_catalogue_count", "visual count changed")

    locked_visuals = _unique_rows(
        source_lock.get("inventory_visuals"),
        "id",
        "duplicate_source_lock_id",
        failures,
    )
    locked_missing_rows = _unique_rows(
        source_lock.get("missing_inventory_visuals"),
        "id",
        "duplicate_source_lock_missing_id",
        failures,
    )
    locked_missing = {
        visual_id: normalize(row.get("virtual_path", ""))
        for visual_id, row in locked_missing_rows.items()
    }
    if set(locked_visuals) != set(expected_resolved):
        add_failure(failures, "source_lock_id_set", "resolved ID set differs")
    if locked_missing != expected_missing:
        add_failure(failures, "source_lock_missing_set", "missing ID set differs")
    if source_lock.get("resolved_inventory_count") != len(locked_visuals):
        add_failure(failures, "source_lock_resolved_count", "resolved count differs")
    if source_lock.get("missing_inventory_count") != len(locked_missing):
        add_failure(failures, "source_lock_missing_count", "missing count differs")
    locked_overlay = source_lock.get("overlay", {})
    locked_collisions = locked_overlay.get("collisions", [])
    if locked_overlay.get("collision_count") != len(locked_collisions):
        add_failure(failures, "source_lock_collision_count", "collision count differs")
    if locked_overlay.get("content_changing_collision_count") != sum(
        bool(row.get("content_changed"))
        for row in locked_collisions
        if isinstance(row, dict)
    ):
        add_failure(
            failures,
            "source_lock_content_collision_count",
            "content-changing collision count differs",
        )

    if manifest.get("schema_version") != 2:
        add_failure(failures, "manifest_schema", "expected schema version 2")
    if manifest.get("mapping") != EXPECTED_MAPPING:
        add_failure(failures, "manifest_algorithm", "unexpected mapping algorithm")
    if manifest.get("png_encoder") != EXPECTED_PNG_ENCODER:
        add_failure(failures, "manifest_png_encoder", "unexpected PNG encoder")
    if manifest.get("source_lock", {}).get("sha256") != source_lock_sha256:
        add_failure(failures, "manifest_source_lock", "source-lock SHA-256 differs")
    if manifest.get("archive_overlay_order") != source_lock.get(
        "archive_overlay_order_low_to_high"
    ):
        add_failure(failures, "archive_overlay_order", "overlay order differs")

    entries = _unique_rows(
        manifest.get("entries"), "id", "duplicate_manifest_id", failures
    )
    manifest_missing_rows = _unique_rows(
        manifest.get("missing"), "id", "duplicate_manifest_missing_id", failures
    )
    manifest_missing = {
        visual_id: normalize(row.get("virtual_path", ""))
        for visual_id, row in manifest_missing_rows.items()
    }
    if set(entries) != set(expected_resolved):
        add_failure(failures, "manifest_id_set", "resolved ID set differs")
    if manifest_missing != expected_missing:
        add_failure(failures, "manifest_missing_set", "missing ID set differs")
    if manifest.get("resolved_count") != len(entries):
        add_failure(failures, "resolved_count", "declared resolved count differs")
    if manifest.get("missing_count") != len(manifest_missing):
        add_failure(failures, "missing_count", "declared missing count differs")

    expected_pngs: set[str] = set()
    source_fields = (
        "id",
        "virtual_path",
        "archive",
        "file_id",
        "archive_entry_ordinal",
        "source_img_sha256",
        "frame_index",
        "source_pixel_sha256",
        "width",
        "height",
    )
    for visual_id, virtual_path in expected_resolved.items():
        locked = locked_visuals.get(visual_id)
        entry = entries.get(visual_id)
        if locked is None or entry is None:
            continue
        if normalize(locked.get("virtual_path", "")) != virtual_path:
            add_failure(failures, "source_lock_virtual_path", visual_id)
        if locked.get("file_id") != f"0x{archive_file_id(virtual_path):08x}":
            add_failure(failures, "source_lock_file_id", visual_id)
        for field in source_fields:
            if entry.get(field) != locked.get(field):
                add_failure(
                    failures, "manifest_source_provenance", f"{visual_id}: {field}"
                )

        filename = f"{visual_id.removeprefix('item-visual/')}.png"
        expected_pngs.add(filename)
        if entry.get("png") != f"items/{filename}":
            add_failure(failures, "png_path", visual_id)
        png = asset_dir / filename
        if not png.is_file():
            add_failure(failures, "png_missing", f"{visual_id}: {png}")
            continue
        if png.is_symlink():
            add_failure(failures, "png_symlink", f"{visual_id}: {png}")
        if sha256_file(png) != entry.get("png_sha256"):
            add_failure(failures, "png_sha256", visual_id)
        try:
            with Image.open(png) as image:
                image.load()
                dimensions = image.size
                pixels = pixel_sha256(image)
        except (OSError, ValueError) as error:
            add_failure(failures, "png_decode", f"{visual_id}: {error}")
            continue
        if dimensions != (locked.get("width"), locked.get("height")):
            add_failure(failures, "png_dimensions", visual_id)
        if pixels != locked.get("source_pixel_sha256"):
            add_failure(failures, "png_source_pixels", visual_id)

    later_pngs = audit_later_originals(asset_dir, expected_missing, failures)
    actual_pngs = {path.name for path in asset_dir.glob("*.png")} - later_pngs
    if actual_pngs != expected_pngs:
        add_failure(
            failures,
            "png_output_set",
            f"missing={sorted(expected_pngs - actual_pngs)}, extra={sorted(actual_pngs - expected_pngs)}",
        )

    if not all(
        isinstance(key, str) and isinstance(value, str)
        for key, value in registry.items()
    ):
        add_failure(failures, "registry_schema", "registry values must be strings")
    registry_items = {
        key: value
        for key, value in registry.items()
        if isinstance(key, str) and key.startswith("item-visual/")
    }
    expected_registry = {
        visual_id: f"items/{visual_id.removeprefix('item-visual/')}.png"
        for visual_id in expected_resolved
    }
    if registry_items != expected_registry:
        add_failure(failures, "registry_item_mapping", "item registry mapping differs")

    if source_root is not None:
        audit_source_provenance(
            source_root.resolve(), source_lock, failures, independent_decoder
        )

    counts = Counter(failure["code"] for failure in failures)
    return {
        "schema_version": 2,
        "passed": not failures,
        "catalogue_visual_count": len(catalogue.get("visual_assets", [])),
        "resolved_count": len(expected_resolved),
        "missing_count": len(expected_missing),
        "archive_entry_count": sum(
            row.get("entry_count", 0) for row in source_lock.get("archives", [])
        ),
        "output_png_count": len(actual_pngs),
        "registry_item_count": len(registry_items),
        "deep_source_check": source_root is not None,
        "failure_counts": dict(sorted(counts.items())),
        "failures": failures,
    }


def _read_section(data: bytes, offset: int) -> tuple[bytes, int]:
    if offset < 0 or offset + 12 > len(data):
        raise ValueError("truncated section header")
    magic, packed_length, data_length = struct.unpack_from("<III", data, offset)
    if magic != ZIP_MAGIC:
        raise ValueError(f"bad section magic 0x{magic:08x}")
    end = offset + 12 + packed_length
    if end > len(data):
        raise ValueError("truncated compressed section")
    decoded = zlib.decompress(data[offset + 12 : end])
    if len(decoded) != data_length:
        raise ValueError("section length mismatch")
    return decoded, end


def _entry_bytes(data: bytes, offset: int, length: int, blocks: int) -> bytes:
    if offset < 0 or offset + blocks * 2 > len(data):
        raise ValueError("truncated BIG entry block table")
    sizes = struct.unpack_from(f"<{blocks}H", data, offset)
    position = offset + blocks * 2
    remaining = length
    result = bytearray()
    for packed_size in sizes:
        take = min(BLOCK_SIZE, remaining)
        disk_size = BLOCK_SIZE if packed_size == 0 else packed_size
        if position + disk_size > len(data):
            raise ValueError("truncated BIG entry payload")
        packed = data[position : position + disk_size]
        position += disk_size
        decoded = packed if packed_size == 0 else zlib.decompress(packed)
        if len(decoded) < take:
            raise ValueError("short BIG entry block")
        result.extend(decoded[:take])
        remaining -= take
    if remaining:
        raise ValueError("insufficient BIG entry blocks")
    return bytes(result)


def _independent_archive(path: Path, name: str) -> dict[str, Any]:
    data = path.read_bytes()
    if len(data) < 16:
        raise ValueError("truncated BIG header")
    magic, count, index_offset, list_offset = struct.unpack_from("<IIII", data)
    if magic != BIG_MAGIC:
        raise ValueError("bad BIG magic")
    index, _ = _read_section(data, index_offset)
    if len(index) != count * 16:
        raise ValueError("bad BIG index length")
    rows = [struct.unpack_from("<IIII", index, i * 16) for i in range(count)]
    ids = [row[0] for row in rows]
    if ids != sorted(ids) or len(set(ids)) != count:
        raise ValueError("BIG index IDs are not unique and sorted")
    _dirs, file_list_offset = _read_section(data, list_offset)
    file_list, _ = _read_section(data, file_list_offset)
    names = [
        line for line in file_list.replace(b"\r\n", b"\n").split(b"\n")[1:] if line
    ]
    if len(names) != count:
        raise ValueError("BIG filename count mismatch")
    computed = []
    for raw in names:
        try:
            decoded = raw.decode("utf-8")
        except UnicodeDecodeError as error:
            raise ValueError("item filename list is not UTF-8") from error
        computed.append((normalize(decoded), archive_file_id_bytes(raw)))
    if len({file_id for _path, file_id in computed}) != count or {
        file_id for _path, file_id in computed
    } != set(ids):
        raise ValueError("filename/FileId bijection failed")
    by_id = {row[0]: (ordinal, row) for ordinal, row in enumerate(rows)}
    by_path: dict[str, dict[str, Any]] = {}
    digest_rows = []
    for virtual_path, file_id in computed:
        if virtual_path in by_path:
            raise ValueError(f"duplicate normalized path {virtual_path!r}")
        ordinal, (_id, offset, length, blocks) = by_id[file_id]
        raw = _entry_bytes(data, offset, length, blocks)
        record = {
            "archive": name,
            "virtual_path": virtual_path,
            "file_id": f"0x{file_id:08x}",
            "archive_entry_ordinal": ordinal,
            "source_img_sha256": sha256_bytes(raw),
            "raw": raw,
        }
        by_path[virtual_path] = record
        digest_rows.append(
            [virtual_path, record["file_id"], record["source_img_sha256"]]
        )
    canonical = json.dumps(
        sorted(digest_rows), ensure_ascii=False, separators=(",", ":")
    ).encode()
    return {
        "archive": name,
        "big_sha256": sha256_bytes(data),
        "entry_count": count,
        "filename_list_sha256": sha256_bytes(file_list),
        "path_file_id_content_sha256": sha256_bytes(canonical),
        "by_path": by_path,
    }


def _item_archive_order(config: bytes) -> list[str]:
    section = ""
    base: list[str] = []
    patches: list[str] = []
    for raw in config.replace(b"\r\n", b"\n").split(b"\n"):
        line = raw.strip()
        if line.startswith(b"[") and line.endswith(b"]"):
            section = line[1:-1].decode("ascii").casefold()
        elif b"=" in line and section in {"file", "patch"}:
            stem = Path(line.split(b"=", 1)[1].strip().decode("ascii")).stem.casefold()
            if section == "file" and stem == "item":
                base.append(stem)
            elif section == "patch" and stem.startswith("item"):
                patches.append(stem)
    return base + patches


def audit_source_provenance(
    source_root: Path,
    source_lock: dict[str, Any],
    failures: list[dict[str, str]],
    independent_decoder: Path | None = None,
) -> None:
    config_record = source_lock.get("source_config", {})
    config_path = source_root / config_record.get("path", "")
    try:
        config = config_path.read_bytes()
    except OSError as error:
        add_failure(failures, "deep_source_config", str(error))
        return
    if sha256_bytes(config) != config_record.get("sha256"):
        add_failure(failures, "deep_source_config", "config SHA-256 differs")
    order = _item_archive_order(config)
    if order != EXPECTED_ARCHIVE_ORDER:
        add_failure(
            failures, "deep_archive_order", f"unexpected canonical order {order}"
        )
    if order != source_lock.get("archive_overlay_order_low_to_high"):
        add_failure(failures, "deep_archive_order", f"got {order}")

    locked_archives = _unique_rows(
        source_lock.get("archives"), "archive", "deep_archive_lock", failures
    )
    if set(locked_archives) != set(EXPECTED_ARCHIVE_ORDER):
        add_failure(failures, "deep_archive_lock", "archive set differs")
    archives = []
    for name in order:
        locked = locked_archives.get(name)
        if locked is None:
            add_failure(failures, "deep_archive_lock", f"missing {name}")
            continue
        expected_path = f"仙侣奇缘2/{name}.big"
        if locked.get("path") != expected_path:
            add_failure(failures, "deep_archive_lock", f"{name}: unexpected path")
            continue
        try:
            actual = _independent_archive(source_root / locked["path"], name)
        except (OSError, ValueError, zlib.error, struct.error) as error:
            add_failure(failures, "deep_archive_parse", f"{name}: {error}")
            continue
        for field in (
            "big_sha256",
            "entry_count",
            "filename_list_sha256",
            "path_file_id_content_sha256",
        ):
            if actual.get(field) != locked.get(field):
                add_failure(failures, "deep_archive_provenance", f"{name}: {field}")
        archives.append(actual)

    overlay: dict[str, dict[str, Any]] = {}
    collisions = []
    for archive in archives:
        for virtual_path in sorted(archive["by_path"]):
            winner = archive["by_path"][virtual_path]
            shadowed = overlay.get(virtual_path)
            if shadowed is not None:
                collisions.append(
                    {
                        "virtual_path": virtual_path,
                        "shadowed_archive": shadowed["archive"],
                        "shadowed_file_id": shadowed["file_id"],
                        "shadowed_sha256": shadowed["source_img_sha256"],
                        "winner_archive": winner["archive"],
                        "winner_file_id": winner["file_id"],
                        "winner_sha256": winner["source_img_sha256"],
                        "content_changed": shadowed["source_img_sha256"]
                        != winner["source_img_sha256"],
                    }
                )
            overlay[virtual_path] = winner
    if collisions != source_lock.get("overlay", {}).get("collisions"):
        add_failure(failures, "deep_overlay_collisions", "collision contract differs")
    locked_overlay = source_lock.get("overlay", {})
    if locked_overlay.get("unique_path_count") != len(overlay):
        add_failure(failures, "deep_overlay_counts", "unique path count differs")
    if locked_overlay.get("collision_count") != len(collisions):
        add_failure(failures, "deep_overlay_counts", "collision count differs")
    if locked_overlay.get("content_changing_collision_count") != sum(
        row["content_changed"] for row in collisions
    ):
        add_failure(
            failures, "deep_overlay_counts", "content-changing collision count differs"
        )

    decoder_path = independent_decoder or source_root / "img_decode.py"
    decoder_path = decoder_path.resolve()
    spec = importlib.util.spec_from_file_location(
        "independent_img_decode", decoder_path
    )
    if spec is None or spec.loader is None:
        add_failure(failures, "deep_decoder_import", str(decoder_path))
        return
    decoder = importlib.util.module_from_spec(spec)
    # Dataclasses and other runtime type helpers resolve the defining module
    # through sys.modules while the module body is executing. Register the
    # independent decoder before exec_module so Python 3.12+ does not abort
    # the audit before a structured report can be written.
    sys.modules[spec.name] = decoder
    try:
        spec.loader.exec_module(decoder)
    except Exception as error:
        add_failure(failures, "deep_decoder_import", str(error))
        return
    if not callable(getattr(decoder, "ImgFile", None)):
        add_failure(
            failures,
            "deep_decoder_import",
            f"{decoder_path}: required ImgFile decoder is absent",
        )
        return

    with tempfile.TemporaryDirectory(prefix="xlqy-item-source-audit-") as temporary:
        image_path = Path(temporary) / "source.img"
        for locked in source_lock.get("inventory_visuals", []):
            visual_id = locked.get("id", "")
            selected = overlay.get(normalize(locked.get("virtual_path", "")))
            if selected is None:
                add_failure(failures, "deep_source_visual", f"{visual_id}: absent")
                continue
            for field in (
                "archive",
                "file_id",
                "archive_entry_ordinal",
                "source_img_sha256",
            ):
                if selected.get(field) != locked.get(field):
                    add_failure(failures, "deep_source_visual", f"{visual_id}: {field}")
            try:
                image_path.write_bytes(selected["raw"])
                image = decoder.ImgFile(image_path).decode_frame(0)
                source_pixels = pixel_sha256(image)
            except (OSError, ValueError, IndexError, struct.error) as error:
                add_failure(failures, "deep_source_decode", f"{visual_id}: {error}")
                continue
            if source_pixels != locked.get("source_pixel_sha256"):
                add_failure(failures, "deep_source_pixels", visual_id)
            if image.size != (locked.get("width"), locked.get("height")):
                add_failure(failures, "deep_source_dimensions", visual_id)

    for row in source_lock.get("missing_inventory_visuals", []):
        path = normalize(row.get("virtual_path", ""))
        if path in overlay:
            add_failure(failures, "deep_missing_present", row.get("id", ""))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--catalogue", type=Path, required=True)
    parser.add_argument("--source-lock", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--registry", type=Path, required=True)
    parser.add_argument("--assets", type=Path, required=True)
    parser.add_argument("--source-root", type=Path)
    parser.add_argument(
        "--independent-decoder",
        type=Path,
        help="independent legacy IMG decoder (defaults to SOURCE_ROOT/img_decode.py)",
    )
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()

    catalogue_bytes = args.catalogue.read_bytes()
    source_lock_bytes = args.source_lock.read_bytes()
    report = audit_mapping(
        strict_json_loads(catalogue_bytes.decode("utf-8"), "catalogue"),
        sha256_bytes(catalogue_bytes),
        strict_json_loads(source_lock_bytes.decode("utf-8"), "source lock"),
        sha256_bytes(source_lock_bytes),
        strict_json_loads(args.manifest.read_text(encoding="utf-8"), "manifest"),
        load_registry_declaration(args.registry),
        args.assets.resolve(),
        args.source_root,
        args.independent_decoder,
    )
    rendered = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(rendered, encoding="utf-8")
    print(rendered, end="")
    raise SystemExit(0 if report["passed"] else 1)


if __name__ == "__main__":
    main()
