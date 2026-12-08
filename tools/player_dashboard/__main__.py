"""Command line: `python3 -m player_dashboard <command>` (run from `tools/`).

  ingest    fetch new journal lines for one source (resume from its cursor,
            or `--since` for the first run or a bounded backfill)
  snapshot  copy the character list from the live save (read-only)
  render    write `<out>/index.html`
  update    ingest + snapshot + render; a failed fetch is shown on the page

`--ssh` is the SSH command prefix for the game host, e.g. `ssh game-host`.
"""

from __future__ import annotations

import argparse
import os
import shlex
import sys
import time
from pathlib import Path

from . import collect
from .render import render_page
from .store import Store


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="player_dashboard")
    sub = parser.add_subparsers(dest="command", required=True)

    def common(p: argparse.ArgumentParser) -> None:
        p.add_argument("--db", required=True, type=Path, help="local history (SQLite)")

    def remote(p: argparse.ArgumentParser) -> None:
        p.add_argument("--ssh", required=True, help="SSH command prefix for the game host")

    p = sub.add_parser("ingest"); common(p); remote(p)
    p.add_argument("--source", required=True, help="name for this host's journal, e.g. 'live'")
    p.add_argument("--unit", default="xlqy-server")
    p.add_argument("--since", help="journalctl --since (UTC), for the first run or a backfill")
    p.add_argument("--until", help="journalctl --until (UTC); a bounded backfill keeps the cursor")

    p = sub.add_parser("snapshot"); common(p); remote(p)
    p.add_argument("--save", default="/var/lib/xlqy/save.sqlite3")

    p = sub.add_parser("render"); common(p)
    p.add_argument("--out", required=True, type=Path)
    p.add_argument("--tz-hours", type=int, default=8)

    p = sub.add_parser("update"); common(p); remote(p)
    p.add_argument("--source", required=True)
    p.add_argument("--unit", default="xlqy-server")
    p.add_argument("--save", default="/var/lib/xlqy/save.sqlite3")
    p.add_argument("--out", required=True, type=Path)
    p.add_argument("--tz-hours", type=int, default=8)

    args = parser.parse_args(argv)
    args.db.parent.mkdir(parents=True, exist_ok=True)
    store = Store(args.db)
    try:
        now_ms = int(time.time() * 1000)
        if args.command == "ingest":
            run = collect.ssh_runner(shlex.split(args.ssh))
            added = collect.ingest(store, run, args.source, args.unit, now_ms, args.since, args.until)
            print(f"{args.source}: {added} new events")
        elif args.command == "snapshot":
            count = collect.snapshot(store, collect.ssh_runner(shlex.split(args.ssh)), args.save, now_ms)
            print(f"{count} characters")
        elif args.command == "render":
            write_page(store, args.out, now_ms, args.tz_hours)
        else:
            run = collect.ssh_runner(shlex.split(args.ssh))
            try:
                collect.ingest(store, run, args.source, args.unit, now_ms)
                store.set_meta("ingest_ok_ms", str(now_ms))
                collect.snapshot(store, run, args.save, now_ms)
                store.set_meta("last_error", "")
            except Exception as error:  # noqa: BLE001 - shown on the page, then re-raised as the exit code
                store.set_meta("last_error", f"{type(error).__name__}: {error}")
                write_page(store, args.out, now_ms, args.tz_hours)
                print(f"update failed: {error}", file=sys.stderr)
                return 1
            write_page(store, args.out, now_ms, args.tz_hours)
        return 0
    finally:
        store.close()


def write_page(store: Store, out: Path, now_ms: int, tz_hours: int) -> None:
    meta = {key: store.meta(key) or "" for key in ("ingest_ok_ms", "snapshot_ms", "accounts_total", "last_error")}
    page = render_page(store.events(), store.characters(), {k: v for k, v in meta.items() if v}, now_ms, tz_hours)
    out.mkdir(parents=True, exist_ok=True)
    temp = out / ".index.html.tmp"
    temp.write_text(page, encoding="utf-8")
    os.replace(temp, out / "index.html")


if __name__ == "__main__":
    sys.exit(main())
