"""Translation coverage per domain (docs/design/i18n-english.md §3.5).

Compares the source catalogs `data/i18n/source/units.<domain>.json`
(written by inventory.py) with the translations `data/i18n/<locale>/<domain>.json`:

- translated: an entry whose key exists and whose `source_sha256` matches
- stale: the key exists but its source changed (the game shows Chinese)
- orphan: an entry whose key no longer exists in the source
- missing: source units without an entry

    uv run tools/i18n/status.py [--locale en]

Exit status 1 when a declaration is unreadable (the build would refuse it too).
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from i18n_common import read_json  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]


def coverage(units: dict[str, str], entries: dict[str, str]) -> dict[str, int]:
    """`units`/`entries`: key -> source_sha256."""
    translated = sum(1 for key, digest in entries.items() if units.get(key) == digest)
    stale = sum(1 for key, digest in entries.items() if key in units and units[key] != digest)
    orphan = sum(1 for key in entries if key not in units)
    return {
        "units": len(units),
        "translated": translated,
        "stale": stale,
        "orphan": orphan,
        "missing": len(units) - translated - stale,
    }


def load_units(path: Path) -> dict[str, str]:
    document = read_json(path)
    return {unit["key"]: unit["source_sha256"] for unit in document["units"]}


def load_entries(path: Path) -> dict[str, str]:
    if not path.exists():
        return {}
    document = read_json(path)
    return {entry["key"]: entry["source_sha256"] for entry in document["entries"]}


def report(root: Path, locale: str) -> list[tuple[str, dict[str, int]]]:
    rows = []
    for path in sorted((root / "data/i18n/source").glob("units.*.json")):
        domain = path.name[len("units."):-len(".json")]
        rows.append((domain, coverage(load_units(path), load_entries(root / "data/i18n" / locale / f"{domain}.json"))))
    return rows


def render(rows: list[tuple[str, dict[str, int]]]) -> str:
    lines = [f"{'domain':24} {'units':>7} {'done':>6} {'stale':>6} {'orphan':>6} {'missing':>7} {'coverage':>8}"]
    total = {"units": 0, "translated": 0, "stale": 0, "orphan": 0, "missing": 0}
    for domain, row in rows + [("TOTAL", total)]:
        if domain != "TOTAL":
            for key in total:
                total[key] += row[key]
        percent = 100.0 * row["translated"] / row["units"] if row["units"] else 0.0
        lines.append(
            f"{domain:24} {row['units']:>7} {row['translated']:>6} {row['stale']:>6} "
            f"{row['orphan']:>6} {row['missing']:>7} {percent:>7.2f}%"
        )
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--locale", default="en")
    args = parser.parse_args(argv)
    try:
        rows = report(ROOT, args.locale)
    except (KeyError, ValueError) as error:
        print(f"unreadable i18n declaration: {error}", file=sys.stderr)
        return 1
    print(render(rows), end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
