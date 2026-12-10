#!/usr/bin/env python3
"""Check the boundary between the game and its engine.

The engine lives in its own repository, Shuozeli/realmkit (stage 7 of
docs/design/engine-framework.md); its CI keeps it free of any game. Here:
- every `engine-*` dependency (server and clients) comes from that
  repository by git, all at one commit, so server and clients always speak
  the same engine protocol;
- inside the game, the world (`world.rs`, `world/`) does not name the session
  layer (`crate::session`) outside test code: sessions use the world, never
  the other way round (§3, stage 3 completion);
- the gameplay framework (`server/kit/*`, docs/design/kit-capabilities.md)
  knows no game: its manifests depend on no game crate (`xlqy*`) and its
  sources never name the game.

Usage: check_engine_boundary.py [repository root]. Exit status 1 lists the
violations.
"""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

ENGINE_REPOSITORY = "https://github.com/Shuozeli/realmkit"
SESSION_PATH = re.compile(r"\bcrate::session\b")
TEST_FILE = re.compile(r"(^|_)tests?\.rs$")
MANIFEST_TREES = ("server", "client", "dist", "launcher", "desktop", "mobile")


def violations(root: Path) -> list[str]:
    found = engine_dependency_violations(root)
    found += world_layer_violations(root, root / "server" / "crates" / "server" / "src")
    found += kit_violations(root)
    return found


GAME_NAME = re.compile(r"xlqy", re.IGNORECASE)


def kit_violations(root: Path) -> list[str]:
    """The gameplay framework crates under `server/kit/` stay game-free."""
    found: list[str] = []
    kit = root / "server" / "kit"
    if not kit.is_dir():
        return found
    for manifest in sorted(kit.rglob("Cargo.toml")):
        if "target" in manifest.relative_to(root).parts:
            continue
        data = tomllib.loads(manifest.read_text(encoding="utf-8"))
        for section in ("dependencies", "dev-dependencies", "build-dependencies"):
            for name in data.get(section, {}):
                if GAME_NAME.search(name):
                    found.append(f"{manifest.relative_to(root)}: kit crate depends on the game crate {name}")
    for source in sorted(kit.rglob("*.rs")):
        if "target" in source.relative_to(root).parts:
            continue
        for number, line in enumerate(source.read_text(encoding="utf-8").splitlines(), 1):
            if GAME_NAME.search(line):
                found.append(f"{source.relative_to(root)}:{number}: kit source names the game")
    return found


def manifests(root: Path) -> list[Path]:
    found: list[Path] = []
    for tree in MANIFEST_TREES:
        base = root / tree
        if base.is_dir():
            found += [
                path
                for path in sorted(base.rglob("Cargo.toml"))
                if "target" not in path.relative_to(root).parts
                and "node_modules" not in path.relative_to(root).parts
            ]
    return found


def engine_dependency_violations(root: Path) -> list[str]:
    found: list[str] = []
    revisions: dict[str, list[str]] = {}
    for manifest in manifests(root):
        data = tomllib.loads(manifest.read_text(encoding="utf-8"))
        relative = manifest.relative_to(root)
        sections = [data.get(name, {}) for name in ("dependencies", "dev-dependencies", "build-dependencies")]
        sections.append(data.get("workspace", {}).get("dependencies", {}))
        for section in sections:
            for name, spec in section.items():
                if not name.startswith("engine-"):
                    continue
                if not isinstance(spec, dict) or spec.get("git") != ENGINE_REPOSITORY or "rev" not in spec:
                    found.append(f"{relative}: {name} must come from {ENGINE_REPOSITORY} at a pinned rev")
                    continue
                revisions.setdefault(spec["rev"], []).append(f"{relative}:{name}")
    if len(revisions) > 1:
        listing = "; ".join(f"{rev} ({', '.join(users)})" for rev, users in sorted(revisions.items()))
        found.append(f"engine crates are pinned at different revs: {listing}")
    return found


def without_test_modules(lines: list[str]) -> list[tuple[int, str]]:
    """The numbered lines outside `#[cfg(test)] mod name { ... }` blocks."""
    kept: list[tuple[int, str]] = []
    skip_until: str | None = None
    pending_cfg_test = False
    for number, line in enumerate(lines, 1):
        if skip_until is not None:
            if line == skip_until:
                skip_until = None
            continue
        stripped = line.strip()
        if pending_cfg_test and re.match(r"(pub(\([a-z]+\))? )?mod \w+ \{$", stripped):
            indent = line[: len(line) - len(line.lstrip())]
            skip_until = indent + "}"
            pending_cfg_test = False
            continue
        pending_cfg_test = stripped == "#[cfg(test)]"
        kept.append((number, line))
    return kept


def world_layer_violations(root: Path, src: Path) -> list[str]:
    found: list[str] = []
    files = [src / "world.rs"] + sorted((src / "world").rglob("*.rs")) if src.is_dir() else []
    for path in files:
        relative = path.relative_to(src)
        if not path.is_file() or TEST_FILE.search(path.name) or "tests" in relative.parts:
            continue
        lines = path.read_text(encoding="utf-8").splitlines()
        for number, line in without_test_modules(lines):
            if SESSION_PATH.search(line) and not line.lstrip().startswith("//"):
                found.append(f"{path.relative_to(root)}:{number}: the world names the session layer")
    return found


def main() -> int:
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1]
    found = violations(root)
    for line in found:
        print(line)
    return 1 if found else 0


if __name__ == "__main__":
    raise SystemExit(main())
