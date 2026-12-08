"""Player activity from the game server's log: events, sessions, figures.

Pure functions over the server's `tracing` lines at info level, as written by
`server/crates/server/src/ws.rs`, `ws/session_handler.rs` and `session.rs`.
No I/O happens here.

A session runs from a character's first ``[ws] 'name' in 'map'`` line to the
line that ends its connection (saved, left, taken over, saving for a restart,
offline trust expired). A server start ends every open session at the last
event the old process logged; another character of the same account entering
ends the previous one.
"""

from __future__ import annotations

import re
from collections import Counter
from dataclasses import dataclass, field
from datetime import date, datetime, timedelta, timezone

HOUR_MS = 3_600_000
DAY_MS = 24 * HOUR_MS
_EPOCH = datetime(1970, 1, 1, tzinfo=timezone.utc)

_ANSI = re.compile(r"\x1b\[[0-9;]*m")
_HEAD = re.compile(
    r"(?P<ts>\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?)Z\s+"
    r"(?:TRACE|DEBUG|INFO|WARN|ERROR)\s+\S+?:\s(?P<msg>.*)$"
)
_RULES = (
    ("enter", re.compile(r"\[ws\] '(?P<character>.+)' in '(?P<detail>.*)'")),
    ("save", re.compile(r"\[ws\] '(?P<character>.+)' saved")),
    ("leave", re.compile(r"\[ws\] '(?P<character>.+)' left: (?P<detail>.*)")),
    ("takeover", re.compile(r"\[ws\] '(?P<character>.+)' taken over by a newer login")),
    ("restart_save", re.compile(r"\[ws\] '(?P<character>.+)' saving for a server restart")),
    ("trust_end", re.compile(r"offline-trust time expired; process player removed character=(?P<character>.+)")),
    ("resume", re.compile(r"resumed after a dropped connection account=(?P<account>.+)")),
    ("refused", re.compile(r"(?P<detail>(?:login|resume) refused: [^=]*?)(?: (?:account=(?P<account>.+)|\w+=.*))?")),
    ("server_start", re.compile(r"WebSocket server on .*")),
    ("server_stop", re.compile(r"server stopped after saving every session")),
)
# Lines worth fetching from the server (a superset of `_RULES`), for `grep -E`.
REMOTE_GREP = (
    r"\[ws\] '|resumed after a dropped connection|refused: |process player removed"
    r"|WebSocket server on |server stopped after saving every session"
)
CLOSERS = frozenset({"save", "leave", "takeover", "restart_save", "trust_end"})
# The client's account → character link: a resume line comes right before the
# resumed character's enter line.
_RESUME_LINK_MS = 3_000


@dataclass(frozen=True)
class Event:
    ts_ms: int
    kind: str
    character: str = ""
    account: str = ""
    detail: str = ""


@dataclass
class Session:
    character: str
    account: str
    start_ms: int
    end_ms: int | None = None
    end_reason: str = ""
    maps: list[str] = field(default_factory=list)

    def end_or(self, now_ms: int) -> int:
        return self.end_ms if self.end_ms is not None else max(now_ms, self.start_ms)

    def overlap_ms(self, start_ms: int, end_ms: int, now_ms: int) -> int:
        return max(0, min(self.end_or(now_ms), end_ms) - max(self.start_ms, start_ms))


def ts_ms(text: str) -> int:
    """`2026-12-07T04:39:06.908218` (UTC) → Unix milliseconds."""
    moment = datetime.fromisoformat(text).replace(tzinfo=timezone.utc)
    return (moment - _EPOCH) // timedelta(milliseconds=1)


def parse_line(line: str) -> Event | None:
    """One server log line → an `Event`, or None for lines that do not matter."""
    head = _HEAD.search(_ANSI.sub("", line).rstrip("\r\n"))
    if not head:
        return None
    message = head.group("msg").rstrip()
    for kind, rule in _RULES:
        found = rule.fullmatch(message)
        if found:
            groups = found.groupdict()
            return Event(
                ts_ms=ts_ms(head.group("ts")),
                kind=kind,
                character=(groups.get("character") or "").strip(),
                account=(groups.get("account") or "").strip(),
                detail=(groups.get("detail") or "").strip(),
            )
    return None


def infer_accounts(events: list[Event], known: dict[str, str]) -> dict[str, str]:
    """Character → account: the save snapshot first, then resume lines."""
    accounts = dict(known)
    pending: Event | None = None
    for event in sorted(events, key=lambda e: e.ts_ms):
        if event.kind == "resume":
            pending = event
        elif event.kind == "enter" and pending is not None:
            if event.ts_ms - pending.ts_ms <= _RESUME_LINK_MS:
                accounts.setdefault(event.character, pending.account)
            pending = None
    return accounts


def build_sessions(events: list[Event], accounts: dict[str, str]) -> list[Session]:
    sessions: list[Session] = []
    open_: dict[str, Session] = {}
    previous_ms: int | None = None
    for event in sorted(events, key=lambda e: e.ts_ms):
        if event.kind in ("server_start", "server_stop"):
            # A start means the old process is gone: end its sessions at the
            # last thing it logged (a crash leaves no closing lines).
            end = event.ts_ms if event.kind == "server_stop" else (previous_ms or event.ts_ms)
            for session in open_.values():
                session.end_ms, session.end_reason = max(session.start_ms, end), "server"
            open_.clear()
        elif event.kind == "enter":
            session = open_.get(event.character)
            if session is None:
                account = accounts.get(event.character, "")
                for other in [s for s in open_.values() if account and s.account == account]:
                    other.end_ms, other.end_reason = event.ts_ms, "switch"
                    del open_[other.character]
                session = Session(event.character, account, event.ts_ms, maps=[event.detail])
                open_[event.character] = session
                sessions.append(session)
            elif session.maps[-1] != event.detail:
                session.maps.append(event.detail)
        elif event.kind in CLOSERS:
            session = open_.pop(event.character, None)
            if session is not None:
                session.end_ms, session.end_reason = event.ts_ms, event.kind
        previous_ms = event.ts_ms
    return sessions


def local_day(ms: int, tz_hours: int) -> date:
    return datetime.fromtimestamp(ms / 1000, timezone(timedelta(hours=tz_hours))).date()


def day_bounds(day: date, tz_hours: int) -> tuple[int, int]:
    start = datetime(day.year, day.month, day.day, tzinfo=timezone(timedelta(hours=tz_hours)))
    start_ms = (start - _EPOCH) // timedelta(milliseconds=1)
    return start_ms, start_ms + DAY_MS


def peak(sessions: list[Session], start_ms: int, end_ms: int, now_ms: int) -> tuple[int, int | None]:
    """Most sessions at once inside the window, and when that was first reached."""
    best, best_at, current = 0, None, 0
    for at, delta in _edges(sessions, start_ms, end_ms, now_ms):
        current += delta
        if current > best:
            best, best_at = current, at
    return best, best_at


def concurrency(sessions: list[Session], start_ms: int, end_ms: int, now_ms: int) -> list[tuple[int, int]]:
    """Step series (time, sessions at once) from `start_ms` to `end_ms`."""
    points = [(start_ms, 0)]
    current = 0
    for at, delta in _edges(sessions, start_ms, end_ms, now_ms):
        current += delta
        if points[-1][0] == at:
            points[-1] = (at, current)
        else:
            points.append((at, current))
    points.append((end_ms, current))
    return points


def _edges(sessions: list[Session], start_ms: int, end_ms: int, now_ms: int) -> list[tuple[int, int]]:
    edges = []
    for session in sessions:
        begin = max(session.start_ms, start_ms)
        finish = min(session.end_or(now_ms), end_ms)
        if finish > begin:
            edges += [(begin, 1), (finish, -1)]
    return sorted(edges, key=lambda e: (e[0], e[1]))


@dataclass
class Day:
    day: date
    accounts: set[str]
    characters: set[str]
    play_ms: int
    peak: int
    new_characters: list[str]


def account_key(session: Session) -> str:
    return session.account or f"?{session.character}"


def daily(sessions: list[Session], days: list[date], tz_hours: int, now_ms: int) -> list[Day]:
    first_seen: dict[str, int] = {}
    for session in sessions:
        first_seen[session.character] = min(first_seen.get(session.character, session.start_ms), session.start_ms)
    out = []
    for day in days:
        start, end = day_bounds(day, tz_hours)
        inside = [s for s in sessions if s.overlap_ms(start, end, now_ms) > 0]
        out.append(Day(
            day=day,
            accounts={account_key(s) for s in inside},
            characters={s.character for s in inside},
            play_ms=sum(s.overlap_ms(start, end, now_ms) for s in inside),
            peak=peak(inside, start, end, now_ms)[0],
            new_characters=sorted(c for c, at in first_seen.items() if start <= at < end),
        ))
    return out


@dataclass
class AccountRow:
    account: str
    characters: list[str]
    play_24h_ms: int
    play_7d_ms: int
    sessions_7d: int
    last_seen_ms: int
    first_seen_ms: int
    online: bool


def account_rows(sessions: list[Session], now_ms: int, days: int = 7) -> list[AccountRow]:
    """Accounts that played in the last `days`, most recently seen first."""
    since = now_ms - days * DAY_MS
    by_account: dict[str, list[Session]] = {}
    for session in sessions:
        by_account.setdefault(account_key(session), []).append(session)
    rows = []
    for account, played in by_account.items():
        recent = [s for s in played if s.overlap_ms(since, now_ms, now_ms) > 0]
        if not recent:
            continue
        names: list[str] = []
        for session in sorted(recent, key=lambda s: -s.end_or(now_ms)):
            if session.character not in names:
                names.append(session.character)
        rows.append(AccountRow(
            account=account,
            characters=names,
            play_24h_ms=sum(s.overlap_ms(now_ms - DAY_MS, now_ms, now_ms) for s in recent),
            play_7d_ms=sum(s.overlap_ms(since, now_ms, now_ms) for s in recent),
            sessions_7d=len(recent),
            last_seen_ms=max(s.end_or(now_ms) for s in recent),
            first_seen_ms=min(s.start_ms for s in played),
            online=any(s.end_ms is None for s in recent),
        ))
    return sorted(rows, key=lambda r: (not r.online, -r.last_seen_ms))


def refusals(events: list[Event], days: list[date], tz_hours: int) -> dict[date, Counter]:
    wanted = set(days)
    out: dict[date, Counter] = {day: Counter() for day in days}
    for event in events:
        if event.kind == "refused":
            day = local_day(event.ts_ms, tz_hours)
            if day in wanted:
                out[day][event.detail] += 1
    return out
