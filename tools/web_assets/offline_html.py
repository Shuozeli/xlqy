#!/usr/bin/env python3
"""Build the offline web client: one HTML file the player opens by
double-click in their own browser (file://), with the whole program inside.

    offline_html.py build --tree <deploy tree> --out <file.html>

``--tree`` is a finished deploy tree (web_deploy_tree.py finish). From it the
file takes the page, the WASM (joined, gzipped, base64), the JS glue with its
snippets and the content index. Nothing of the program is downloaded: the only
network use is the game connection named by the page's ``xlqy-ws-url`` meta.
Pictures, maps and music come from the resource pack the player imports once
(client/web/asset_pack.js); a file the pack lacks is fetched from the first
mirror in ``xlqy-mirror-bases``.

Why everything is inlined instead of imported: on a file:// page the browser
refuses module imports and fetches of neighbouring files, so the glue and its
snippets become one inline module script. The tree's endpoints are copied as
they are; this tool knows no addresses of its own.
"""

from __future__ import annotations

import argparse
import base64
import gzip
import hashlib
import html
import re
import sys
from pathlib import Path

SNIPPET_EXPORT = re.compile(r"^export (async function|function|const|let|class) (\w+)", re.M)
ANY_EXPORT = re.compile(r"^export\b", re.M)
ANY_IMPORT = re.compile(r"^import\b.*$", re.M)
GLUE_NAMED = re.compile(r"""^import \{([^}]*)\} from ['"]\./([^'"]+)['"];?\s*$""", re.M)
GLUE_STAR = re.compile(r"""^import \* as (\w+) from ['"]\./([^'"]+)['"];?\s*$""", re.M)
GLUE_EXPORT = re.compile(r"^export \{([^}]*)\};?\s*$", re.M)
MODULE_SCRIPT = re.compile(r'<script type="module">(.*?)</script>', re.S)
PRELOAD = re.compile(r'<link rel="modulepreload"[^>]*>')
ASSET_BASE_SCRIPT = re.compile(
    r"<script>(?:(?!</script>).)*?xlqy-asset-base(?:(?!</script>).)*?</script>", re.S
)


ICON_LINK = re.compile(
    r'\s*<link rel="(?:icon|apple-touch-icon)"[^>]* href="((?:favicon|apple)[^"?]+)\?v=[0-9a-f]+">'
)


class OfflineError(Exception):
    pass


def meta(page: str, name: str) -> str:
    found = re.search(rf'<meta name="{re.escape(name)}" content="([^"]*)">', page)
    if not found:
        raise OfflineError(f"the page has no meta {name}")
    return html.unescape(found.group(1))


def set_meta(page: str, name: str, value: str) -> str:
    pattern = rf'(<meta name="{re.escape(name)}" content=")[^"]*(">)'
    page, count = re.subn(pattern, lambda m: m.group(1) + html.escape(value) + m.group(2), page)
    if count != 1:
        raise OfflineError(f"meta {name} appears {count} times")
    return page


def inline_icon(tree: Path, page: str) -> str:
    """The icon of the browser tab inside the page; the big ones, for home
    screens, are left out: a file cannot be put there."""

    def one(match: re.Match[str]) -> str:
        name = match.group(1)
        if name not in ("favicon-16.png", "favicon-32.png"):
            return ""
        text = base64.b64encode((tree / name).read_bytes()).decode("ascii")
        return re.sub(r'href="[^"]*"', f'href="data:image/png;base64,{text}"', match.group(0))

    return ICON_LINK.sub(one, page)


def wasm_bytes(tree: Path, page: str) -> bytes:
    """The WASM of the tree, joined from the parts the page lists."""
    body = b""
    for entry in meta(page, "xlqy-wasm-parts").split(","):
        path, size = entry.split()
        part = (tree / path.lstrip("/")).read_bytes()
        if len(part) != int(size):
            raise OfflineError(f"{path}: {len(part)} bytes, the page says {size}")
        body += part
    if body[:4] != b"\0asm":
        raise OfflineError("the joined parts are not a WASM module")
    return body


def wrap_snippet(name: str, source: str) -> str:
    """A snippet module as an expression returning its exports, so snippets
    keep their own scope next to each other and the glue."""
    if ANY_IMPORT.search(source):
        raise OfflineError(f"snippet {name} imports other modules")
    names = [match.group(2) for match in SNIPPET_EXPORT.finditer(source)]
    if len(names) != len(ANY_EXPORT.findall(source)):
        raise OfflineError(f"snippet {name} has an export form this tool does not know")
    body = SNIPPET_EXPORT.sub(r"\1 \2", source)
    return f"const {name} = (() => {{\n{body}\nreturn {{ {', '.join(names)} }};\n}})();"


def bundle_glue(tree: Path, glue_path: str) -> str:
    """The glue and its snippets as the body of one inline module script that
    leaves the glue's exports in ``window.xlqyOfflineBindings``."""
    source = (tree / glue_path.lstrip("/")).read_text(encoding="utf-8")
    snippets: dict[str, str] = {}

    def scope(path: str) -> str:
        return snippets.setdefault(path, f"xlqySnippet{len(snippets)}")

    def named(match: re.Match[str]) -> str:
        pairs = [part.strip() for part in match.group(1).split(",") if part.strip()]
        bound = ", ".join(re.sub(r"^(\w+)\s+as\s+(\w+)$", r"\1: \2", pair) for pair in pairs)
        return f"const {{ {bound} }} = {scope(match.group(2))};"

    source = GLUE_NAMED.sub(named, source)
    source = GLUE_STAR.sub(lambda m: f"const {m.group(1)} = {scope(m.group(2))};", source)
    left = ANY_IMPORT.search(source)
    if left:
        raise OfflineError(f"the glue has an import this tool does not know: {left.group(0)}")
    exports = GLUE_EXPORT.findall(source)
    if len(exports) != 1 or len(ANY_EXPORT.findall(source)) != 1:
        raise OfflineError("the glue must have exactly one export list")
    fields = []
    for pair in exports[0].split(","):
        parts = pair.split()
        if parts:
            fields.append(f"{parts[-1]}: {parts[0]}")
    source = GLUE_EXPORT.sub("", source)
    wrapped = [
        wrap_snippet(name, (tree / path).read_text(encoding="utf-8"))
        for path, name in snippets.items()
    ]
    # In a function of its own: the glue's names (`wasm`, ...) must not meet
    # those of the page's start-up code, which follows in the same script.
    glue = f"window.xlqyOfflineBindings = (() => {{\n{source}\nreturn {{ {', '.join(fields)} }};\n}})();"
    return "\n".join([*wrapped, glue])


# Runs after the loader is installed and before any module script: hands the
# page its inlined files. DecompressionStream needs Chrome 80 or later.
SHIM = """
(() => {
  const bytes = (id) => {
    const text = atob(document.getElementById(id).textContent);
    const out = new Uint8Array(text.length);
    for (let i = 0; i < text.length; i += 1) out[i] = text.charCodeAt(i);
    return out;
  };
  const indexName = document.querySelector('meta[name="xlqy-content-index"]').content;
  const network = window.fetch.bind(window);
  window.fetch = (input, init) => {
    const url = typeof input === "string" ? input : input && (input.url || String(input));
    if (indexName && String(url).split("?")[0].endsWith("/" + indexName)) {
      return Promise.resolve(new Response(bytes("xlqy-offline-index"), {
        status: 200, headers: { "content-type": "application/octet-stream" } }));
    }
    return network(input, init);
  };
  let wasm = null;
  const loader = window.xlqyLoading;
  loader.wasmFromPage = () => {
    if (!wasm) {
      const packed = new Blob([bytes("xlqy-offline-wasm")]).stream()
        .pipeThrough(new DecompressionStream("gzip"));
      wasm = new Response(packed).arrayBuffer().then((body) => new Uint8Array(body));
    }
    return wasm;
  };
  loader.module = async () => window.xlqyOfflineBindings;
  loader.stage("start");
})();
"""


def inline_script(source: str, attributes: str = "") -> str:
    """A script element whose text cannot end the element early."""
    safe = re.sub(r"</(script)", r"<\\/\1", source, flags=re.I).replace("<!--", r"<\!--")
    return f"<script{attributes}>{safe}</script>"


def data_script(identifier: str, data: bytes) -> str:
    text = base64.b64encode(data).decode("ascii")
    return f'<script type="application/octet-stream" id="{identifier}">{text}</script>'


def build(tree: Path) -> str:
    page = (tree / "index.html").read_text(encoding="utf-8")
    mirrors = [base.strip() for base in meta(page, "xlqy-mirror-bases").split(",") if base.strip()]
    if not mirrors:
        raise OfflineError("the tree names no mirror to take missing files from")
    if not meta(page, "xlqy-ws-url").startswith("wss://"):
        raise OfflineError("the tree names no wss:// game server")
    index_name = meta(page, "xlqy-content-index")
    index = (tree / "assets" / index_name).read_bytes()
    wasm = wasm_bytes(tree, page)

    modules = MODULE_SCRIPT.findall(page)
    if len(modules) != 1:
        raise OfflineError(f"expected one module script, found {len(modules)}")
    start = modules[0]
    glue = re.search(r"xlqyLoading\.module\('([^']+)'\)", start)
    if not glue:
        raise OfflineError("the start-up script does not import the glue")

    page, removed = ASSET_BASE_SCRIPT.subn("", page, count=1)
    if removed != 1:
        raise OfflineError("the script that sets the asset base is missing")
    page = inline_icon(tree, PRELOAD.sub("", page))
    page = set_meta(page, "xlqy-asset-base", mirrors[0].rstrip("/"))
    page = set_meta(page, "xlqy-wasm-parts", "")
    page = MODULE_SCRIPT.sub("", page, count=1)
    payload = "\n".join([
        data_script("xlqy-offline-index", index),
        data_script("xlqy-offline-wasm", gzip.compress(wasm, compresslevel=9, mtime=0)),
        inline_script(SHIM),
        inline_script(bundle_glue(tree, glue.group(1)) + "\n" + start, ' type="module"'),
    ])
    head, tail, rest = page.rpartition("</body>")
    if not tail:
        raise OfflineError("the page has no </body>")
    return f"{head}{payload}\n{tail}{rest}"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    command = parser.add_subparsers(dest="command", required=True).add_parser("build")
    command.add_argument("--tree", type=Path, required=True)
    command.add_argument("--out", type=Path, required=True)
    options = parser.parse_args(argv)
    try:
        page = build(options.tree)
    except (OfflineError, OSError) as error:
        print(f"offline_html: {error}", file=sys.stderr)
        return 1
    data = page.encode("utf-8")
    options.out.write_bytes(data)
    print(f"{options.out}: {len(data)} bytes, sha256 {hashlib.sha256(data).hexdigest()}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
