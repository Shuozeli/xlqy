"""Versioned local asset declarations; legacy maps are only accepted by migrate."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import tempfile
from pathlib import Path

FORMAT = "xlqy-asset-registry"
VERSION = 1


def _unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate registry field or asset ID: {key}")
        result[key] = value
    return result


def _entries(value):
    if not isinstance(value, dict) or not value:
        raise ValueError("registry entries must be a nonempty string-to-string map")
    for key, path in value.items():
        if not isinstance(key, str) or not key or not isinstance(path, str) or not path:
            raise ValueError("registry entries require nonempty string IDs and paths")
        if "\\" in path or path.startswith("/") or any(part in ("", ".", "..") for part in path.split("/")):
            raise ValueError(f"unsafe asset path for {key}: {path}")
    return value


def decode(raw: str) -> dict[str, str]:
    envelope = json.loads(raw, object_pairs_hook=_unique)
    if not isinstance(envelope, dict) or set(envelope) != {"format", "schema_version", "entries"}:
        raise ValueError("expected versioned asset registry envelope; migrate legacy maps offline")
    if envelope["format"] != FORMAT or type(envelope["schema_version"]) is not int or envelope["schema_version"] != VERSION:
        raise ValueError("unsupported asset registry format or schema version")
    return _entries(envelope["entries"])


def load(path: Path) -> dict[str, str]:
    return decode(path.read_text(encoding="utf-8"))


def migrate(raw: str) -> str:
    entries = _entries(json.loads(raw, object_pairs_hook=_unique))
    result = json.dumps({"format": FORMAT, "schema_version": VERSION, "entries": entries},
                        ensure_ascii=False, separators=(",", ":")) + "\n"
    if decode(result) != entries:
        raise ValueError("migration changed the asset mapping")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("--output", type=Path, required=True, help="new declaration; must not already exist")
    parser.add_argument("--install", action="store_true", help="atomically replace input, retaining its source beside output")
    args = parser.parse_args()
    raw = args.input.read_bytes()
    rendered = migrate(raw.decode("utf-8")).encode("utf-8")
    # Exclusive creation: never overwrite a registry or prior receipt accidentally.
    with args.output.open("xb") as destination:
        destination.write(rendered)
    if args.install:
        if args.input.is_symlink() or args.input.read_bytes() != raw:
            raise ValueError("refusing to replace a symlink or concurrently changed registry")
        with args.output.with_name(args.output.name + ".source").open("xb") as backup:
            backup.write(raw)
        with tempfile.NamedTemporaryFile(dir=args.input.parent, prefix=".registry-migrate-", delete=False) as temporary:
            temporary.write(rendered)
            temporary.flush()
            os.fsync(temporary.fileno())
        staged = Path(temporary.name)
        try:
            staged.chmod(args.input.stat().st_mode & 0o777)
            if args.input.read_bytes() != raw:
                raise ValueError("registry changed during migration")
            os.replace(staged, args.input)
        finally:
            staged.unlink(missing_ok=True)
    print(json.dumps({"entries": len(decode(rendered.decode("utf-8"))),
                      "source_sha256": hashlib.sha256(raw).hexdigest(),
                      "output_sha256": hashlib.sha256(rendered).hexdigest(),
                      "mapping_unchanged": True, "installed": args.install}))


if __name__ == "__main__":
    main()
