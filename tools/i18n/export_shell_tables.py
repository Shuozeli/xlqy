#!/usr/bin/env python3
"""Compile `data/i18n/en/ui.launcher.json` into the launcher and Electron shells.

The launcher page (`launcher/ui`, plain scripts, no build step) and the
Electron main process (`desktop/electron`, CommonJS) cannot include the
Rust tables, so this writes one generated script per shell with the
validated English table and a small runtime (exact lookup, `${}`/`{}`
template fill and template matching of finished messages, same rules as
`build_support/i18n_text.rs`). The JSON declaration is a build input only;
nothing reads or serves JSON at runtime.

    uv run tools/i18n/export_shell_tables.py [--check]

`--check` fails (exit 1) when a generated file is out of date.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from i18n_common import has_cjk, placeholders, read_json, sha256  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
CATALOG = ROOT / "data/i18n/en/ui.launcher.json"
GLOSSARY = ROOT / "data/i18n/en/glossary.json"
# Glossary names the shells show on their own (the Electron window title and
# dialog captions). Identity literals never become ui.launcher units.
SHELL_NAMES = ("仙侣奇缘",)
OUTPUTS = {
    "launcher/ui/i18n.js": "browser",
    "desktop/electron/i18n.js": "commonjs",
    # Native Windows uninstall message boxes (no webview).
    "launcher/crates/xlqy-launcher-core/src/i18n_table.rs": "rust",
}

RUNTIME = r"""
  var TOKEN = /\{\{|\}\}|\{[A-Za-z0-9_]*(?::[A-Za-z0-9<>^+\-#.?$_ ]*)?\}|\$\{[^}]*\}|%[0-9.\-]*[sdufxXc]|<[bB][rR]>|<\/[cC][oO][lL][oO][rR]>|<[cC][oO][lL][oO][rR]=[0-9, ]*>/g;
  var BY_SOURCE = {};
  var TEMPLATES = [];
  EN.forEach(function (pair) {
    BY_SOURCE[pair[0]] = pair[1];
    if (captures(pair[0]).length) TEMPLATES.push(pair);
  });
  TEMPLATES.sort(function (a, b) { return literalHanzi(b[0]) - literalHanzi(a[0]); });

  function captures(text) {
    var out = [];
    var m;
    TOKEN.lastIndex = 0;
    while ((m = TOKEN.exec(text))) {
      var s = m[0];
      if (s === "{{" || s === "}}" || s.charAt(0) === "<") continue;
      out.push({ start: m.index, end: m.index + s.length, text: s });
    }
    return out;
  }
  function unescape(text) { return text.split("{{").join("{").split("}}").join("}"); }
  function literalHanzi(template) {
    var stripped = template;
    captures(template).reverse().forEach(function (t) {
      stripped = stripped.slice(0, t.start) + stripped.slice(t.end);
    });
    return (stripped.match(/[㐀-鿿]/g) || []).length;
  }
  function split(text, literals, values) {
    if (!literals.length) return text === "";
    var literal = literals[0];
    var later = literals.slice(1);
    if (!later.length) {
      if (text.length >= literal.length && text.slice(text.length - literal.length) === literal) {
        values.push(text.slice(0, text.length - literal.length));
        return true;
      }
      return false;
    }
    if (literal === "") return false;
    var from = 0;
    var at;
    while ((at = text.indexOf(literal, from)) >= 0) {
      values.push(text.slice(0, at));
      if (split(text.slice(at + literal.length), later, values)) return true;
      values.pop();
      from = at + 1;
    }
    return false;
  }
  function matchTemplate(template, formatted) {
    var caps = captures(template);
    var literals = [];
    var cursor = 0;
    caps.forEach(function (t) { literals.push(unescape(template.slice(cursor, t.start))); cursor = t.end; });
    literals.push(unescape(template.slice(cursor)));
    if (formatted.slice(0, literals[0].length) !== literals[0]) return null;
    var values = [];
    return split(formatted.slice(literals[0].length), literals.slice(1), values) ? values : null;
  }
  function render(source, target, values) {
    var names = captures(source).map(function (t) { return t.text; });
    if (names.length !== values.length) return null;
    var used = names.map(function () { return false; });
    var out = "";
    var cursor = 0;
    var caps = captures(target);
    for (var i = 0; i < caps.length; i++) {
      out += unescape(target.slice(cursor, caps[i].start));
      var index = -1;
      for (var j = 0; j < names.length; j++) {
        if (!used[j] && names[j] === caps[i].text) { index = j; break; }
      }
      if (index < 0) return null;
      used[index] = true;
      out += String(values[index]);
      cursor = caps[i].end;
    }
    return out + unescape(target.slice(cursor));
  }
  function english(locale) { return locale === "en"; }

  /** Static text `source` (its Chinese literal is the key). */
  function t(locale, source) {
    if (!english(locale)) return source;
    return Object.prototype.hasOwnProperty.call(BY_SOURCE, source) ? BY_SOURCE[source] : source;
  }
  /** Template `source` (`${x}` / `{}` parts) filled with `values` in order. */
  function tf(locale, source, values) {
    var target = english(locale) && Object.prototype.hasOwnProperty.call(BY_SOURCE, source) ? BY_SOURCE[source] : source;
    var out = render(source, target, values);
    if (out === null) out = render(source, source, values);
    return out === null ? source : out;
  }
  var CJK = /[㐀-鿿]/;
  /**
   * A finished message (for example from Rust): exact entry, else the most
   * specific template. A Chinese value composed into a template (a list of
   * problems, a hint sentence) is translated line by line as a message of its
   * own; a value is shorter than its text, so this ends.
   */
  function message(locale, text) {
    if (!english(locale) || typeof text !== "string") return text;
    if (Object.prototype.hasOwnProperty.call(BY_SOURCE, text)) return BY_SOURCE[text];
    for (var i = 0; i < TEMPLATES.length; i++) {
      if (literalHanzi(TEMPLATES[i][0]) < 2) break;
      var values = matchTemplate(TEMPLATES[i][0], text);
      if (values) {
        values = values.map(function (value) {
          if (!CJK.test(value) || value.length >= text.length) return value;
          return value.split("\n").map(function (line) { return message(locale, line); }).join("\n");
        });
        var out = render(TEMPLATES[i][0], TEMPLATES[i][1], values);
        if (out !== null) return out;
      }
    }
    return text;
  }
  var api = { t: t, tf: tf, message: message, size: EN.length };
"""


def js_text(text: str) -> str:
    """A JS string literal body as the running script sees it (`\\n`)."""
    return text.replace("\\n", "\n")


def load_pairs() -> list[list[str]]:
    doc = read_json(CATALOG)
    if doc.get("schema_version") != 1 or doc.get("domain") != "ui.launcher" or doc.get("locale") != "en":
        raise SystemExit(f"{CATALOG}: unknown schema/domain/locale")
    pairs = {}
    for entry in doc["entries"]:
        source, target = entry["source"], entry["target"]
        if sha256(source) != entry["source_sha256"]:
            raise SystemExit(f"{CATALOG}: stale hash for {entry['key']!r}")
        if has_cjk(target) or any(not (c == "\n" or " " <= c <= "~") for c in target):
            raise SystemExit(f"{CATALOG}: non-ASCII target for {entry['key']!r}")
        if sorted(placeholders(source)) != sorted(placeholders(target)):
            raise SystemExit(f"{CATALOG}: placeholder mismatch for {entry['key']!r}")
        # JS sources are recorded as written (`\n` escapes), the shells look
        # texts up as they are at runtime (real line breaks); the model
        # already answered with real line breaks.
        pairs[js_text(source)] = js_text(target)
    glossary = read_json(GLOSSARY)
    if glossary.get("schema_version") != 1 or glossary.get("domain") != "glossary":
        raise SystemExit(f"{GLOSSARY}: unknown schema/domain")
    names = {e["source"]: e["target"] for e in glossary["entries"] if e["source"] in SHELL_NAMES}
    for name in SHELL_NAMES:
        if name not in names:
            raise SystemExit(f"{GLOSSARY}: no entry for shell name {name!r}")
        pairs.setdefault(name, names[name])
    return [[s, pairs[s]] for s in sorted(pairs)]


def rust_string(text: str) -> str:
    out = text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
    return f'"{out}"'


def render_rust(pairs: list[list[str]]) -> str:
    rows = "".join(f"    ({rust_string(s)}, {rust_string(t)}),\n" for s, t in pairs)
    return ("// @generated by tools/i18n/export_shell_tables.py from data/i18n/en/ui.launcher.json.\n"
            "// Do not edit; rerun the tool after translating.\n\n"
            "/// (Chinese source, English) pairs, sorted by source.\n"
            "pub const EN: &[(&str, &str)] = &[\n" + rows + "];\n")


def render_file(kind: str, pairs: list[list[str]]) -> str:
    if kind == "rust":
        return render_rust(pairs)
    table = json.dumps(pairs, ensure_ascii=True, indent=0)
    head = ("// @generated by tools/i18n/export_shell_tables.py from data/i18n/en/ui.launcher.json.\n"
            "// Do not edit; rerun the tool after translating. English UI text for this shell.\n")
    body = f"  var EN = {table};\n{RUNTIME}"
    if kind == "commonjs":
        return head + '"use strict";\n(function () {\n' + body + "  module.exports = api;\n})();\n"
    return head + '"use strict";\n(function () {\n' + body + "  window.xlqyI18n = api;\n})();\n"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    pairs = load_pairs()
    stale = []
    for rel, kind in OUTPUTS.items():
        text = render_file(kind, pairs)
        path = ROOT / rel
        if args.check:
            if not path.exists() or path.read_text(encoding="utf-8") != text:
                stale.append(rel)
        else:
            path.write_text(text, encoding="utf-8")
    if stale:
        print("out of date: " + ", ".join(stale) + " (run tools/i18n/export_shell_tables.py)", file=sys.stderr)
        return 1
    print(f"{len(pairs)} launcher strings", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
