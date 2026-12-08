"""Read-only collection from the game host over SSH.

Two remote commands, both read-only:

* the server's journal, filtered to the lines `activity.parse_line` knows,
  resumed from the last journald cursor (or a `--since` time for a backfill);
* one `sqlite3 -readonly` query of the save's `characters` table and the
  account count. It never selects password columns.

`run` is injectable so tests never open a connection.
"""

from __future__ import annotations

import json
import shlex
import subprocess
from collections.abc import Callable, Sequence

from .activity import REMOTE_GREP, Event, parse_line
from .store import Character, Store

Runner = Callable[[Sequence[str]], str]

_CURSOR_PREFIX = "-- cursor: "
_CHARACTERS_SQL = """
SELECT account, name, deleted,
  json_extract(data, '$.player.level') AS level,
  json_extract(data, '$.player.profession') AS profession,
  json_extract(data, '$.player.asc_class') AS asc_class,
  json_extract(data, '$.player.online_time_secs') AS online_secs,
  json_extract(data, '$.saved_at_unix_ms') AS saved_at_ms,
  json_extract(data, '$.player.map') AS map
FROM characters
""".strip()
_ACCOUNTS_SQL = "SELECT count(*) AS accounts FROM accounts"


def ssh_runner(ssh: Sequence[str], timeout_s: int = 120) -> Runner:
    """Run one remote shell command through `ssh` (a command prefix)."""

    def run(remote: Sequence[str]) -> str:
        command = " ".join(remote)
        done = subprocess.run([*ssh, command], capture_output=True, text=True, timeout=timeout_s)
        if done.returncode != 0:
            raise RuntimeError(f"remote command failed ({done.returncode}): {done.stderr.strip()[:300]}")
        return done.stdout

    return run


def journal_command(unit: str, cursor: str | None, since: str | None, until: str | None) -> list[str]:
    """A remote shell pipeline; every argument is quoted for the remote shell."""
    args = ["journalctl", "-u", unit, "--utc", "-o", "cat", "--no-pager", "--show-cursor"]
    if cursor:
        args.append(f"--after-cursor={cursor}")
    elif since:
        args.append(f"--since={since}")
    if until:
        args.append(f"--until={until}")
    pattern = f"{REMOTE_GREP}|^{_CURSOR_PREFIX}"
    return [shlex.join(args), "|", "grep", "-E", shlex.quote(pattern), "||", "true"]


def split_journal(text: str) -> tuple[list[Event], str | None]:
    events, cursor = [], None
    for line in text.splitlines():
        if line.startswith(_CURSOR_PREFIX):
            cursor = line[len(_CURSOR_PREFIX):].strip()
            continue
        event = parse_line(line)
        if event is not None:
            events.append(event)
    return events, cursor


def ingest(store: Store, run: Runner, source: str, unit: str, now_ms: int,
           since: str | None = None, until: str | None = None) -> int:
    """Fetch new journal lines for `source`; returns the number of new events.

    With `since` (a backfill) the saved cursor is ignored; a bounded backfill
    (`until`) never moves the cursor, so it cannot skip live lines.
    """
    cursor = None if since else store.cursor(source)
    if cursor is None and since is None:
        raise ValueError(f"source {source!r} has no cursor yet: give --since for the first run")
    events, next_cursor = split_journal(run(journal_command(unit, cursor, since, until)))
    added = store.add_events(source, events)
    if next_cursor and until is None:
        store.set_cursor(source, next_cursor, now_ms)
    return added


def snapshot(store: Store, run: Runner, save_path: str, now_ms: int) -> int:
    """Replace the character snapshot from the live save (read-only)."""
    base = ["sqlite3", "-readonly", "-json", shlex.quote(save_path)]
    rows = json.loads(run([*base, shlex.quote(_CHARACTERS_SQL)]) or "[]")
    accounts = json.loads(run([*base, shlex.quote(_ACCOUNTS_SQL)]) or "[]")
    store.replace_characters([
        Character(
            account=str(r["account"]), name=str(r["name"]), deleted=bool(r["deleted"]),
            level=_int(r.get("level")), profession=str(r.get("profession") or ""),
            asc_class=str(r.get("asc_class") or ""), online_secs=_int(r.get("online_secs")),
            saved_at_ms=_int(r.get("saved_at_ms")), map=str(r.get("map") or ""),
        )
        for r in rows
    ])
    if accounts:
        store.set_meta("accounts_total", str(int(accounts[0]["accounts"])))
    store.set_meta("snapshot_ms", str(now_ms))
    return len(rows)


def _int(value: object) -> int | None:
    return None if value is None else int(value)
