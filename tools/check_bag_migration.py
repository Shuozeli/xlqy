"""Read-only geometry check on an offline SQLite backup. Prints counts only."""

import argparse
import json
import sqlite3
from collections import Counter
from contextlib import closing
from pathlib import Path

CAPACITY = 1000
OLD_CAPACITY = 200
STORE_CAPACITY = 2000
OLD_STORE_CAPACITY = 64


def unpack_pages(directory, capacity):
    if not isinstance(directory, dict) or set(directory) != {"capacity", "pages"}:
        raise ValueError
    pages = directory["pages"]
    if type(directory["capacity"]) is not int or directory["capacity"] != capacity or not isinstance(pages, list):
        raise ValueError
    cells = [None] * capacity
    seen = set()
    for page in pages:
        if not isinstance(page, list) or len(page) != 3:
            raise ValueError
        index, bits, items = page
        if type(index) is not int or not 0 <= index < capacity // 40 or index in seen:
            raise ValueError
        seen.add(index)
        if type(bits) is not int or not 0 < bits < 1 << 40:
            raise ValueError
        if not isinstance(items, list) or len(items) != bin(bits).count("1"):
            raise ValueError
        for item in items:
            if not isinstance(item, dict):
                raise ValueError
            cells[index * 40 + (bits & -bits).bit_length() - 1] = item
            bits &= bits - 1
    return cells


def read_slots(raw):
    record = json.loads(raw)
    version = 0
    if not isinstance(record, dict):
        raise ValueError
    if "format" in record or "version" in record:
        version = record.get("version")
        if record.get("format") != "xlqy3-player" or type(version) is not int or not 1 <= version <= 15:
            raise ValueError
        record = record["player"]
    inventory = record["inventory"]
    bag = inventory["bag"]
    # The oldest saves predate storage and use the empty default on decode.
    store = inventory.get("store", [])
    if version == 15:
        bag = unpack_pages(bag, CAPACITY)
        store = unpack_pages(store, STORE_CAPACITY)
    for cells in (bag, store):
        if not isinstance(cells, list) or any(item is not None and not isinstance(item, dict) for item in cells):
            raise ValueError
    return bag, store, "store" in inventory, version


def inspect_backup(path):
    counts = Counter()
    path = path.resolve(strict=True)
    # A standalone SQLite backup may retain the WAL header. immutable=1
    # avoids creating sidecars on a read-only volume, but ignores hot journals.
    # Only inspect an offline, self-contained image, never a live database.
    for suffix in ("-wal", "-journal"):
        try:
            if path.with_name(path.name + suffix).stat().st_size:
                raise ValueError
        except FileNotFoundError:
            pass
    uri = path.as_uri() + "?mode=ro&immutable=1"
    with closing(sqlite3.connect(uri, uri=True)) as db:
        db.execute("PRAGMA query_only=ON")
        db.execute("BEGIN")
        if db.execute("PRAGMA quick_check").fetchall() != [("ok",)]:
            raise ValueError
        for raw, deleted in db.execute("SELECT data, deleted FROM characters"):
            counts["deleted" if deleted else "active"] += 1
            try:
                bag, store, has_store, version = read_slots(raw)
            except (KeyError, TypeError, ValueError, RecursionError):
                counts["invalid"] += 1
                continue
            counts["paged" if version == 15 else "dense"] += 1
            length = len(bag)
            if length > CAPACITY:
                counts["oversized"] += 1
            elif length == CAPACITY:
                counts["expanded"] += 1
            elif length in (40, OLD_CAPACITY):
                counts["legacy"] += 1
            else:
                counts["unexpected_length"] += 1
            if not has_store:
                counts["store_missing"] += 1
            elif len(store) == STORE_CAPACITY:
                counts["store_expanded"] += 1
            elif len(store) == OLD_STORE_CAPACITY:
                counts["store_legacy"] += 1
            elif len(store) > STORE_CAPACITY:
                counts["store_oversized"] += 1
            else:
                counts["store_unexpected_length"] += 1
            counts["occupied_above_64"] += sum(item is not None for item in store[OLD_STORE_CAPACITY:])
            if length > OLD_CAPACITY or len(store) > OLD_STORE_CAPACITY:
                counts["too_long_for_old_server"] += 1
            counts["occupied_above_200"] += sum(item is not None for item in bag[OLD_CAPACITY:])
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("backup", type=Path)
    parser.add_argument("--before-upgrade", action="store_true",
                        help="also fail if a bag exceeds 200 or a warehouse exceeds 64 slots")
    parser.add_argument("--before-paging", action="store_true",
                        help="also fail if the backup already contains v15 pages")
    args = parser.parse_args()
    try:
        counts = inspect_backup(args.backup)
    except (OSError, sqlite3.Error, ValueError):
        print("Cannot verify backup. Use an offline SQLite backup without pending journals. Check its path, integrity and schema.")
        return 2
    for key in ("active", "deleted", "dense", "paged", "legacy", "expanded", "occupied_above_200",
                "store_legacy", "store_expanded", "store_missing", "occupied_above_64",
                "store_unexpected_length", "store_oversized", "too_long_for_old_server",
                "unexpected_length", "oversized", "invalid"):
        print(f"{key}={counts[key]}")
    if any(counts[key] for key in ("unexpected_length", "oversized", "invalid",
                                   "store_unexpected_length", "store_oversized")):
        return 1
    if args.before_paging and counts["paged"]:
        return 1
    if args.before_upgrade and counts["too_long_for_old_server"]:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
