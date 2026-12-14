"""AAA contracts for the Pages deploy tree of the web version."""

from __future__ import annotations

import hashlib
import re
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parent))

import web_deploy_tree  # noqa: E402
from web_deploy_tree import IMMUTABLE, NO_CACHE, TreeError, finish, verify  # noqa: E402

PAGE = """<!doctype html>
<html lang="zh">
<head>
  <meta name="xlqy-asset-base" content="">
<script type="module">
import init, * as bindings from '/xlqy-bevy-0123456789abcdef.js';
const wasm = await init({ module_or_path: '/xlqy-bevy-0123456789abcdef_bg.wasm' });
</script>
<link rel="modulepreload" href="/xlqy-bevy-0123456789abcdef.js" crossorigin="anonymous"><link rel="preload" href="/xlqy-bevy-0123456789abcdef_bg.wasm" crossorigin="anonymous" as="fetch" type="application/wasm"></head>
<body><div id="xlqy-loading"></div><script>window.xlqyLoading = loader;</script></body>
</html>
"""
WS = "wss://game.example.test/ws"
SNIPPETS = "snippets/xlqy-bevy-fedcba9876543210"
GLUE = f"""import {{ a }} from './{SNIPPETS}/inline0.js';
import * as import1 from "./{SNIPPETS}/inline0.js"
const imports = {{ "./{SNIPPETS}/inline0.js": import1 }};
export default imports;
"""


def glue_of(tree: Path) -> str:
    """The one glue file `finish` left in the tree."""
    (glue,) = tree.glob("xlqy-bevy-*.js")
    return glue.name


def trunk_tree(root: Path, wasm: bytes = bytes(range(40))) -> Path:
    tree = root / "tree"
    (tree / "assets/packs").mkdir(parents=True)
    (tree / "snippets/xlqy-bevy-fedcba9876543210").mkdir(parents=True)
    (tree / "index.html").write_text(PAGE, encoding="utf-8")
    (tree / "xlqy-bevy-0123456789abcdef.js").write_text(GLUE, encoding="utf-8")
    (tree / "xlqy-bevy-0123456789abcdef_bg.wasm").write_bytes(wasm)
    (tree / "snippets/xlqy-bevy-fedcba9876543210/inline0.js").write_text("x", encoding="utf-8")
    (tree / "assets/content-index.bin").write_bytes(b"XLQYWIX1" + (2).to_bytes(4, "little"))
    (tree / "assets/packs/00.xpk").write_bytes(b"p")
    return tree


@pytest.fixture
def small_parts(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(web_deploy_tree, "WASM_PART_BYTES", 16)


def test_finish_splits_the_module_and_the_page_joins_it(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)

    # Act
    finish(tree, WS, "https://game.example.test")

    # Assert
    parts = sorted(p.name for p in tree.glob("*.wasm"))
    assert len(parts) == 3 and all(".part" in name for name in parts)
    assert b"".join((tree / name).read_bytes() for name in parts) == bytes(range(40))
    html = (tree / "index.html").read_text(encoding="utf-8")
    listed = re.search(r'<meta name="xlqy-wasm-parts" content="([^"]*)">', html).group(1)
    assert [entry.split(" ")[0] for entry in listed.split(", ")] == ["/" + name for name in parts]
    assert sum(int(entry.split(" ")[1]) for entry in listed.split(", ")) == 40
    assert "_bg.wasm'" not in html and '_bg.wasm"' not in html
    assert f'<meta name="xlqy-ws-url" content="{WS}">' in html
    # The loader starts the parts itself (a preload would be fetched twice).
    assert 'as="fetch" type="application/wasm"' not in html


def test_the_page_joins_the_parts_through_the_startup_loading_bar(
    tmp_path: Path, small_parts: None
) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)

    # Act
    finish(tree, WS, "https://game.example.test")

    # Assert
    html = (tree / "index.html").read_text(encoding="utf-8")
    assert "const xlqyWasm = () => window.xlqyLoading.wasmFromPage();" in html
    assert html.index("const xlqyWasm") < html.index("init({ module_or_path: xlqyWasm() })")
    assert "arrayBuffer()" not in html


def test_the_glue_is_imported_through_the_loader_with_origin_fallback(
    tmp_path: Path, small_parts: None
) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)

    # Act
    finish(tree, WS, "https://game.example.test")

    # Assert
    html = (tree / "index.html").read_text(encoding="utf-8")
    assert "import init, * as bindings from" not in html
    assert f"const bindings = await window.xlqyLoading.module('/{glue_of(tree)}');" in html
    assert "const init = bindings.default;" in html
    # Relative preload: on a mirror page under a sub path it resolves there.
    assert f'<link rel="modulepreload" href="{glue_of(tree)}"' in html


def test_a_changed_snippet_changes_every_path_that_leads_to_it(
    tmp_path: Path, small_parts: None
) -> None:
    # Arrange: two releases whose snippet directory has the same name but
    # different code, as wasm-bindgen produces them.
    old, new = trunk_tree(tmp_path / "old"), trunk_tree(tmp_path / "new")
    (new / SNIPPETS / "inline0.js").write_text("y", encoding="utf-8")

    # Act
    for tree in (old, new):
        finish(tree, WS, "https://game.example.test")

    # Assert: no cached file of the old release answers the new page.
    def code(tree: Path) -> set[str]:
        return {p.relative_to(tree).as_posix() for p in tree.glob("snippets/*/*")} | {glue_of(tree)}

    assert not code(old) & code(new)
    (snippet,) = new.glob("snippets/*/inline0.js")
    path = snippet.relative_to(new).as_posix()
    glue = (new / glue_of(new)).read_text(encoding="utf-8")
    assert f"from './{path}'" in glue and f'from "./{path}"' in glue
    # The key is the module name the WASM module imports from: unchanged.
    assert f'"./{SNIPPETS}/inline0.js": import1' in glue


def test_verify_rejects_code_not_named_by_its_content(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)
    finish(tree, WS, "https://game.example.test")
    (snippet,) = tree.glob("snippets/*/inline0.js")
    snippet.write_text("changed after naming", encoding="utf-8")

    # Act
    with pytest.raises(TreeError) as rejected:
        verify(tree, WS)

    # Assert
    assert "not named by its content" in str(rejected.value.code)


def test_finish_names_mirrors_and_the_backup_entry(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)

    # Act
    finish(
        tree,
        WS,
        "https://game.example.test",
        mirrors="https://mirror.example.test/web, https://cdn2.example.test",
        fallback_entry="https://mirror.example.test/web/",
    )

    # Assert
    html = (tree / "index.html").read_text(encoding="utf-8")
    assert (
        '<meta name="xlqy-mirror-bases" content="https://mirror.example.test/web,https://cdn2.example.test">'
        in html
    )
    assert '<meta name="xlqy-fallback-entry" content="https://mirror.example.test/web/">' in html
    verify(tree, WS)


def test_finish_without_mirrors_leaves_the_metas_empty(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)

    # Act
    finish(tree, WS, "https://game.example.test")

    # Assert
    html = (tree / "index.html").read_text(encoding="utf-8")
    assert '<meta name="xlqy-mirror-bases" content="">' in html
    assert '<meta name="xlqy-fallback-entry" content="">' in html


@pytest.mark.parametrize("bad", ["ftp://mirror.test", "mirror.test/web", 'https://a.test/"><script>'])
def test_finish_rejects_a_mirror_that_is_not_an_http_url(tmp_path: Path, small_parts: None, bad: str) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)

    # Act / Assert
    with pytest.raises(TreeError, match="mirror"):
        finish(tree, WS, "https://game.example.test", mirrors=bad)


def test_headers_make_hashed_files_immutable_and_the_page_revalidate(
    tmp_path: Path, small_parts: None
) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)

    # Act
    finish(tree, WS, "https://game.example.test")

    # Assert
    rules = (tree / "_headers").read_text(encoding="utf-8").split("\n\n")
    by_path = {rule.splitlines()[0]: rule for rule in rules if rule.strip()}
    for path in ("/", "/index.html", "/assets/content-index.bin"):
        assert NO_CACHE in by_path[path]
    for path in (
        "/assets/packs/*",
        "/assets/index/*",
        "/assets/content-index-*",
        "/snippets/*",
        f"/{glue_of(tree)}",
    ):
        assert IMMUTABLE in by_path[path]
    assert sum(1 for path in by_path if path.endswith(".wasm")) == 3
    assert "/assets/*" not in by_path  # would join Cache-Control values
    assert "json" not in "".join(rules).lower()
    # Another origin's page (a mirror's) may fetch the same files.
    assert "Access-Control-Allow-Origin: *" in by_path["/*"]


def test_verify_accepts_a_finished_tree(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)
    finish(tree, WS, "https://game.example.test")

    # Act
    summary = verify(tree, WS)

    # Assert
    assert summary["packs"] == 1
    # page, glue, 3 parts, snippet, index, named index, pack, kill switch, _headers
    assert summary["files"] == 11


def test_finish_names_a_content_hashed_index_in_the_page(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)
    index = (tree / "assets/content-index.bin").read_bytes()
    expected = f"content-index-{hashlib.blake2b(index, digest_size=8).hexdigest()}.bin"

    # Act
    finish(tree, WS, "https://game.example.test")

    # Assert
    html = (tree / "index.html").read_text(encoding="utf-8")
    assert f'<meta name="xlqy-content-index" content="{expected}">' in html
    assert (tree / "assets" / expected).read_bytes() == index
    assert (tree / "assets/content-index.bin").read_bytes() == index  # Electron, old pages


def test_a_new_index_gets_a_new_name(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    first = trunk_tree(tmp_path / "a")
    second = trunk_tree(tmp_path / "b")
    (second / "assets/content-index.bin").write_bytes(b"XLQYWIX1" + (2).to_bytes(4, "little") + b"new")

    # Act
    finish(first, WS, "https://game.example.test")
    finish(second, WS, "https://game.example.test")

    # Assert
    named = [sorted(p.name for p in t.glob("assets/content-index-*.bin")) for t in (first, second)]
    assert len(named[0]) == len(named[1]) == 1 and named[0] != named[1]


def test_the_old_service_worker_is_replaced_by_a_kill_switch(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)

    # Act
    finish(tree, WS, "https://game.example.test")

    # Assert
    worker = (tree / "service-worker.js").read_text(encoding="utf-8")
    assert "unregister()" in worker and "caches.delete" in worker
    assert '"fetch"' not in worker
    assert "navigator.serviceWorker.controller" in (tree / "index.html").read_text(encoding="utf-8")
    assert "/service-worker.js\n  Cache-Control: no-cache" in (tree / "_headers").read_text(encoding="utf-8")


@pytest.mark.parametrize(
    "spoil, message",
    [
        (lambda t: (t / "assets/data.json").write_text("{}"), "JSON"),
        (lambda t: (t / "app.js.map").write_text("m"), "source map"),
        (lambda t: (t / "x.js").write_text("JSON.parse(a)"), "JSON.parse"),
        (lambda t: (t / "assets/content-index.bin").write_bytes(b"XLQYWIX1\x01\0\0\0"), "v2"),
        (lambda t: next(t.glob("*.part1-*.wasm")).unlink(), "missing wasm part"),
        (lambda t: next(t.glob("*.part1-*.wasm")).write_bytes(b"x"), "size is not"),
        (lambda t: next(t.glob("*.part1-*.wasm")).write_bytes(b"/Users/dev/.cargo/registry/x.rs"), "build-machine path"),
        (lambda t: (t / "x.js").write_text("C:\\Users\\dev\\src\\main.rs"), "build-machine path"),
        (lambda t: next(t.glob("assets/content-index-*.bin")).unlink(), "names missing"),
        (lambda t: next(t.glob("assets/content-index-*.bin")).write_bytes(b"x"), "does not match its name"),
        (lambda t: (t / "assets/content-index-0000000000000000.bin").write_bytes(b"x"), "stale named index"),
        (
            lambda t: (t / "index.html").write_text(
                re.sub(r'(xlqy-content-index" content=")[^"]*', r"\1content-index.bin", (t / "index.html").read_text())
            ),
            "bad xlqy-content-index",
        ),
        (
            lambda t: (t / "index.html").write_text(
                re.sub(r'<meta name="xlqy-content-index"[^>]*>', "", (t / "index.html").read_text())
            ),
            "0 xlqy-content-index metas",
        ),
        (
            lambda t: (t / "index.html").write_text(
                (t / "index.html").read_text().replace('<div id="xlqy-loading"></div>', "")
            ),
            "no startup loading bar",
        ),
    ],
)
def test_verify_rejects_a_spoiled_tree(tmp_path: Path, small_parts: None, spoil, message: str) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)
    finish(tree, WS, "https://game.example.test")
    spoil(tree)

    # Act / Assert
    with pytest.raises(TreeError, match=message):
        verify(tree, WS)


def test_verify_rejects_a_page_for_another_server(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)
    finish(tree, "wss://elsewhere.test/ws", "https://elsewhere.test")

    # Act / Assert
    with pytest.raises(TreeError, match="does not connect"):
        verify(tree, WS)


def test_verify_rejects_too_many_or_too_large_files(
    tmp_path: Path, small_parts: None, monkeypatch: pytest.MonkeyPatch
) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)
    finish(tree, WS, "https://game.example.test")
    monkeypatch.setattr(web_deploy_tree, "PAGES_FILE_LIMIT", 5)
    monkeypatch.setattr(web_deploy_tree, "PAGES_FILE_BYTES", 15)

    # Act / Assert
    with pytest.raises(TreeError, match=r"files > 5[\s\S]*> 25 MiB"):
        verify(tree, WS)


def test_finish_refuses_a_build_under_a_sub_path(tmp_path: Path) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)
    page = tree / "index.html"
    page.write_text(PAGE.replace("'/xlqy-bevy-", "'/xlqy-bevy-native/xlqy-bevy-"), encoding="utf-8")

    # Act / Assert
    with pytest.raises(TreeError, match="public-url /"):
        finish(tree, WS, "https://game.example.test")


def test_finish_rejects_a_module_with_a_build_machine_path(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path, wasm=b"\0asm" + b"/Users/dev/.cargo/registry/src/lib.rs" * 2)

    # Act / Assert
    with pytest.raises(TreeError, match="build-machine path"):
        finish(tree, WS, "https://game.example.test")

# Error reporting (client/web/observe): client/index.html's empty metas.
REPORTING_METAS = "".join(
    f'  <meta name="xlqy-sentry-{name}" content="">\n' for name in ("dsn", "environment", "release")
)
DSN = "https://k3y@o1.ingest.example.test/42"


def reporting_tree(root: Path) -> Path:
    tree = trunk_tree(root)
    page = tree / "index.html"
    html = page.read_text(encoding="utf-8")
    page.write_text(html.replace('<meta name="xlqy-asset-base" content="">\n', '<meta name="xlqy-asset-base" content="">\n' + REPORTING_METAS), encoding="utf-8")
    return tree


def test_finish_without_a_dsn_leaves_reporting_off(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = reporting_tree(tmp_path)

    # Act
    finish(tree, WS, "https://game.example.test", {"dsn": "", "environment": "production"})

    # Assert
    html = (tree / "index.html").read_text(encoding="utf-8")
    assert '<meta name="xlqy-sentry-dsn" content="">' in html
    assert verify(tree, WS, "")["files"] == 11


def test_finish_writes_dsn_release_and_environment(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = reporting_tree(tmp_path)
    reporting = {"dsn": DSN, "environment": "staging", "release": "xlqy@0.8.7+abc1234"}

    # Act
    finish(tree, WS, "https://game.example.test", reporting)

    # Assert
    html = (tree / "index.html").read_text(encoding="utf-8")
    assert f'<meta name="xlqy-sentry-dsn" content="{DSN}">' in html
    assert '<meta name="xlqy-sentry-environment" content="staging">' in html
    assert '<meta name="xlqy-sentry-release" content="xlqy@0.8.7+abc1234">' in html
    assert "sentry-tunnel" not in html
    verify(tree, WS, DSN)


def test_finish_rejects_a_value_that_is_not_a_dsn(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = reporting_tree(tmp_path)

    # Act / Assert
    with pytest.raises(TreeError, match="not a Sentry project DSN"):
        finish(tree, WS, "https://game.example.test", {"dsn": "https://o1.ingest.example.test/42"})


def test_verify_rejects_a_page_reporting_to_another_dsn(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = reporting_tree(tmp_path)
    finish(tree, WS, "https://game.example.test", {"dsn": DSN})

    # Act / Assert
    with pytest.raises(TreeError, match="not the expected DSN"):
        verify(tree, WS, "https://other@o1.ingest.example.test/7")


def test_reporting_defaults_come_from_the_environment() -> None:
    # Arrange
    env = {"XLQY_SENTRY_DSN": f" {DSN} ", "XLQY_SENTRY_ENVIRONMENT": "dev"}

    # Act
    reporting = web_deploy_tree.reporting_from_env(env)

    # Assert
    assert reporting == {"dsn": DSN, "environment": "dev", "release": ""}
