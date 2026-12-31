"""String literals with Chinese text in production code.

Rust follows the rules of `build_support/i18n_literals.rs` (the ratchet):
comments and test-only code (tests dirs, `tests.rs`, `*_tests.rs`, items
under `#[cfg(test)]`) are skipped, and a literal that is the key argument of
`tr!`/`tr`/`tr_ui`/`tr_format`/`localize_template` is reported as wrapped.
TypeScript/JavaScript/HTML use a line-based scan (literals and JSX text).
"""

from __future__ import annotations

import os
import re
from dataclasses import dataclass
from pathlib import Path

from i18n_common import has_cjk

WRAPPERS = ("tr!", "tr", "tr_ui", "tr_format", "localize_template")
SKIP_DIRS = {"target", "node_modules", "dist", ".git", "generated", "pkg", "dist-desktop", "dist-desktop-play"}


@dataclass(frozen=True)
class Literal:
    path: str
    line: int
    text: str
    wrapped: bool


def is_test_path(relative: str) -> bool:
    parts = relative.replace("\\", "/").split("/")
    stem = Path(relative).stem
    return (
        "tests" in parts[:-1]
        or "test" in parts[:-1]
        or any(part.endswith("_tests") for part in parts[:-1])
        or stem == "tests"
        or stem.endswith("_tests")
        or stem.endswith(".test")
        or stem.endswith(".spec")
    )


_RUST_ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "0": "\0", "\\": "\\", '"': '"', "'": "'"}


def rust_unescape(body: str) -> str:
    out = []
    i = 0
    while i < len(body):
        c = body[i]
        if c != "\\" or i + 1 >= len(body):
            out.append(c)
            i += 1
            continue
        nxt = body[i + 1]
        if nxt in _RUST_ESCAPES:
            out.append(_RUST_ESCAPES[nxt])
            i += 2
        elif nxt == "u" and body[i + 2:i + 3] == "{":
            end = body.index("}", i)
            out.append(chr(int(body[i + 3:end], 16)))
            i = end + 1
        elif nxt == "x":
            out.append(chr(int(body[i + 2:i + 4], 16)))
            i += 4
        elif nxt == "\n":
            # Line continuation: skip the newline and leading whitespace.
            i += 2
            while i < len(body) and body[i] in " \t\n":
                i += 1
        else:
            out.append(nxt)
            i += 2
    return "".join(out)


def _wrapped(src: str, start: int) -> bool:
    before = src[:start].rstrip()
    if before.endswith(";"):
        at = before.rfind("tr!(")
        if at >= 0:
            inner = before[at + 4:-1].lstrip()
            if inner.startswith("in ") and ";" not in inner:
                return True
    close = 0
    j = start
    floor = max(0, start - 240)
    while j > floor:
        j -= 1
        c = src[j]
        if c == ")":
            close += 1
        elif c == "(":
            if close == 0:
                head = src[:j].rstrip()
                for name in WRAPPERS:
                    if head.endswith(name):
                        before = head[: len(head) - len(name)][-1:]
                        if not before or not (before.isalnum() or before == "_"):
                            return True
                return False
            close -= 1
        elif c in ";{}":
            return False
    return False


def rust_literals(src: str):
    """Yield (offset, raw body, is_raw, wrapped) of production CJK literals."""
    if "#![cfg(test)]" in src:
        return
    n = len(src)
    i = 0
    depth = 0
    skip_from = None
    pending = False
    while i < n:
        c = src[i]
        if src.startswith("//", i):
            j = src.find("\n", i)
            i = n if j < 0 else j
            continue
        if src.startswith("/*", i):
            nest, i = 1, i + 2
            while i < n and nest:
                if src.startswith("/*", i):
                    nest, i = nest + 1, i + 2
                elif src.startswith("*/", i):
                    nest, i = nest - 1, i + 2
                else:
                    i += 1
            continue
        if src.startswith("#[", i):
            j = src.find("]", i)
            end = n if j < 0 else j + 1
            attr = re.sub(r"\s", "", src[i:end])
            if attr.startswith("#[cfg(test)") or attr.startswith("#[cfg(all(test"):
                pending = True
            i = end
            continue
        token_start = i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")
        if c == '"' or (c == "r" and (token_start or (i > 0 and src[i - 1] == "b")) and re.match(r'r#*"', src[i:i + 8])):
            is_byte = i > 0 and src[i - 1] == "b" and (i == 1 or not (src[i - 2].isalnum() or src[i - 2] == "_"))
            if c == '"':
                j = i + 1
                while j < n and src[j] != '"':
                    j += 2 if src[j] == "\\" else 1
                body, end, raw = src[i + 1:j], j + 1, False
            else:
                m = re.match(r'r(#*)"', src[i:])
                close = '"' + m.group(1)
                body_start = i + len(m.group(0))
                j = src.find(close, body_start)
                j = n if j < 0 else j
                body, end, raw = src[body_start:j], j + len(close), True
            if skip_from is None and not is_byte and has_cjk(body):
                yield i, body, raw, _wrapped(src, i)
            i = end
            continue
        if c == "'":
            if src[i + 1:i + 2] == "\\":
                j = src.find("'", i + 2)
                i = n if j < 0 else j + 1
                continue
            if src[i + 2:i + 3] == "'":
                i += 3
                continue
            i += 1
            continue
        if c == "{":
            if pending and skip_from is None:
                skip_from, pending = depth, False
            depth += 1
        elif c == "}":
            depth = max(0, depth - 1)
            if skip_from == depth:
                skip_from = None
        elif c == ";" and pending and skip_from is None:
            pending = False
        i += 1


def scan_rust(root: Path, rel_roots: list[str]) -> list[Literal]:
    out: list[Literal] = []
    for rel_root in rel_roots:
        for path in sorted(_files(root / rel_root, (".rs",))):
            rel = path.relative_to(root).as_posix()
            if is_test_path(rel):
                continue
            src = path.read_text(encoding="utf-8", errors="replace")
            if not has_cjk(src):
                continue
            for offset, body, raw, wrapped in rust_literals(src):
                text = body if raw else rust_unescape(body)
                out.append(Literal(rel, src.count("\n", 0, offset) + 1, text, wrapped))
    return out


_TS_STR = re.compile(r"\"(?:\\.|[^\"\\\n])*\"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`", re.S)
_JSX_TEXT = re.compile(r">([^<>{}\n]*[㐀-鿿][^<>{}\n]*)<")


def script_unescape(body: str) -> str:
    """The text a JS literal means: the shells look it up by that."""
    named = {"n": "\n", "t": "\t", "r": "\r", "\n": ""}
    return re.sub(r"\\([^ux])", lambda m: named.get(m.group(1), m.group(1)), body, flags=re.S)


def scan_script(root: Path, rel_roots: list[str], exts: tuple[str, ...]) -> list[Literal]:
    """JS/TS/HTML literals and JSX/HTML text nodes (line based)."""
    out: list[Literal] = []
    for rel_root in rel_roots:
        for path in sorted(_files(root / rel_root, exts)):
            rel = path.relative_to(root).as_posix()
            if is_test_path(rel):
                continue
            src = path.read_text(encoding="utf-8", errors="replace")
            if not has_cjk(src):
                continue
            for number, line in enumerate(src.split("\n"), start=1):
                stripped = line.strip()
                if stripped.startswith(("//", "*", "/*", "<!--")):
                    continue
                code = re.sub(r"\s//.*$", "", line) if '"' not in line.split("//")[-1] else line
                for m in _TS_STR.finditer(code):
                    body = script_unescape(m.group(0)[1:-1])
                    if has_cjk(body):
                        wrapped = re.search(r"\bt[f]?\(\s*$", code[: m.start()]) is not None
                        out.append(Literal(rel, number, body, wrapped))
                for m in _JSX_TEXT.finditer(code):
                    body = m.group(1).strip()
                    if body:
                        out.append(Literal(rel, number, body, False))
    return out


def _files(directory: Path, exts: tuple[str, ...]):
    if not directory.exists():
        return
    for current, dirs, files in os.walk(directory):
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
        for name in files:
            if name.endswith(exts):
                yield Path(current) / name
