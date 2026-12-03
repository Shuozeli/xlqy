#!/usr/bin/env python3
"""Fail when the engine (`server/engine/*`) depends on or names the game.

Rules (docs/design/engine-framework.md §3):
- no engine crate depends on a `server/crates/*` path or on an `xlqy*` crate;
- no engine source or manifest mentions the game (`xlqy`, 仙侣);
- every engine crate is `publish = false` until the engine is named;
- the example games (`server/examples/*`) obey the same rules: they prove
  the engine works without XLQY, so they may depend on engine crates only.

Usage: check_engine_boundary.py [repository root]. Exit status 1 lists the
violations.
"""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

GAME_NAME = re.compile(r"xlqy|仙侣", re.IGNORECASE)


def violations(root: Path) -> list[str]:
    found: list[str] = []
    for tree in ("engine", "examples"):
        found += tree_violations(root, root / "server" / tree)
    return found


def tree_violations(root: Path, engine: Path) -> list[str]:
    found: list[str] = []
    allowed = (root / "server" / "engine").resolve()
    for manifest in sorted(engine.glob("*/Cargo.toml")):
        crate = manifest.parent.relative_to(root)
        data = tomllib.loads(manifest.read_text(encoding="utf-8"))
        if data.get("package", {}).get("publish") is not False:
            found.append(f"{crate}: missing `publish = false`")
        for section in ("dependencies", "dev-dependencies", "build-dependencies"):
            for name, spec in data.get(section, {}).items():
                path = spec.get("path", "") if isinstance(spec, dict) else ""
                if name.startswith("xlqy") or "crates/" in path or not (
                    not path or (manifest.parent / path).resolve().is_relative_to(allowed)
                ):
                    found.append(f"{crate}: {section}.{name} reaches outside the engine")
    if not engine.is_dir():
        return found
    for path in sorted(engine.rglob("*")):
        if path.is_file() and path.suffix in {".rs", ".toml", ".md"} and "target" not in path.parts:
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if GAME_NAME.search(line):
                    found.append(f"{path.relative_to(root)}:{number}: names the game")
    return found


def main() -> int:
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1]
    found = violations(root)
    for line in found:
        print(line)
    return 1 if found else 0


if __name__ == "__main__":
    raise SystemExit(main())
