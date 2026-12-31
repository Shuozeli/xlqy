"""Tests of the offline web client builder (offline_html.py)."""

import gzip
import json
import re
import shutil
import subprocess
from pathlib import Path

import pytest

import offline_html

WASM = b"\0asm\x01\0\0\0" + b"body" * 100
GLUE = "/app-1.js"
PAGE = """<!doctype html><html><head>
<meta name="xlqy-asset-base" content="">
<meta name="xlqy-ws-url" content="wss://game.example.com/ws">
<meta name="xlqy-content-index" content="content-index-1.bin">
<meta name="xlqy-wasm-parts" content="/a.part0.wasm 8, /a.part1.wasm {rest}">
<meta name="xlqy-mirror-bases" content="https://web.example.com/web,https://b.example.com">
<script>
  document.querySelector('meta[name="xlqy-asset-base"]').content = location.href;
</script>
<script>window.kept = 1;</script>
<script type="module">
const xlqyWasm = () => window.xlqyLoading.wasmFromPage();
const bindings = await window.xlqyLoading.module('/app-1.js');
const init = bindings.default;
const wasm = await init({{ module_or_path: xlqyWasm() }});
window.started = wasm;
</script>
<link rel="modulepreload" href="app-1.js" crossorigin="anonymous"></head>
<body><canvas></canvas></body></html>
"""


@pytest.fixture
def tree(tmp_path: Path) -> Path:
    root = tmp_path / "tree"
    (root / "snippets").mkdir(parents=True)
    (root / "assets").mkdir()
    (root / "index.html").write_text(PAGE.format(rest=len(WASM) - 8))
    (root / "a.part0.wasm").write_bytes(WASM[:8])
    (root / "a.part1.wasm").write_bytes(WASM[8:])
    (root / "assets/content-index-1.bin").write_bytes(b"INDEX")
    (root / "snippets/one.js").write_text(
        "let next = 1;\nexport const LIMIT = 7;\nexport function bump() { return (next += 1); }\n"
        "export const CLOSE = '</script><!--';\n")
    (root / "snippets/two.js").write_text("let next = 40;\nexport function bump() { return (next += 1); }\n")
    (root / "app-1.js").write_text(
        "import { bump as first, LIMIT } from './snippets/one.js';\n"
        "import { bump } from './snippets/two.js';\n"
        'import * as import1 from "./snippets/one.js"\n'
        "let wasm;\n"
        "async function start(options) {\n"
        "  const body = await options.module_or_path;\n"
        "  wasm = [first(), bump(), LIMIT, import1.CLOSE, body.length];\n"
        "  return wasm;\n"
        "}\n"
        "function initSync() {}\n"
        "export { initSync, start as default };\n")
    return root


def script(page: str, opening: str) -> str:
    return re.search(re.escape(opening) + r"(.*?)</script>", page, re.S).group(1)


def test_the_page_carries_its_small_icons(tree: Path) -> None:
    # Arrange
    page = tree / "index.html"
    links = ('<link rel="icon" type="image/png" sizes="16x16" href="favicon-16.png?v=00">'
             '<link rel="icon" type="image/png" sizes="192x192" href="favicon-192.png?v=00">'
             '<link rel="apple-touch-icon" href="apple-touch-icon.png?v=00">')
    page.write_text(page.read_text().replace("</head>", links + "</head>"))
    (tree / "favicon-16.png").write_bytes(b"PNG")

    # Act
    built = offline_html.build(tree)

    # Assert
    assert '<link rel="icon" type="image/png" sizes="16x16" href="data:image/png;base64,UE5H">' in built
    assert "favicon-192" not in built and "apple-touch-icon" not in built


def test_page_names_the_mirror_and_downloads_no_program(tree: Path) -> None:
    # Act
    page = offline_html.build(tree)

    # Assert
    assert '<meta name="xlqy-asset-base" content="https://web.example.com/web">' in page
    assert '<meta name="xlqy-wasm-parts" content="">' in page
    assert '<meta name="xlqy-ws-url" content="wss://game.example.com/ws">' in page
    assert "modulepreload" not in page
    assert "location.href" not in page
    assert "window.kept = 1" in page


def test_page_holds_the_whole_wasm_and_index(tree: Path) -> None:
    # Arrange
    import base64

    # Act
    page = offline_html.build(tree)

    # Assert
    data = '<script type="application/octet-stream" id="{}">'
    wasm = base64.b64decode(script(page, data.format("xlqy-offline-wasm")))
    assert gzip.decompress(wasm) == WASM
    assert base64.b64decode(script(page, data.format("xlqy-offline-index"))) == b"INDEX"


@pytest.mark.skipif(shutil.which("node") is None, reason="needs node")
def test_inlined_program_starts_with_its_snippets_and_wasm(tree: Path, tmp_path: Path) -> None:
    # Arrange: the page's scripts under a small stand-in for the browser.
    page = offline_html.build(tree)
    data = '<script type="application/octet-stream" id="{}">'
    texts = {name: script(page, data.format(name)) for name in ("xlqy-offline-wasm", "xlqy-offline-index")}
    shim = [body for body in re.findall(r"<script>(.*?)</script>", page, re.S) if "wasmFromPage =" in body]
    program = tmp_path / "run.mjs"
    program.write_text(
        f"const texts = {json.dumps(texts)};\n"
        "globalThis.window = globalThis;\n"
        "const asked = [];\n"
        "window.fetch = async (url) => { asked.push(url); return new Response('net'); };\n"
        "window.xlqyLoading = { stage(name) { window.stage = name; } };\n"
        "globalThis.document = { getElementById: (id) => ({ textContent: texts[id] }),\n"
        "  querySelector: () => ({ content: 'content-index-1.bin' }) };\n"
        + shim[0]
        + script(page, '<script type="module">')
        + "\nconst index = await (await fetch('https://web.example.com/web/assets/content-index-1.bin')).text();\n"
        "const other = await (await fetch('https://web.example.com/web/assets/x.xpk')).text();\n"
        "console.log(JSON.stringify({ started, index, other, asked, stage }));\n")

    # Act
    result = subprocess.run(["node", str(program)], capture_output=True, text=True, timeout=60)

    # Assert
    assert result.returncode == 0, result.stderr
    assert json.loads(result.stdout) == {
        "started": [2, 41, 7, "</script><!--", len(WASM)],
        "index": "INDEX",
        "other": "net",
        "asked": ["https://web.example.com/web/assets/x.xpk"],
        "stage": "start",
    }


@pytest.mark.parametrize(
    ("file", "old", "new", "message"),
    [
        ("snippets/two.js", "let next", "import './x.js';\nlet next", "imports other modules"),
        ("snippets/two.js", "export function", "export default function", "export form"),
        ("app-1.js", "let wasm;", "import z from 'z';", "import this tool does not know"),
        ("index.html", "a.part1.wasm ", "a.part1.wasm 1", "the page says"),
        ("index.html", "wss://", "ws://", "no wss:// game server"),
    ],
)
def test_unknown_tree_is_refused(tree: Path, file: str, old: str, new: str, message: str) -> None:
    # Arrange
    path = tree / file
    path.write_text(path.read_text().replace(old, new, 1))

    # Act / Assert
    with pytest.raises(offline_html.OfflineError, match=message):
        offline_html.build(tree)
