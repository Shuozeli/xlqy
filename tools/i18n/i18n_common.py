"""Shared helpers of the i18n tools (docs/design/i18n-english.md).

The placeholder rules and the SHA-256 digests must match
`build_support/i18n_text.rs`, which the server and client compilers use.
"""

from __future__ import annotations

import hashlib
import json
import re
import struct
from pathlib import Path

SCHEMA_VERSION = 1
CJK = re.compile(r"[㐀-鿿豈-﫿]")

# Same order and rules as `i18n_text::tokens`: escapes first, then Rust format
# arguments, TS template arguments, printf arguments and presentation tags.
TOKEN = re.compile(
    r"(?P<escape>\{\{|\}\})"
    r"|(?P<rust>\{[A-Za-z0-9_]*(?::[A-Za-z0-9<>^+\-#.?$_ ]*)?\})"
    r"|(?P<ts>\$\{[^}]*\})"
    r"|(?P<printf>%[0-9.\-]*[sdufxXc])"
    r"|(?P<tag><[bB][rR]>|</[cC][oO][lL][oO][rR]>|<[cC][oO][lL][oO][rR]=[0-9, ]*>)"
)


def hanzi(text: str) -> int:
    return len(CJK.findall(text))


def has_cjk(text: str) -> bool:
    return CJK.search(text) is not None


def sha256(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def placeholders(text: str) -> list[str]:
    """Protected tokens of `text` in order (escapes excluded)."""
    return [m.group(0) for m in TOKEN.finditer(text) if not m.group("escape")]


def write_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(value, ensure_ascii=False, indent=1, sort_keys=False)
    path.write_text(text + "\n", encoding="utf-8")


def write_units_json(path: Path, header: dict, units: list[dict]) -> None:
    """A catalog with one unit per line: compact, yet line-diffable in review."""
    path.parent.mkdir(parents=True, exist_ok=True)
    head = json.dumps(header, ensure_ascii=False)[:-1]
    rows = ",\n".join(json.dumps(unit, ensure_ascii=False, separators=(",", ":")) for unit in units)
    path.write_text(f'{head}, "units": [\n{rows}\n]}}\n', encoding="utf-8")


def read_json(path: Path) -> object:
    return json.loads(path.read_text(encoding="utf-8-sig"))


# ── minimal size-prefixed FlatBuffers reader (catalogue.fbs) ──────────────


class FbsTable:
    def __init__(self, buf: bytes, pos: int):
        self.buf = buf
        self.pos = pos

    def _field(self, index: int) -> int | None:
        b, t = self.buf, self.pos
        vtable = t - struct.unpack_from("<i", b, t)[0]
        vlen = struct.unpack_from("<H", b, vtable)[0]
        offset = 4 + 2 * index
        if offset >= vlen:
            return None
        rel = struct.unpack_from("<H", b, vtable + offset)[0]
        return t + rel if rel else None

    def string(self, index: int) -> str:
        p = self._field(index)
        if p is None:
            return ""
        start = p + struct.unpack_from("<I", self.buf, p)[0]
        n = struct.unpack_from("<I", self.buf, start)[0]
        return self.buf[start + 4:start + 4 + n].decode("utf-8")

    def tables(self, index: int) -> list["FbsTable"]:
        p = self._field(index)
        if p is None:
            return []
        v = p + struct.unpack_from("<I", self.buf, p)[0]
        n = struct.unpack_from("<I", self.buf, v)[0]
        out = []
        for i in range(n):
            at = v + 4 + 4 * i
            out.append(FbsTable(self.buf, at + struct.unpack_from("<I", self.buf, at)[0]))
        return out


def fbs_root(path: Path) -> FbsTable:
    data = path.read_bytes()[4:]  # size prefix
    return FbsTable(data, struct.unpack_from("<I", data, 0)[0])
