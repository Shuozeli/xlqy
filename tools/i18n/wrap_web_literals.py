#!/usr/bin/env python3
"""Wrap web-companion Chinese page text with `t()` / `tf()` (design §3.3).

Conservative mechanical pass (Phase 1), the TypeScript sibling of
wrap_literals.py:

- quoted literals in code become `t('...')`; JSX attribute strings
  (`label="背包"`) become `label={t('背包')}`;
- template literals become `tf('...${a}...', [a])` when every `${}` part is
  a plain expression (no quotes, backticks or nested braces) and the text
  has no escapes;
- JSX text (`>背包<`, or a text line between tags) becomes `{t('背包')}`;
  JSX text with `{expr}` parts becomes `{tf('...${expr}...', [expr])}`.

Skipped (left Chinese): comments, imports and types, compared / matched /
looked-up literals (`===`, `case`, object keys, `includes(`, `get(`, index
access, type unions) — and every other occurrence of a text used that way
anywhere in `src` —, attributes such as `key`/`value`/`className`, and
literals evaluated at module load (outside any function), because the
translator is installed only when the driver starts.

    uv run tools/i18n/wrap_web_literals.py [--dry-run] [--verbose]
"""

from __future__ import annotations

import argparse
import collections
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from code_scan import is_test_path  # noqa: E402
from i18n_common import has_cjk  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "web-companion" / "src"
I18N = SRC / "app" / "i18n.ts"
SKIP_FILES = {"app/i18n.ts", "main.tsx"}
IDENTITY_CALLS = ("includes", "has", "get", "indexOf", "lastIndexOf", "startsWith", "endsWith", "split",
                  "replace", "replaceAll", "delete", "find", "findIndex", "some", "every", "localeCompare",
                  "match", "test", "search", "set", "at")
SKIP_ATTRS = {"key", "value", "className", "id", "role", "type", "name", "href", "src", "data-testid",
              "defaultValue", "htmlFor", "lang", "autoComplete", "inputMode", "pattern", "variant", "color"}
SIMPLE_EXPR = re.compile(r"^[\w.$\s+\-*/%()?!<>=&|,\[\]]+$")


def scan(src: str):
    """Yield (kind, start, end) for strings ('q') and templates ('tpl') outside comments,
    plus the brace context: list of booleans 'is function body' per open brace."""
    i, n = 0, len(src)
    stack: list[bool] = []
    out = []
    while i < n:
        c = src[i]
        if src.startswith("//", i):
            j = src.find("\n", i)
            i = n if j < 0 else j
            continue
        if src.startswith("/*", i):
            j = src.find("*/", i + 2)
            i = n if j < 0 else j + 2
            continue
        if c in "'\"":
            j = i + 1
            while j < n and src[j] != c and src[j] != "\n":
                j += 2 if src[j] == "\\" else 1
            out.append(("q", i, j + 1, any(stack), list(stack)))
            i = j + 1
            continue
        if c == "`":
            j = i + 1
            depth = 0
            while j < n:
                if src[j] == "\\":
                    j += 2
                    continue
                if depth == 0 and src[j] == "`":
                    break
                if src.startswith("${", j):
                    depth += 1
                    j += 2
                    continue
                if depth and src[j] == "}":
                    depth -= 1
                elif depth and src[j] == "{":
                    depth += 1
                j += 1
            out.append(("tpl", i, j + 1, any(stack), list(stack)))
            i = j + 1
            continue
        if c == "{":
            head = src[max(0, i - 200):i].rstrip()
            fn = head.endswith(")") or head.endswith("=>") or re.search(r"\)\s*:\s*[\w<>\[\]|. ]+$", head) is not None
            stack.append(bool(fn))
        elif c == "}":
            if stack:
                stack.pop()
        i += 1
    return out


def line_of(src: str, at: int) -> str:
    a = src.rfind("\n", 0, at) + 1
    b = src.find("\n", at)
    return src[a: len(src) if b < 0 else b]


def in_arrow_expr(src: str, at: int) -> bool:
    """A top-level `const f = (...) => ...literal...` on the same statement."""
    a = src.rfind(";", 0, at)
    stmt = src[a + 1: at]
    return "=>" in stmt


def classify_q(src: str, s: int, e: int, in_fn: bool) -> str:
    pre = src[:s].rstrip()
    post = src[e:].lstrip()
    line = line_of(src, s).lstrip()
    if line.startswith(("import ", "export type", "type ", "export interface", "interface ")) or " from " in line and line.startswith("export"):
        return "type/import"
    if pre.endswith(("===", "!==", "==", "!=")) or post.startswith(("===", "!==", "==", "!=")):
        return "identity: compared"
    if re.search(r"\bcase$", pre) or re.search(r"\bin$", post[:3] and post or ""):
        return "identity: case"
    if (pre.endswith("|") and not pre.endswith("||")) or (post.startswith("|") and not post.startswith("||")):
        return "identity: type union"
    if post.startswith(":") and not pre.endswith("?"):
        return "identity: object key"
    if pre.endswith("[") and re.search(r"[\w)\]]\s*\[$", pre):
        return "identity: index"
    m = re.search(r"\.?(\w+)\($", pre)
    if m and m.group(1) in IDENTITY_CALLS:
        return f"identity: call {m.group(1)}"
    if re.search(r"\bt\($|\btf\($", pre):
        return "wrapped"
    attr = re.search(r"\s([\w-]+)=$", pre)
    if attr:
        if attr.group(1) in SKIP_ATTRS or attr.group(1).startswith("data-"):
            return "attr skip"
        return "attr"
    if not in_fn and not in_arrow_expr(src, s):
        return "module level"
    return "wrap"


def template_parts(body: str):
    """(key text, [expressions]) or None when the template is not simple."""
    if "\\" in body or "'" in body:
        return None
    exprs = []
    for m in re.finditer(r"\$\{([^{}]*)\}", body):
        expr = m.group(1)
        if not SIMPLE_EXPR.match(expr) or has_cjk(expr) or "`" in expr:
            return None
        exprs.append(expr.strip())
    rest = re.sub(r"\$\{[^{}]*\}", "", body)
    if "${" in rest or "{" in rest or "}" in rest:
        return None
    return body, exprs


def jsx_text_edit(text: str):
    """JSX text (no tags) -> replacement expression, or None."""
    core = text.strip()
    if not has_cjk(core) or any(ch in core for ch in "<>'\"`;=") and not re.fullmatch(r"[^<>'\"`;]*", core):
        return None
    if any(ch in core for ch in "<>'\"`"):
        return None
    if "{" not in core:
        if "}" in core:
            return None
        return "{t('" + core + "')}"
    exprs = []
    out = []
    pos = 0
    for m in re.finditer(r"\{([^{}]*)\}", core):
        expr = m.group(1).strip()
        if not expr or not SIMPLE_EXPR.match(expr) or has_cjk(expr):
            return None
        out.append(core[pos:m.start()])
        out.append("${" + expr + "}")
        exprs.append(expr)
        pos = m.end()
    out.append(core[pos:])
    key = "".join(out)
    if "{" in re.sub(r"\$\{[^{}]*\}", "", key) or "}" in re.sub(r"\$\{[^{}]*\}", "", key):
        return None
    if re.search(r"\}\$\{", key):
        return None  # adjacent placeholders cannot be matched back
    return "{tf('" + key + "', [" + ", ".join(exprs) + "])}"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--verbose", action="store_true")
    args = ap.parse_args()
    files = []
    for current, dirs, names in os.walk(SRC):
        dirs[:] = [d for d in dirs if d not in ("generated",)]
        for name in names:
            if name.endswith((".ts", ".tsx")):
                path = Path(current) / name
                rel = path.relative_to(SRC).as_posix()
                if rel in SKIP_FILES or is_test_path(rel) or name.endswith(".d.ts"):
                    continue
                src = path.read_text(encoding="utf-8")
                if has_cjk(src):
                    files.append((rel, path, src))

    poisoned = set()
    plans = {}
    reasons = collections.Counter()
    for rel, path, src in files:
        items = []
        for kind, s, e, in_fn, _stack in scan(src):
            body = src[s + 1: e - 1]
            if not has_cjk(body):
                continue
            if kind == "q":
                why = classify_q(src, s, e, in_fn)
                if why.startswith("identity") or why == "type/import":
                    poisoned.add(body)
                    if args.verbose:
                        print(f"poison {rel}:{src.count(chr(10), 0, s) + 1} {why} {body!r}", file=sys.stderr)
                items.append((s, e, kind, why, body))
            else:
                pre = src[:s].rstrip()
                if re.search(r"\btf?\($", pre):
                    continue
                if not in_fn and not in_arrow_expr(src, s):
                    items.append((s, e, kind, "module level", body))
                    continue
                parts = template_parts(body)
                items.append((s, e, kind, "tpl" if parts else "complex template", body))
        plans[rel] = items

    changed = 0
    for rel, path, src in files:
        edits = []
        for s, e, kind, why, body in plans[rel]:
            if why in ("wrap", "attr", "tpl") and body in poisoned:
                reasons["text used as identity elsewhere"] += 1
                continue
            reasons[why.split(":")[0]] += 1
            quote = src[s]
            if why == "wrap":
                edits.append((s, e, f"t({src[s:e]})"))
            elif why == "attr":
                edits.append((s, e, "{t(" + src[s:e] + ")}"))
            elif why == "tpl":
                key, exprs = template_parts(body)
                edits.append((s, e, "tf('" + key + "', [" + ", ".join(exprs) + "])"))
        # JSX text: whole text lines and inline >text< segments outside strings/comments
        string_spans = [(s, e) for _k, s, e, _f, _st in scan(src)]

        def in_string(at: int) -> bool:
            return any(a <= at < b for a, b in string_spans)

        if rel.endswith(".tsx"):
            pos = 0
            lines = src.split("\n")
            for idx, line in enumerate(lines):
                start = pos
                pos += len(line) + 1
                stripped = line.strip()
                if not has_cjk(stripped) or stripped.startswith(("//", "*", "/*", "{/*")):
                    continue
                if in_string(start + len(line) - len(line.lstrip())):
                    continue
                # inline >text< segments
                for m in re.finditer(r">([^<>]*?[㐀-鿿][^<>]*?)<", line):
                    seg = m.group(1)
                    at = start + m.start(1)
                    if in_string(at) or "=>" in line[:m.start()] and "<" not in line[:m.start()]:
                        continue
                    rep = jsx_text_edit(seg)
                    if rep and not (seg.strip() in poisoned):
                        lead = seg[: len(seg) - len(seg.lstrip())]
                        trail = seg[len(seg.rstrip()):]
                        edits.append((at, at + len(seg), lead + rep + trail))
                        reasons["jsx text"] += 1
                if "<" in stripped or ">" in stripped:
                    continue
                prev = next((lines[k].strip() for k in range(idx - 1, -1, -1) if lines[k].strip()), "")
                nxt = next((lines[k].strip() for k in range(idx + 1, len(lines)) if lines[k].strip()), "")
                if not (prev.endswith(">") or prev.endswith("}") or has_cjk(prev)) or not nxt.startswith(("<", "{")):
                    continue
                if prev.endswith("}") and not prev.startswith("{"):
                    continue
                rep = jsx_text_edit(stripped)
                if rep and stripped not in poisoned:
                    lead = line[: len(line) - len(line.lstrip())]
                    edits.append((start, start + len(line), lead + rep))
                    reasons["jsx text line"] += 1
        if not edits:
            continue
        edits.sort(reverse=True)
        out = src
        last = len(out) + 1
        for s, e, rep in edits:
            if e > last:
                continue  # overlapping edit
            out = out[:s] + rep + out[e:]
            last = s
        if out == src:
            continue
        needs = [n for n in ("t", "tf") if re.search(rf"(?<![\w.]){n}\(", out) and not re.search(rf"(?<![\w.]){n}\(", src)]
        if needs:
            rel_import = os.path.relpath(I18N.with_suffix(""), path.parent).replace(os.sep, "/")
            if not rel_import.startswith("."):
                rel_import = "./" + rel_import
            stmt = f"import {{ {', '.join(needs)} }} from '{rel_import}';\n"
            imports = list(re.finditer(r"^import [^;]*;\n", out, re.M))
            at = imports[-1].end() if imports else 0
            out = out[:at] + stmt + out[at:]
        changed += 1
        if not args.dry_run:
            path.write_text(out, encoding="utf-8")
    print(f"web: {changed} files changed", file=sys.stderr)
    for k, v in reasons.most_common():
        print(f"  {v:5} {k}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
