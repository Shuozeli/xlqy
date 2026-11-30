#!/usr/bin/env python3
"""Wrap user-facing Chinese Rust literals with `tr!` (design §2 rule 4, §3.3).

Conservative mechanical pass used for Phase 1. A bare CJK literal in
production Rust is rewritten only when all of these hold:

- its text is a unit of the target domain (`ui.client` for the client,
  `server.messages` for the server), so identity names (glossary keys) are
  never touched;
- it is in a plain expression position: not a `const`/`static` initializer,
  not a match pattern (`"x" =>`, `"x" |`), not compared (`==`, `!=`), not an
  argument of a lookup/comparison call (`contains`, `starts_with`, `get`,
  `insert`, ...), not inside a logging/panic/error macro or `write!`;
- the same text is never used in such an identity position anywhere in the
  scanned area (a text compared once is a key everywhere);
- the file is not excluded (original config-file keys, asset declarations).

`"x"` becomes `<path>::tr!("x")`; `format!("x{}", a)` becomes
`<path>::tr!("x{}", a)` and `format!("x{a}")` becomes `<path>::tr!(fmt "x{a}")`.
Chinese output is unchanged byte for byte (the client macro returns the
literal / `format!` result for Chinese; the server macro is a pure marker).

    uv run tools/i18n/wrap_literals.py --area client|server [--dry-run]
"""

from __future__ import annotations

import argparse
import collections
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from code_scan import is_test_path, rust_literals, rust_unescape, _files  # noqa: E402
from i18n_common import has_cjk  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]

AREAS = {
    "client": {
        "roots": ["client/src", "client/crates/core/src", "client/crates/app/src",
                  "client/crates/wire/src", "client/crates/web-facade/src"],
        "domain": "ui.client",
        "exclude": ["client/src/assistant/config_file/", "client/src/platform/",
                    "client/src/game_render/actors/local_prefetch/", "package_assets",
                    "client/crates/core/src/text.rs", "client/src/main.rs",
                    "client/crates/core/src/i18n/", "/build_"],
        "path": lambda rel: "crate::tr!" if rel.startswith("client/crates/core/") else "xlqy_core::tr!",
    },
    "server": {
        "roots": ["server/crates/server/src", "server/crates/shared/src"],
        "domain": "server.messages",
        "exclude": ["server/crates/shared/src/i18n/", "server/crates/server/src/bin/"],
        "path": lambda rel: "crate::tr!" if rel.startswith("server/crates/shared/") else "xlqy3_shared::tr!",
    },
}

IDENTITY_CALLS = {
    "contains", "starts_with", "ends_with", "strip_prefix", "strip_suffix", "find", "rfind",
    "split", "rsplit", "split_once", "rsplit_once", "replace", "replacen", "get", "get_mut", "remove",
    "eq", "ne", "insert", "entry", "contains_key", "position", "matches", "trim_start_matches",
    "trim_end_matches", "by_name", "lookup", "key", "with_key", "named", "expect", "context",
    "compare", "cmp", "index_of", "binary_search", "load", "open", "selector",
}
SKIP_CALLS = IDENTITY_CALLS | {
    "with_context", "Path::new", "join", "include_str", "include_bytes", "env",
    "concat", "stringify", "matches!", "assert!", "assert_eq!", "assert_ne!", "debug_assert!",
    "debug_assert_eq!", "panic!", "unreachable!", "todo!", "unimplemented!", "bail!", "anyhow!",
    "ensure!", "println!", "eprintln!", "print!", "eprint!", "write!", "writeln!", "info!", "warn!",
    "error!", "debug!", "trace!", "log!", "format_args!", "concat!", "tr!", "Err",
}
TRACING = re.compile(r"(tracing|log)::\w+!$")


def innermost_call(src: str, start: int) -> tuple[str, int, int] | None:
    """(callee name, index of '(', argument index) of the innermost open call."""
    close = 0
    commas = 0
    j = start
    floor = max(0, start - 600)
    while j > floor:
        j -= 1
        c = src[j]
        if c in ")]":
            close += 1
        elif c in "([":
            if close == 0:
                if c == "[":
                    return ("[", j, commas)
                head = src[:j].rstrip()
                m = re.search(r"([A-Za-z_][A-Za-z0-9_:]*!?)$", head)
                return ((m.group(1) if m else ""), j, commas)
            close -= 1
        elif c == "," and close == 0:
            commas += 1
        elif c in ";{}" and close == 0:
            return None
    return None


def in_const(src: str, start: int) -> bool:
    before = src[max(0, start - 20000):start]
    m = None
    for m in re.finditer(r"\b(const|static)\s+(mut\s+)?[A-Za-z_][A-Za-z0-9_]*\s*:", before):
        pass
    if m:
        rest = before[m.end():]
        eq = re.search(r"(?<![=!<>])=(?![=>])", rest)
        if eq and ";" not in rest[eq.end():]:
            return True
    return in_const_fn(src, start)


def in_const_fn(src: str, start: int) -> bool:
    """True when `start` is inside the body of a `const fn`."""
    depth = 0
    j = start
    while j > 0:
        j -= 1
        c = src[j]
        if c == "}":
            depth += 1
        elif c == "{":
            if depth > 0:
                depth -= 1
                continue
            head = src[max(0, j - 400):j]
            fn = head.rfind("fn ")
            if fn >= 0 and not any(x in head[fn:] for x in "{};"):
                return re.search(r"\bconst\s+(unsafe\s+)?$", head[:fn]) is not None
    return False


def literal_end(src: str, start: int, raw: bool) -> int:
    if not raw:
        j = start + 1
        while src[j] != '"':
            j += 2 if src[j] == "\\" else 1
        return j + 1
    m = re.match(r'r(#*)"', src[start:])
    close = '"' + m.group(1)
    return src.index(close, start + len(m.group(0))) + len(close)


def classify(src: str, start: int, end: int) -> str:
    """'wrap', 'format' or a skip reason."""
    pre = src[:start].rstrip()
    post = src[end:].lstrip()
    if post.startswith(("=>", "|", "==", "!=", "..")) or pre.endswith(("==", "!=")):
        return "identity: compared or pattern"
    if post.startswith(".") and re.match(r"\.(eq|ne|cmp|contains|starts_with|ends_with)\b", post):
        return "identity: compared"
    if pre.endswith(("&", "*")) and not pre.endswith(("&&", "||")):
        pass
    if in_const(src, start):
        return "const/static"
    call = innermost_call(src, start)
    if call:
        name, at, argi = call
        base = name.split("::")[-1]
        if TRACING.search(name):
            return "log macro"
        if base == "format!":
            if argi == 0 and src[at + 1:start].strip() == "":
                return "format"
            return "wrap"
        if base in IDENTITY_CALLS or name in IDENTITY_CALLS:
            return f"identity call {base}"
        if base in SKIP_CALLS or name in SKIP_CALLS:
            return f"call {base}"
        if base.endswith("!") and base not in ("vec!",):
            return f"macro {base}"
    # match arm value position inside `match` is fine; `if x == ` handled above
    return "wrap"


def format_args_of(src: str, at: int) -> tuple[int, bool]:
    """Index of the ')' closing the format! call at `at`, and whether it has args."""
    depth = 0
    j = at
    in_str = False
    has_comma = False
    while j < len(src):
        c = src[j]
        if in_str:
            if c == "\\":
                j += 2
                continue
            if c == '"':
                in_str = False
        elif c == '"':
            in_str = True
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0:
                return j, has_comma
        elif c == "," and depth == 1:
            # trailing comma counts only when something follows
            if src[j + 1:].lstrip()[:1] != ")":
                has_comma = True
        j += 1
    raise ValueError("unbalanced format!")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--area", choices=sorted(AREAS), required=True)
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--verbose", action="store_true")
    args = ap.parse_args()
    area = AREAS[args.area]
    units = json.loads((ROOT / f"data/i18n/source/units.{area['domain']}.json").read_text())
    unit_sources = {u["source"] for u in units["units"]}

    files = []
    for rel_root in area["roots"]:
        for path in sorted(_files(ROOT / rel_root, (".rs",))):
            rel = path.relative_to(ROOT).as_posix()
            if is_test_path(rel):
                continue
            src = path.read_text(encoding="utf-8")
            if has_cjk(src):
                files.append((rel, path, src))

    # pass 1: classify every literal; texts used as identities anywhere are poisoned
    found = []
    poisoned = set()
    for rel, path, src in files:
        for start, body, raw, wrapped in rust_literals(src):
            if wrapped:
                continue
            text = body if raw else rust_unescape(body)
            end = literal_end(src, start, raw)
            kind = classify(src, start, end)
            if kind.startswith("identity"):
                poisoned.add(text)
                if args.verbose:
                    print(f"poison {rel}:{src.count(chr(10), 0, start) + 1} {kind} {text!r}", file=sys.stderr)
            found.append((rel, start, end, text, kind))

    reasons = collections.Counter()
    edits = collections.defaultdict(list)
    for rel, start, end, text, kind in found:
        excluded = any(x in rel for x in area["exclude"])
        if excluded:
            reasons["excluded file"] += 1
        elif text not in unit_sources:
            reasons["not a unit"] += 1
        elif text in poisoned:
            reasons["text used as identity elsewhere"] += 1
        elif kind in ("wrap", "format"):
            edits[rel].append((start, end, kind))
            reasons[kind] += 1
        else:
            reasons[kind.split(":")[0]] += 1

    changed = 0
    for rel, path, src in files:
        todo = sorted(edits.get(rel, []), reverse=True)
        if not todo:
            continue
        macro = area["path"](rel)
        out = src
        for start, end, kind in todo:
            if kind == "wrap":
                out = out[:start] + f"{macro}(" + out[start:end] + ")" + out[end:]
            else:
                call = innermost_call(out, start)
                at = call[1]
                head_start = out.rindex("format!", 0, at)
                prefix = re.search(r"(?:::)?(?:std|alloc)::$", out[:head_start])
                if prefix:
                    head_start = prefix.start()
                close, has_args = format_args_of(out, at)
                lit = out[start:end]
                if has_args:
                    out = out[:head_start] + f"{macro}" + out[at:]
                else:
                    inner = out[at + 1:close]
                    new_inner = inner.replace(lit, f"fmt {lit}", 1)
                    out = out[:head_start] + f"{macro}(" + new_inner + out[close:]
        if out != src:
            changed += 1
            if not args.dry_run:
                path.write_text(out, encoding="utf-8")
    total = sum(len(v) for v in edits.values())
    print(f"{args.area}: {total} literals wrapped in {changed} files", file=sys.stderr)
    for k, v in reasons.most_common():
        print(f"  {v:5} {k}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
