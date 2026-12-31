"""AAA contracts for the Pages deploy tree of the web version."""

from __future__ import annotations

import gzip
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
  <link rel="icon" href="data:,">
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


def app_icon(root: Path) -> Path:
    folder = root / "icon"
    folder.mkdir()
    for name in ("favicon-16", "favicon-32", "favicon-192", "apple-touch-icon"):
        (folder / f"{name}.png").write_bytes(b"\x89PNG " + name.encode())
    return folder


def test_finish_puts_the_app_icon_next_to_the_page(tmp_path: Path) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)

    # Act
    finish(tree, WS, "https://game.example.test", app_icon=app_icon(tmp_path))

    # Assert
    html = (tree / "index.html").read_text(encoding="utf-8")
    named = web_deploy_tree.ICON_LINK.findall(html)
    assert named == ["favicon-16.png", "favicon-32.png", "favicon-192.png", "apple-touch-icon.png"]
    assert all((tree / name).read_bytes().startswith(b"\x89PNG") for name in named)
    assert "data:," not in html
    verify(tree, WS)
    (tree / "favicon-16.png").unlink()
    with pytest.raises(TreeError, match="missing favicon-16.png"):
        verify(tree, WS)


def test_finish_stops_without_the_app_icon_it_was_given(tmp_path: Path) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)

    # Act / Assert
    with pytest.raises(TreeError, match="app_icon/make.py"):
        finish(tree, WS, "https://game.example.test", app_icon=tmp_path / "none")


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


def test_the_page_names_how_many_bytes_travel(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)

    # Act
    finish(tree, WS, "https://game.example.test")

    # Assert
    html = (tree / "index.html").read_text(encoding="utf-8")
    packed = int(re.search(r'<meta name="xlqy-wasm-packed" content="(\d+)">', html).group(1))
    assert packed == sum(len(gzip.compress(p.read_bytes(), 6)) for p in tree.glob("*.wasm"))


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


def _write_test_signing_key(root: Path, seed_hex: str) -> Path:
    key_dir = root / "keys"
    key_dir.mkdir(parents=True, exist_ok=True)
    key_dir.chmod(0o700)
    key_path = key_dir / "release-ed25519.key"
    key_path.write_text(f"XLQY-DIST-ED25519-SECRET-V1\n{seed_hex}\n", encoding="utf-8")
    key_path.chmod(0o600)
    return key_path


def test_rfc8032_ed25519_matches_standard_vector_and_rejects_forgery() -> None:
    # Arrange: RFC 8032 Section 7.1 TEST 1 + TEST 2
    seed1 = bytes.fromhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
    want_pub1 = bytes.fromhex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")
    want_sig1 = bytes.fromhex(
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155"
        "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    )

    # Act
    pub1 = web_deploy_tree.ed25519_pubkey(seed1)
    sig1 = web_deploy_tree.ed25519_sign(seed1, b"")

    # Assert
    assert pub1 == want_pub1
    assert sig1 == want_sig1
    assert web_deploy_tree.ed25519_verify(pub1, b"", sig1)
    assert not web_deploy_tree.ed25519_verify(pub1, b"x", sig1)


def test_finish_indexes_and_ed25519_signs_godot_main_pck(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)
    pck = b"GDPC\x02\x00\x00\x00xlqy-godot-ui-scripts"
    (tree / "godot").mkdir(parents=True)
    (tree / "godot/main.pck").write_bytes(pck)
    seed_hex = "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb"
    key_path = _write_test_signing_key(tmp_path, seed_hex)
    sha256_hex = hashlib.sha256(pck).hexdigest()
    expected_named = f"godot/main-{sha256_hex[:16]}.pck"

    # Act
    finish(tree, WS, "https://game.example.test", signing_key=str(key_path))
    summary = verify(tree, WS)

    # Assert
    assert summary["files"] == 13
    assert (tree / expected_named).read_bytes() == pck
    assert (tree / "godot/main.pck").read_bytes() == pck
    html = (tree / "index.html").read_text(encoding="utf-8")
    meta = re.search(r'<meta name="xlqy-godot-pck" content="([^"]*)">', html)
    assert meta is not None
    fields = meta.group(1).split()
    assert fields[:3] == [expected_named, str(len(pck)), sha256_hex]
    assert len(fields) == 4 and ":" in fields[3]
    headers_txt = (tree / "_headers").read_text(encoding="utf-8")
    assert f"/godot/main.pck\n  Cache-Control: {NO_CACHE}" in headers_txt
    assert f"/godot/main-*\n  Cache-Control: {IMMUTABLE}" in headers_txt


@pytest.mark.parametrize(
    "spoil, message",
    [
        (lambda t: next(t.glob("godot/main-*.pck")).write_bytes(b"GDPCtampered"), "size is not|sha256 does not match"),
        (
            lambda t: next(t.glob("godot/main-*.pck")).write_bytes(b"GDPC" + b"X" * 25),
            "sha256 does not match",
        ),
        (lambda t: next(t.glob("godot/main-*.pck")).unlink(), "names missing"),
        (lambda t: (t / "godot/main-0000000000000000.pck").write_bytes(b"GDPCx"), "stale named godot pck"),
        (
            lambda t: (t / "index.html").write_text(
                re.sub(
                    r"(:[0-9a-f]{126})[0-9a-f]{2}\">",
                    lambda m: m.group(1) + ("00" if not m.group(0).endswith('00">') else "ff") + '">',
                    (t / "index.html").read_text(),
                )
            ),
            "invalid Ed25519 signature",
        ),
    ],
)
def test_verify_rejects_tampered_godot_pck(tmp_path: Path, small_parts: None, spoil, message: str) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)
    pck = b"GDPC\x02\x00\x00\x00xlqy-godot-ui-scripts"
    (tree / "godot").mkdir(parents=True)
    (tree / "godot/main.pck").write_bytes(pck)
    key_path = _write_test_signing_key(
        tmp_path, "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb"
    )
    finish(tree, WS, "https://game.example.test", signing_key=str(key_path))
    spoil(tree)

    # Act / Assert
    with pytest.raises(TreeError, match=message):
        verify(tree, WS)


def test_finish_rejects_godot_pck_with_build_machine_path(tmp_path: Path, small_parts: None) -> None:
    # Arrange
    tree = trunk_tree(tmp_path)
    (tree / "godot").mkdir(parents=True)
    (tree / "godot/main.pck").write_bytes(b"GDPC/Users/dev/godot/scripts/Main.gd")

    # Act / Assert
    with pytest.raises(TreeError, match="build-machine path"):
        finish(tree, WS, "https://game.example.test")
