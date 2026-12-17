"""Just enough Rust reading for the client feature list.

Tokenizes a file (comments and strings understood), drops `#[cfg(test)]` and
`#[test]` items, and reads enums, `match` arms on strings and uses of enum
variants. Brackets are matched on tokens, so nesting, attributes and
multi-line arms need no special care in the callers.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path

OPEN = {"(": ")", "[": "]", "{": "}"}
PUNCT = ("..=", "...", "=>", "::", "->", "==", "!=", "<=", ">=", "..", "&&", "||")
IDENT = re.compile(r"(?:r#)?[^\W\d]\w*")
NUMBER = re.compile(r"\d\w*(?:\.\d\w*)?")
RAW_STRING = re.compile(r'(?:b|c)?r(#*)"')


class SourceError(Exception):
    """The source no longer has the shape this tool reads."""


@dataclass(frozen=True)
class Token:
    kind: str  # ident, str, char, num, life, punct
    text: str
    line: int


@dataclass(frozen=True)
class Variant:
    name: str
    line: int
    payload: tuple[Token, ...]
    shape: str  # unit, tuple, struct


@dataclass(frozen=True)
class Enum:
    name: str
    path: Path
    line: int
    variants: tuple[Variant, ...]


@dataclass(frozen=True)
class Arm:
    strings: tuple[str, ...]  # string literals of the pattern, in order
    line: int
    body: tuple[Token, ...]


def tokenize(text: str) -> list[Token]:
    out: list[Token] = []
    i, line, size = 0, 1, len(text)

    def add(kind: str, value: str, end: int) -> None:
        nonlocal i, line
        out.append(Token(kind, value, line))
        line += text.count("\n", i, end)
        i = end

    while i < size:
        c = text[i]
        if c == "\n":
            line += 1
            i += 1
        elif c.isspace():
            i += 1
        elif text.startswith("//", i):
            end = text.find("\n", i)
            i = size if end < 0 else end
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < size and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            line += text.count("\n", i, j)
            i = j
        elif raw := RAW_STRING.match(text, i):
            close = '"' + raw.group(1)
            end = text.find(close, raw.end())
            if end < 0:
                raise SourceError(f"line {line}: unterminated raw string")
            add("str", text[raw.end() : end], end + len(close))
        elif c == '"' or text.startswith(('b"', 'c"'), i):
            start = i + (c != '"') + 1
            j = start
            while j < size and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            if j >= size:
                raise SourceError(f"line {line}: unterminated string")
            add("str", text[start:j], j + 1)
        elif c == "'" or text.startswith("b'", i):
            start = i + (c != "'") + 1
            if text.startswith("\\", start):
                add("char", text[start : text.index("'", start + 2)], text.index("'", start + 2) + 1)
            elif text[start + 1 : start + 2] == "'":
                add("char", text[start], start + 2)
            else:
                name = IDENT.match(text, start)
                add("life", name.group() if name else "", name.end() if name else start)
        elif match := IDENT.match(text, i):
            add("ident", match.group().removeprefix("r#"), match.end())
        elif match := NUMBER.match(text, i):
            add("num", match.group(), match.end())
        else:
            mark = next((p for p in PUNCT if text.startswith(p, i)), c)
            add("punct", mark, i + len(mark))
    return out


def close_of(tokens: list[Token] | tuple[Token, ...], start: int) -> int:
    """Index of the bracket that closes the one at `start`."""
    stack: list[str] = []
    for i in range(start, len(tokens)):
        token = tokens[i]
        if token.kind != "punct":
            continue
        if token.text in OPEN:
            stack.append(OPEN[token.text])
        elif stack and token.text in OPEN.values():
            if token.text != stack.pop():
                raise SourceError(f"line {token.line}: unbalanced {token.text!r}")
            if not stack:
                return i
    raise SourceError(f"line {tokens[start].line}: bracket is never closed")


def is_punct(tokens, i: int, text: str) -> bool:
    return 0 <= i < len(tokens) and tokens[i].kind == "punct" and tokens[i].text == text


def is_ident(tokens, i: int, text: str) -> bool:
    return 0 <= i < len(tokens) and tokens[i].kind == "ident" and tokens[i].text == text


def skip_attributes(tokens, i: int) -> int:
    while is_punct(tokens, i, "#"):
        i = close_of(tokens, i + 2 if is_punct(tokens, i + 1, "!") else i + 1) + 1
    return i


def _item_end(tokens, i: int) -> int:
    """First index after the item, variant or match arm that starts at `i`."""
    while i < len(tokens):
        token = tokens[i]
        if token.kind == "punct":
            if token.text in OPEN:
                end = close_of(tokens, i)
                if token.text == "{":
                    return end + 2 if is_punct(tokens, end + 1, ",") else end + 1
                i = end
            elif token.text in (";", ","):
                return i + 1
            elif token.text in OPEN.values():
                return i
        i += 1
    return i


def without_tests(tokens: list[Token]) -> list[Token]:
    out: list[Token] = []
    i = 0
    while i < len(tokens):
        if is_punct(tokens, i, "#") and is_punct(tokens, i + 1, "["):
            end = close_of(tokens, i + 1)
            text = "".join(t.text for t in tokens[i + 2 : end])
            if text in ("test", "cfg(test)", "tokio::test"):
                i = _item_end(tokens, skip_attributes(tokens, end + 1))
                continue
            out.extend(tokens[i : end + 1])
            i = end + 1
            continue
        out.append(tokens[i])
        i += 1
    return out


def read(path: Path) -> list[Token]:
    try:
        return without_tests(tokenize(path.read_text(encoding="utf-8")))
    except SourceError as error:
        raise SourceError(f"{path}: {error}") from None


def is_test_file(path: Path) -> bool:
    return (
        path.stem in ("tests", "test")
        or path.stem.endswith(("_tests", "_test"))
        or any(part in ("tests", "testing") or part.endswith("_tests") for part in path.parts[:-1])
    )


def split_top(tokens, mark: str) -> list[list[Token]]:
    """Split at `mark` outside brackets; an empty last part is dropped."""
    parts: list[list[Token]] = [[]]
    i = 0
    while i < len(tokens):
        if tokens[i].kind == "punct" and tokens[i].text in OPEN:
            end = close_of(tokens, i)
            parts[-1].extend(tokens[i : end + 1])
            i = end + 1
            continue
        if is_punct(tokens, i, mark):
            parts.append([])
        else:
            parts[-1].append(tokens[i])
        i += 1
    if not parts[-1]:
        parts.pop()
    return parts


def enums(tokens: list[Token], path: Path) -> list[Enum]:
    found = []
    for i, token in enumerate(tokens):
        if not (is_ident(tokens, i, "enum") and i + 1 < len(tokens) and tokens[i + 1].kind == "ident"):
            continue
        start = i + 2
        while start < len(tokens) and not is_punct(tokens, start, "{"):
            start += 1
        variants = []
        for part in split_top(tokens[start + 1 : close_of(tokens, start)], ","):
            at = skip_attributes(part, 0)
            if at >= len(part):
                continue
            name = part[at]
            if name.kind != "ident":
                raise SourceError(f"{path}:{name.line}: cannot read a variant of enum {tokens[i + 1].text}")
            payload: tuple[Token, ...] = ()
            shape = "unit"
            if is_punct(part, at + 1, "(") or is_punct(part, at + 1, "{"):
                shape = "tuple" if part[at + 1].text == "(" else "struct"
                payload = tuple(part[at + 2 : close_of(part, at + 1)])
            variants.append(Variant(name.text, name.line, payload, shape))
        found.append(Enum(tokens[i + 1].text, path, token.line, tuple(variants)))
    return found


def match_blocks(tokens: list[Token], scrutinee: tuple[str, ...]) -> list[tuple[int, int]]:
    """Body spans of every `match <...scrutinee> {`."""
    spans = []
    for i in range(len(tokens)):
        if not is_ident(tokens, i, "match"):
            continue
        j = i + 1
        while j < len(tokens) and not is_punct(tokens, j, "{"):
            if tokens[j].kind == "punct" and tokens[j].text in OPEN:
                j = close_of(tokens, j)
            j += 1
        head = tuple(t.text for t in tokens[i + 1 : j])
        if j < len(tokens) and head[-len(scrutinee) :] == scrutinee:
            spans.append((j + 1, close_of(tokens, j)))
    return spans


def arms(tokens: list[Token], span: tuple[int, int]) -> list[Arm]:
    """The arms of one `match` body. A guard is not part of the pattern."""
    found = []
    i, end = span
    while i < end:
        i = skip_attributes(tokens, i)
        if i >= end:
            break
        line, strings, guard = tokens[i].line, [], False
        while i < end and not is_punct(tokens, i, "=>"):
            guard = guard or is_ident(tokens, i, "if")
            if tokens[i].kind == "str" and not guard:
                strings.append(tokens[i].text)
            i += 1
        if i >= end:
            raise SourceError(f"line {line}: a match arm has no =>")
        i += 1
        start = i
        if is_punct(tokens, i, "{"):
            i = close_of(tokens, i) + 1
        else:
            while i < end and not is_punct(tokens, i, ","):
                i = close_of(tokens, i) + 1 if tokens[i].kind == "punct" and tokens[i].text in OPEN else i + 1
        found.append(Arm(tuple(strings), line, tuple(tokens[start:i])))
        if is_punct(tokens, i, ","):
            i += 1
    return found


def paths(tokens, owner: str):
    """(index after the variant name, variant, line) of every `owner::Variant`."""
    for i in range(len(tokens) - 2):
        if is_ident(tokens, i, owner) and is_punct(tokens, i + 1, "::") and tokens[i + 2].kind == "ident":
            yield i + 3, tokens[i + 2].text, tokens[i].line


def parents(tokens: list[Token]) -> list[int]:
    """For every token, the index of the bracket around it (-1 at top level)."""
    out, stack = [], [-1]
    for i, token in enumerate(tokens):
        if token.kind == "punct" and token.text in OPEN.values() and len(stack) > 1:
            stack.pop()
        out.append(stack[-1])
        if token.kind == "punct" and token.text in OPEN:
            stack.append(i)
    return out


def is_pattern(tokens: list[Token], around: list[int], after: int) -> bool:
    """Whether the enum path that ends before `after` is matched, not built."""
    i, opener = after, around[after - 1]
    if is_punct(tokens, i, "(") or is_punct(tokens, i, "{"):
        i = close_of(tokens, i) + 1
    while i < len(tokens):
        if tokens[i].kind == "punct" and tokens[i].text in ("=>", "|", "=") or is_ident(tokens, i, "if"):
            return True
        if opener < 0 or tokens[opener].text == "{":
            return False
        if is_punct(tokens, opener - 1, "!") and tokens[opener - 2].text in ("matches", "assert_matches"):
            return True
        # What follows the surrounding group decides: `Some(Event::A) =>`.
        i, opener = close_of(tokens, opener) + 1, around[opener]
    return False
