#!/usr/bin/env python3
"""Turn a trunk build + a packed asset export into a Cloudflare Pages Free
deploy tree for the web version, and verify one.

    web_deploy_tree.py finish --tree <dir> [--ws-url URL] [--server-http-base URL]
        [--sentry-dsn DSN] [--sentry-environment ENV] [--sentry-release REL]
        [--mirror-bases URL,URL] [--fallback-entry URL] [--app-icon DIR]
    web_deploy_tree.py verify --tree <dir> [--ws-url URL]

``<dir>`` holds the trunk output (built with ``--public-url /``) at its root
and the ``export_web_assets.py --pack`` output under ``assets/``. ``finish``:

* splits the WASM module (~36 MB, above the 25 MiB Pages file limit) into
  content-named parts (``<stem>.part<N>-<hash>.wasm``, served as
  ``application/wasm`` so Cloudflare still compresses them) and makes the
  page fetch (with the startup loading bar's byte progress), length-check
  and join them before ``init``;
* writes the production endpoints into the page (``xlqy-ws-url``,
  ``xlqy-server-http-base``); the asset base stays the page's own origin;
* lists the parts with their sizes (``xlqy-wasm-parts``): the loading bar
  starts them itself, with deadlines, retries, ``Range`` resume and origin
  fallback, and imports the JS glue the same way (no ``<link rel=preload>``
  for the parts, which would download them a second time);
* names about how many bytes the parts are on the way (``xlqy-wasm-packed``):
  servers compress them, and the bar counts what is really downloaded;
* names the mirror origins that serve the same tree (``xlqy-mirror-bases``,
  from ``--mirror-bases`` / ``XLQY_WEB_MIRROR_BASES``) and the backup entry
  page offered when loading fails (``xlqy-fallback-entry``, from
  ``--fallback-entry`` / ``XLQY_WEB_FALLBACK_ENTRY``); both empty = off;
* puts the app icon (``--app-icon``, the ``web`` folder made by
  tools/app_icon/make.py) next to the page, for browser tabs and home screens;
* fills the error-reporting metas (``xlqy-sentry-*``, from ``--sentry-*`` or
  ``XLQY_SENTRY_DSN`` / ``XLQY_SENTRY_ENVIRONMENT`` / ``XLQY_SENTRY_RELEASE``);
  an empty DSN leaves reporting off; events go straight to the DSN host
  (docs/architecture/client-observability.md);
* copies the content index to a content-named
  ``assets/content-index-<blake2b-64>.bin`` and names it in the page
  (``xlqy-content-index``), so the client never reads an index older than
  its page: a zone's Browser Cache TTL can rewrite the
  ``Cache-Control`` of ``.bin``/``.js`` files to ``max-age=14400`` whatever
  ``_headers`` says, and only the page itself is reliably ``no-cache``. The
  fixed ``assets/content-index.bin`` stays for the Electron shell (Node
  ``fetch`` has no HTTP cache) and pages loaded before this scheme;
* names the JS snippets and the glue by their content: wasm-bindgen's
  ``snippets/<crate>-<hash>/inline<N>.js`` keeps its path when the code in it
  changes, and the same path is served ``immutable``, so a returning browser
  (or the edge cache) would join an old snippet to a new glue and the module
  import fails. The directory becomes ``<crate>-<hash>-<blake2b-64>`` and the
  glue, whose imports change with it, ``<stem>-<blake2b-64>.js``;
* writes ``_headers``: every file readable cross-origin (a mirror's page
  falls back to this origin and the other way round); hashed files (WASM parts, JS glue, snippets, packs,
  shards, the named index) ``immutable`` for a year; the page, the fixed
  index and the retired worker ``no-cache`` (asked for; the zone may still
  override the last two); nothing else gets a cache rule (Pages joins the
  values of overlapping rules), and no JSON content type anywhere.

``verify`` (also run at the end of ``finish`` and on the deploy host) fails
on: more than 20,000 files, any file above 25 MiB, any JSON/source-map file,
``JSON.parse(``/``application/json`` in shipped JS/HTML, a missing or
mis-pointed endpoint, an unpacked (v1) index, a missing WASM part, a page
without the startup loading bar, or a
page whose named content index is missing, misnamed or not the fixed index,
or a snippet directory or glue file whose name is not its content's.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import html as html_text
import os
import re
import sys
from pathlib import Path

PAGES_FILE_LIMIT = 20_000
PAGES_FILE_BYTES = 25 * 1024 * 1024
WASM_PART_BYTES = 16 * 1024 * 1024
DEFAULT_WS_URL = os.environ.get("XLQY_GAME_WS_URL", "wss://game.example.com/ws")
DEFAULT_HTTP_BASE = os.environ.get("XLQY_GAME_HTTP_BASE", "https://game.example.com")
IMMUTABLE = "public, max-age=31536000, immutable"
NO_CACHE = "no-cache"
INDEX = "assets/content-index.bin"
INDEX_META = "xlqy-content-index"
# The page names the index by file name under `assets/` (the client accepts
# exactly this shape and fails closed on anything else).
NAMED_INDEX = re.compile(r"^content-index-[0-9a-f]{16}\.bin$")
INDEX_META_TAG = re.compile(r'<meta name="xlqy-content-index" content="([^"]*)">')
GODOT_PCK = "godot/main.pck"
GODOT_PCK_META = "xlqy-godot-pck"
GODOT_PCK_DOMAIN = "XLQY-GODOT-PCK-V1"
NAMED_GODOT_PCK = re.compile(r"^godot/main-[0-9a-f]{16}\.pck$")
GODOT_PCK_META_TAG = re.compile(r'<meta name="xlqy-godot-pck" content="([^"]*)">')
HEX_64 = re.compile(r"^[0-9a-f]{64}$")
HEX_128 = re.compile(r"^[0-9a-f]{128}$")
SECRET_KEY_HEADER = "XLQY-DIST-ED25519-SECRET-V1"
DEFAULT_SIGNING_KEY = os.environ.get("XLQY_RELEASE_SIGNING_KEY", "")
# Build-machine home paths (`/Users/<name>/.cargo/...`, `C:\\Users\\<name>\\...`)
# in panic and log locations. The release builds strip them with
# `--remap-path-prefix` (tools/release_rustflags.sh); a module that still
# carries one is rejected.
BUILD_PATHS = (b"/Users/", b"\\Users\\", b"\\users\\")
INIT = re.compile(r"init\(\{ module_or_path: '(/[^']+_bg\.wasm)' \}\)")
WASM_PRELOAD = re.compile(r'<link rel="preload" href="(/[^"]+_bg\.wasm)"[^>]*>')
GLUE = re.compile(r"window\.xlqyLoading\.module\('(/[^']+\.js)'\)")
TRUNK_IMPORT = re.compile(r"import init, \* as bindings from '(/[^']+\.js)';")
MODULE_PRELOAD = re.compile(r'<link rel="modulepreload" href="/([^"]+)"')
SNIPPET_IMPORT = re.compile(r"""from ['"]\./(snippets/[^'"]+)['"]""")
PARTS_META = re.compile(r'<meta name="xlqy-wasm-parts" content="([^"]*)">')
MIRROR_URL = re.compile(r"^https?://[A-Za-z0-9.\-]+(:\d+)?(/[A-Za-z0-9._~\-/]*)?$")
DEFAULT_MIRRORS = os.environ.get("XLQY_WEB_MIRROR_BASES", "")
DEFAULT_FALLBACK_ENTRY = os.environ.get("XLQY_WEB_FALLBACK_ENTRY", "")
NO_ICON = '<link rel="icon" href="data:,">'
ICON_LINK = re.compile(r'<link rel="(?:icon|apple-touch-icon)"[^>]* href="([^"?]+)\?v=[0-9a-f]{16}">')
ASSET_BASE_META = '<meta name="xlqy-asset-base" content="">'
BANNED_TEXT = (("JSON.parse(", "JSON.parse("), ("application/json", "application/json"))
# The page's startup loading bar (client/web/loading.js, inlined by trunk)
# fetches the parts listed in `xlqy-wasm-parts` as streams (retries,
# deadlines, Range resume, mirror fallback), shows the received bytes,
# joins and length-checks them, and shows a retry message on failure.
JOIN = """const xlqyWasm = () => window.xlqyLoading.wasmFromPage();
"""
LOADER_MARKERS = ('id="xlqy-loading"', "window.xlqyLoading = loader")
# Error reporting (client/web/observe): the page's empty metas, filled here.
SENTRY_METAS = ("dsn", "environment", "release")
SENTRY_DSN = re.compile(r"^https?://[A-Za-z0-9]+@[A-Za-z0-9.\-]+(:\d+)?(/[A-Za-z0-9._\-]+)*/\d+/?$")
SENTRY_META_TAG = re.compile(r'<meta name="xlqy-sentry-(dsn|environment|release)" content="([^"]*)">')


# Older web deployments registered `/service-worker.js`
# (scope `/`) that answered `/assets/...` from its own packs and Cache
# Storage. Browsers that ran it keep it until an update check: this script
# replaces it, clears its caches, unregisters itself and reloads its pages,
# and has no fetch handler, so nothing is intercepted any more. Its URL is
# fixed by those old registrations, so it cannot be versioned; it does not
# need to be: that worker was registered without `updateViaCache`, and a
# registration whose mode is not "all" fetches its main script with cache
# mode "no-cache" on every update check, so the zone's `max-age` on it
# delays nothing. The current page registers no worker at all.
RETIRED_WORKER = "service-worker.js"
KILL_SWITCH = """// Retires the old web service worker (see web_deploy_tree.py).
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => {
  event.waitUntil((async () => {
    for (const key of await caches.keys()) await caches.delete(key);
    await self.registration.unregister();
    for (const client of await self.clients.matchAll({ type: "window" })) client.navigate(client.url);
  })());
});
"""
# In the page: a page still controlled by the old worker unregisters it and
# reloads once, so its asset requests reach the network.
RETIRE_IN_PAGE = """<script>
  if (navigator.serviceWorker && navigator.serviceWorker.controller) {
    navigator.serviceWorker.getRegistrations().then(async (all) => {
      for (const registration of all) await registration.unregister();
      if (!sessionStorage.getItem("xlqy-sw-retired")) {
        sessionStorage.setItem("xlqy-sw-retired", "1");
        location.reload();
      }
    });
  }
</script>
"""


class TreeError(SystemExit):
    pass


def files_of(tree: Path) -> list[str]:
    result = []
    for root, _dirs, names in os.walk(tree):
        for name in names:
            result.append((Path(root) / name).relative_to(tree).as_posix())
    return sorted(result)


def build_path_problems(name: str, data: bytes) -> list[str]:
    return [f"{name}: embeds a build-machine path ({needle.decode()})" for needle in BUILD_PATHS if needle in data]


def split_wasm(tree: Path, wasm_url: str) -> tuple[list[tuple[str, int]], int]:
    """Replace the module by parts; returns their URLs and sizes, and the total."""
    source = tree / wasm_url.lstrip("/")
    data = source.read_bytes()
    stem = source.name[: -len(".wasm")]
    urls = []
    for number, start in enumerate(range(0, len(data), WASM_PART_BYTES)):
        chunk = data[start : start + WASM_PART_BYTES]
        digest = hashlib.blake2b(chunk, digest_size=8).hexdigest()
        name = f"{stem}.part{number}-{digest}.wasm"
        (source.parent / name).write_bytes(chunk)
        urls.append((f"{wasm_url.rsplit('/', 1)[0]}/{name}", len(chunk)))
    source.unlink()
    return urls, len(data)


def packed_size(tree: Path, parts: list[tuple[str, int]]) -> int:
    """About how many bytes the parts are on the way: the servers send them
    with brotli, which comes out about 5% below this gzip figure."""
    return sum(len(gzip.compress((tree / url.lstrip("/")).read_bytes(), 6)) for url, _size in parts)


def named_index(index: bytes) -> str:
    """The content-named file (under `assets/`) of one content index."""
    return f"content-index-{hashlib.blake2b(index, digest_size=8).hexdigest()}.bin"


def name_index(tree: Path) -> str:
    """Write the content-named copy of the index; returns its file name."""
    source = tree / INDEX
    if not source.is_file():
        raise TreeError(f"{INDEX}: missing (export with --pack into assets/)")
    data = source.read_bytes()
    name = named_index(data)
    for stale in source.parent.glob("content-index-*.bin"):
        stale.unlink()
    (source.parent / name).write_bytes(data)
    return name


# Pure standard-library RFC 8032 Ed25519 so `web_deploy_tree.py` needs zero
# third-party packages on build machines, CI runners, or remote deploy hosts.
_ED_P = (1 << 255) - 19
_ED_L = (1 << 252) + 27742317777372353535851937790883648493
_ED_D = (-121665 * pow(121666, _ED_P - 2, _ED_P)) % _ED_P
_ED_I = pow(2, (_ED_P - 1) // 4, _ED_P)


def _ed_xrecover(y: int, sign: int) -> int | None:
    if y >= _ED_P:
        return None
    y2 = (y * y) % _ED_P
    x2 = ((y2 - 1) * pow(_ED_D * y2 + 1, _ED_P - 2, _ED_P)) % _ED_P
    if x2 == 0:
        return None if sign else 0
    x = pow(x2, (_ED_P + 3) // 8, _ED_P)
    if (x * x - x2) % _ED_P != 0:
        x = (x * _ED_I) % _ED_P
    if (x * x - x2) % _ED_P != 0:
        return None
    if (x & 1) != sign:
        x = _ED_P - x
    return x


_ED_BY = (4 * pow(5, _ED_P - 2, _ED_P)) % _ED_P
_ED_BX = _ed_xrecover(_ED_BY, 0)
assert _ED_BX is not None
_ED_B = (_ED_BX, _ED_BY, 1, (_ED_BX * _ED_BY) % _ED_P)


def _ed_add(p1: tuple[int, int, int, int], p2: tuple[int, int, int, int]) -> tuple[int, int, int, int]:
    x1, y1, z1, t1 = p1
    x2, y2, z2, t2 = p2
    a = ((y1 - x1) * (y2 - x2)) % _ED_P
    b = ((y1 + x1) * (y2 + x2)) % _ED_P
    c = (2 * _ED_D * t1 * t2) % _ED_P
    d = (2 * z1 * z2) % _ED_P
    e = (b - a) % _ED_P
    f = (d - c) % _ED_P
    g = (d + c) % _ED_P
    h = (b + a) % _ED_P
    return (e * f) % _ED_P, (g * h) % _ED_P, (f * g) % _ED_P, (e * h) % _ED_P


def _ed_mul(s: int, pt: tuple[int, int, int, int]) -> tuple[int, int, int, int]:
    res = (0, 1, 1, 0)
    cur = pt
    while s > 0:
        if s & 1:
            res = _ed_add(res, cur)
        cur = _ed_add(cur, cur)
        s >>= 1
    return res


def _ed_encode(pt: tuple[int, int, int, int]) -> bytes:
    x, y, z, _t = pt
    zi = pow(z, _ED_P - 2, _ED_P)
    xp = (x * zi) % _ED_P
    yp = (y * zi) % _ED_P
    return (yp | ((xp & 1) << 255)).to_bytes(32, "little")


def _ed_decode(enc: bytes) -> tuple[int, int, int, int] | None:
    if len(enc) != 32:
        return None
    v = int.from_bytes(enc, "little")
    y = v & ((1 << 255) - 1)
    sign = (v >> 255) & 1
    x = _ed_xrecover(y, sign)
    if x is None:
        return None
    return x, y, 1, (x * y) % _ED_P


def ed25519_pubkey(seed: bytes) -> bytes:
    if len(seed) != 32:
        raise ValueError("Ed25519 seed must be 32 bytes")
    h = bytearray(hashlib.sha512(seed).digest()[:32])
    h[0] &= 248
    h[31] = (h[31] & 127) | 64
    a = int.from_bytes(h, "little")
    return _ed_encode(_ed_mul(a, _ED_B))


def ed25519_sign(seed: bytes, message: bytes) -> bytes:
    if len(seed) != 32:
        raise ValueError("Ed25519 seed must be 32 bytes")
    digest = hashlib.sha512(seed).digest()
    clamped = bytearray(digest[:32])
    clamped[0] &= 248
    clamped[31] = (clamped[31] & 127) | 64
    a = int.from_bytes(clamped, "little")
    prefix = digest[32:64]
    pub = _ed_encode(_ed_mul(a, _ED_B))
    r = int.from_bytes(hashlib.sha512(prefix + message).digest(), "little") % _ED_L
    r_enc = _ed_encode(_ed_mul(r, _ED_B))
    k = int.from_bytes(hashlib.sha512(r_enc + pub + message).digest(), "little") % _ED_L
    s = (r + k * a) % _ED_L
    return r_enc + s.to_bytes(32, "little")


def ed25519_verify(pubkey: bytes, message: bytes, signature: bytes) -> bool:
    if len(pubkey) != 32 or len(signature) != 64:
        return False
    r_enc, s_enc = signature[:32], signature[32:]
    s = int.from_bytes(s_enc, "little")
    if s >= _ED_L:
        return False
    a_pt = _ed_decode(pubkey)
    r_pt = _ed_decode(r_enc)
    if a_pt is None or r_pt is None:
        return False
    k = int.from_bytes(hashlib.sha512(r_enc + pubkey + message).digest(), "little") % _ED_L
    lhs = _ed_encode(_ed_mul(s, _ED_B))
    rhs = _ed_encode(_ed_add(r_pt, _ed_mul(k, a_pt)))
    return lhs == rhs


def load_ed25519_signing_seed(key_path: Path) -> bytes:
    if not key_path.is_file():
        raise TreeError(f"--signing-key: {key_path} does not exist")
    if os.name == "posix":
        mode = key_path.stat().st_mode & 0o777
        if mode & 0o077:
            raise TreeError(f"--signing-key: {key_path} has mode {mode:o}; secret keys must be 0600")
    lines = [ln.strip() for ln in key_path.read_text(encoding="utf-8").splitlines() if ln.strip()]
    if len(lines) != 2 or lines[0] != SECRET_KEY_HEADER or not HEX_64.match(lines[1].lower()):
        raise TreeError(f"--signing-key: {key_path} is not a valid {SECRET_KEY_HEADER} key")
    return bytes.fromhex(lines[1])


def godot_pck_signing_message(named_pck: str, size: int, sha256_hex: str) -> bytes:
    return f"{GODOT_PCK_DOMAIN}:{named_pck}:{size}:{sha256_hex}".encode("ascii")


def name_godot_pck(tree: Path, signing_key: str = "") -> str | None:
    """If `godot/main.pck` exists, write `godot/main-<sha16>.pck` and return its meta value."""
    source = tree / GODOT_PCK
    if not source.is_file():
        return None
    data = source.read_bytes()
    if len(data) < 4 or data[:4] != b"GDPC":
        raise TreeError(f"{GODOT_PCK}: not a Godot resource pack (missing GDPC magic)")
    leaked = build_path_problems(GODOT_PCK, data)
    if leaked:
        raise TreeError("\n  ".join([f"{GODOT_PCK} rejected:", *leaked]))
    sha256_hex = hashlib.sha256(data).hexdigest()
    named = f"godot/main-{sha256_hex[:16]}.pck"
    for stale in source.parent.glob("main-*.pck"):
        stale.unlink()
    (source.parent / Path(named).name).write_bytes(data)
    meta = f"{named} {len(data)} {sha256_hex}"
    key_str = signing_key.strip()
    if key_str:
        seed = load_ed25519_signing_seed(Path(key_str))
        pub_hex = ed25519_pubkey(seed).hex()
        sig_hex = ed25519_sign(seed, godot_pck_signing_message(named, len(data), sha256_hex)).hex()
        meta = f"{meta} {pub_hex}:{sig_hex}"
    return meta


def snippet_digest(directory: Path) -> str:
    """Digest of every file (path and bytes) of one snippet directory."""
    digest = hashlib.blake2b(digest_size=8)
    for name in files_of(directory):
        data = (directory / name).read_bytes()
        digest.update(f"{name}\0{len(data)}\0".encode())
        digest.update(data)
    return digest.hexdigest()


def glue_digest(data: bytes) -> str:
    return hashlib.blake2b(data, digest_size=8).hexdigest()


def name_code(tree: Path, html: str, glue_url: str) -> str:
    """Content-name the snippet directories and the glue; returns the page.

    Only the glue's `from` paths change. Its import object keeps the old paths
    as keys: they are the import module names inside the WASM module.
    """
    glue = tree / glue_url.lstrip("/")
    text = glue.read_text(encoding="utf-8")
    root = tree / "snippets"
    for directory in sorted(root.iterdir()) if root.is_dir() else []:
        named = f"{directory.name}-{snippet_digest(directory)}"
        old, new = f"snippets/{directory.name}/", f"snippets/{named}/"
        for quote in ("'", '"'):
            text = text.replace(f"from {quote}./{old}", f"from {quote}./{new}")
        html = html.replace(old, new)
        directory.rename(root / named)
    data = text.encode("utf-8")
    name = f"{glue.stem}-{glue_digest(data)}.js"
    glue.unlink()
    (tree / name).write_bytes(data)
    return html.replace(glue.name, name)


def code_name_problems(tree: Path, html: str, sizes: dict[str, int]) -> list[str]:
    """Snippets and glue are served immutable: their names must be content's."""
    problems = []
    root = tree / "snippets"
    for directory in sorted(root.iterdir()) if root.is_dir() else []:
        if not directory.name.endswith(f"-{snippet_digest(directory)}"):
            problems.append(f"snippets/{directory.name}: not named by its content")
    for glue in GLUE.findall(html):
        name = glue.lstrip("/")
        if name not in sizes:
            continue
        data = (tree / name).read_bytes()
        if not name.endswith(f"-{glue_digest(data)}.js"):
            problems.append(f"{name}: not named by its content")
        for path in SNIPPET_IMPORT.findall(data.decode("utf-8")):
            if path not in sizes:
                problems.append(f"{name}: imports missing {path}")
    return problems


def reporting_from_env(env: dict | None = None) -> dict[str, str]:
    """The ``--sentry-*`` defaults: XLQY_SENTRY_DSN etc. (empty = off)."""
    env = os.environ if env is None else env
    return {name: env.get(f"XLQY_SENTRY_{name.upper()}", "").strip() for name in SENTRY_METAS}


def fill_reporting(html: str, reporting: dict[str, str] | None) -> str:
    """Write the error-reporting metas; an empty DSN leaves all of them empty."""
    values = {name: (reporting or {}).get(name, "").strip() for name in SENTRY_METAS}
    if not values["dsn"]:
        return html
    if not SENTRY_DSN.match(values["dsn"]):
        raise TreeError("--sentry-dsn: not a Sentry project DSN (https://<key>@<host>/<project>)")
    values["environment"] = values["environment"] or "production"
    for name, value in values.items():
        empty = f'<meta name="xlqy-sentry-{name}" content="">'
        if html.count(empty) != 1:
            raise TreeError(f"index.html: no empty xlqy-sentry-{name} meta (page built before client/web/observe?)")
        html = html.replace(empty, f'<meta name="xlqy-sentry-{name}" content="{html_text.escape(value)}">', 1)
    return html


def reporting_problems(html: str, expected_dsn: str | None) -> list[str]:
    """A reporting page names a valid DSN; with --sentry-dsn it is that DSN."""
    metas = dict(SENTRY_META_TAG.findall(html))
    dsn = metas.get("dsn", "")
    problems = []
    if dsn and not SENTRY_DSN.match(dsn):
        problems.append("index.html: xlqy-sentry-dsn is not a Sentry project DSN")
    if expected_dsn is not None and dsn != expected_dsn:
        problems.append("index.html: xlqy-sentry-dsn is not the expected DSN")
    return problems


def place_icon(tree: Path, html: str, folder: Path) -> str:
    """Copy the app icon into the tree and name it in the page. The links are
    relative (a mirror serves the page under a path) and carry a content mark."""
    if html.count(NO_ICON) != 1:
        raise TreeError("index.html: no empty icon link to replace")
    links = []
    for name, attributes in (
        ("favicon-16.png", 'rel="icon" type="image/png" sizes="16x16"'),
        ("favicon-32.png", 'rel="icon" type="image/png" sizes="32x32"'),
        ("favicon-192.png", 'rel="icon" type="image/png" sizes="192x192"'),
        ("apple-touch-icon.png", 'rel="apple-touch-icon"'),
    ):
        if not (folder / name).is_file():
            raise TreeError(f"--app-icon: no {folder / name} (make it with tools/app_icon/make.py)")
        data = (folder / name).read_bytes()
        (tree / name).write_bytes(data)
        links.append(f'<link {attributes} href="{name}?v={hashlib.blake2b(data, digest_size=8).hexdigest()}">')
    return html.replace(NO_ICON, "\n  ".join(links))


def mirror_list(mirrors: str) -> str:
    """The `xlqy-mirror-bases` content: absolute http(s) URLs, comma-joined."""
    bases = [base.strip().rstrip("/") for base in mirrors.split(",") if base.strip()]
    for base in bases:
        if not MIRROR_URL.match(base):
            raise TreeError(f"--mirror-bases: {base!r} is not an http(s) mirror URL")
    return ",".join(bases)


def entry_url(entry: str) -> str:
    entry = entry.strip()
    if entry and not MIRROR_URL.match(entry):
        raise TreeError(f"--fallback-entry: {entry!r} is not an http(s) mirror URL")
    return entry


def rewrite_page(html: str, parts: list[tuple[str, int]], total: int, wasm_url: str, ws_url: str,
                 http_base: str, index_name: str, mirrors: str = "", fallback_entry: str = "",
                 godot_pck_meta: str | None = None, packed: int = 0) -> str:
    if ASSET_BASE_META not in html:
        raise TreeError("index.html: no xlqy-asset-base meta (not the client page?)")
    if not NAMED_INDEX.match(index_name):
        raise TreeError(f"index.html: bad content index name {index_name!r}")
    if sum(size for _url, size in parts) != total:
        raise TreeError("wasm parts do not add up to the module")
    listed = ", ".join(f"{url} {size}" for url, size in parts)
    pck_line = f'\n  <meta name="{GODOT_PCK_META}" content="{godot_pck_meta}">' if godot_pck_meta else ""
    metas = (
        f'{ASSET_BASE_META}\n  <meta name="xlqy-ws-url" content="{ws_url}">\n'
        f'  <meta name="xlqy-server-http-base" content="{http_base}">\n'
        f'  <meta name="{INDEX_META}" content="{index_name}">{pck_line}\n'
        f'  <meta name="xlqy-wasm-parts" content="{listed}">\n'
        f'  <meta name="xlqy-wasm-packed" content="{packed}">\n'
        f'  <meta name="xlqy-mirror-bases" content="{mirror_list(mirrors)}">\n'
        f'  <meta name="xlqy-fallback-entry" content="{entry_url(fallback_entry)}">'
    )
    html = html.replace(ASSET_BASE_META, metas, 1)
    html, count = INIT.subn(lambda _m: "init({ module_or_path: xlqyWasm() })", html)
    if count != 1:
        raise TreeError("index.html: trunk init call not found")
    html, count = TRUNK_IMPORT.subn(
        lambda m: f"const bindings = await window.xlqyLoading.module('{m.group(1)}');\n"
        "const init = bindings.default;",
        html,
    )
    if count != 1:
        raise TreeError("index.html: trunk glue import not found")
    html = html.replace(
        "<script type=\"module\">\n", RETIRE_IN_PAGE + "<script type=\"module\">\n" + JOIN, 1
    )
    html, count = WASM_PRELOAD.subn("", html)
    if count != 1 or wasm_url in html:
        raise TreeError("index.html: wasm preload not removed")
    # Relative module preloads resolve under the page (a mirror's sub path).
    html = MODULE_PRELOAD.sub(lambda m: f'<link rel="modulepreload" href="{m.group(1)}"', html)
    return html


def headers(tree: Path) -> str:
    """The `_headers` file (few rules: Pages allows 100)."""
    hashed = sorted(
        "/" + name
        for name in files_of(tree)
        if "/" not in name and re.search(r"-[0-9a-f]{16}(_bg)?(\.part\d+-[0-9a-f]{16})?\.(js|wasm)$", name)
    )
    has_pck = (tree / GODOT_PCK).is_file()
    no_cache_paths = ["/", "/index.html", "/" + INDEX, "/" + RETIRED_WORKER]
    immutable_paths = hashed + ["/snippets/*", "/assets/packs/*", "/assets/index/*", "/assets/content-index-*"]
    if has_pck:
        no_cache_paths.append("/" + GODOT_PCK)
        immutable_paths.append("/godot/main-*")
    lines = ["/*", "  X-Content-Type-Options: nosniff", "  Access-Control-Allow-Origin: *", ""]
    for path in no_cache_paths:
        lines += [path, f"  Cache-Control: {NO_CACHE}", ""]
    for path in immutable_paths:
        lines += [path, f"  Cache-Control: {IMMUTABLE}", ""]
    return "\n".join(lines)


def finish(tree: Path, ws_url: str, http_base: str, reporting: dict[str, str] | None = None,
           mirrors: str = "", fallback_entry: str = "", signing_key: str = "",
           app_icon: Path | None = None) -> None:
    page = tree / "index.html"
    html = page.read_text(encoding="utf-8")
    match = INIT.search(html)
    if not match:
        raise TreeError("index.html: trunk init call not found (already finished?)")
    wasm_url = match.group(1)
    if wasm_url.count("/") != 1:
        raise TreeError(f"build with `trunk build --public-url /` (module at {wasm_url})")
    module = wasm_url.lstrip("/")
    leaked = build_path_problems(module, (tree / module).read_bytes())
    if leaked:
        raise TreeError("\n  ".join(["module rejected (build without --remap-path-prefix?):", *leaked]))
    mirror_list(mirrors)
    entry_url(fallback_entry)
    if app_icon:
        html = place_icon(tree, html, app_icon)
    index_name = name_index(tree)
    godot_pck_meta = name_godot_pck(tree, signing_key)
    parts, total = split_wasm(tree, wasm_url)
    html = fill_reporting(html, reporting)
    html = rewrite_page(
        html, parts, total, wasm_url, ws_url, http_base, index_name,
        mirrors, fallback_entry, godot_pck_meta, packed_size(tree, parts),
    )
    page.write_text(name_code(tree, html, GLUE.search(html).group(1)), encoding="utf-8")
    (tree / RETIRED_WORKER).write_text(KILL_SWITCH, encoding="utf-8")
    (tree / "_headers").write_text(headers(tree), encoding="utf-8")


def verify(tree: Path, ws_url: str | None = None, sentry_dsn: str | None = None) -> dict:
    problems = []
    names = files_of(tree)
    sizes = {name: (tree / name).stat().st_size for name in names}
    if len(names) > PAGES_FILE_LIMIT:
        problems.append(f"{len(names)} files > {PAGES_FILE_LIMIT}")
    problems += [f"{n}: {s} bytes > 25 MiB" for n, s in sizes.items() if s > PAGES_FILE_BYTES]
    problems += [
        f"{n}: JSON/manifest/source map"
        for n in names
        if re.search(r"\.(json|jsonp|map|webmanifest)$", n, re.IGNORECASE)
    ]
    for name in names:
        if name.endswith((".js", ".mjs", ".html", ".css")):
            text = (tree / name).read_text(encoding="utf-8", errors="replace")
            problems += [f"{name}: contains {what}" for needle, what in BANNED_TEXT if needle in text]
    for name in names:
        if name.endswith((".wasm", ".js", ".pck")):
            problems += build_path_problems(name, (tree / name).read_bytes())
    html = (tree / "index.html").read_text(encoding="utf-8") if "index.html" in sizes else ""
    if not html:
        problems.append("no index.html")
    if ws_url and f'<meta name="xlqy-ws-url" content="{ws_url}">' not in html:
        problems.append(f"index.html does not connect to {ws_url}")
    listed = PARTS_META.search(html)
    for entry in (listed.group(1).split(", ") if listed and listed.group(1) else []):
        url, _, size = entry.partition(" ")
        if url.lstrip("/") not in sizes:
            problems.append(f"missing wasm part {url}")
        elif not size.isdigit() or sizes[url.lstrip("/")] != int(size):
            problems.append(f"wasm part {url}: size is not {size}")
    if INIT.search(html) or not listed or "init({ module_or_path: xlqyWasm() })" not in html:
        problems.append("index.html loads an unsplit wasm module")
    if not GLUE.search(html):
        problems.append("index.html: glue not imported through the loader")
    problems += [f"index.html: no startup loading bar ({marker})" for marker in LOADER_MARKERS if marker not in html]
    for glue in GLUE.findall(html):
        if glue.lstrip("/") not in sizes:
            problems.append(f"missing glue {glue}")
    index = tree / INDEX
    if not index.is_file() or index.read_bytes()[8:12] != (2).to_bytes(4, "little"):
        problems.append(f"{INDEX}: missing or not a packed (v2) index")
    problems += code_name_problems(tree, html, sizes)
    problems += index_problems(tree, html, sizes)
    problems += godot_pck_problems(tree, html, sizes)
    problems += reporting_problems(html, sentry_dsn)
    problems += [f"index.html names missing {name}" for name in ICON_LINK.findall(html) if name not in sizes]
    if RETIRED_WORKER not in sizes or "addEventListener(\"fetch\"" in (
        (tree / RETIRED_WORKER).read_text(encoding="utf-8") if RETIRED_WORKER in sizes else ""
    ):
        problems.append(f"{RETIRED_WORKER}: missing or not the kill switch")
    if "_headers" not in sizes:
        problems.append("no _headers")
    elif "json" in (tree / "_headers").read_text(encoding="utf-8").lower():
        problems.append("_headers mentions json")
    if problems:
        raise TreeError("deploy tree rejected:\n  " + "\n  ".join(problems[:40]))
    return {
        "files": len(names),
        "bytes": sum(sizes.values()),
        "largest": max(sizes.items(), key=lambda item: item[1]),
        "asset_files": sum(1 for n in names if n.startswith("assets/")),
        "packs": sum(1 for n in names if n.startswith("assets/packs/")),
        "shards": sum(1 for n in names if n.startswith("assets/index/")),
    }


def index_problems(tree: Path, html: str, sizes: dict[str, int]) -> list[str]:
    """The page must name exactly one content-named copy of the fixed index."""
    named = INDEX_META_TAG.findall(html)
    if len(named) != 1:
        return [f"index.html: {len(named)} {INDEX_META} metas (want 1)"]
    name = named[0]
    if not NAMED_INDEX.match(name):
        return [f"index.html: bad {INDEX_META} {name!r}"]
    if f"assets/{name}" not in sizes:
        return [f"index.html names missing assets/{name}"]
    data = (tree / "assets" / name).read_bytes()
    problems = []
    if named_index(data) != name:
        problems.append(f"assets/{name}: content does not match its name")
    if INDEX in sizes and (tree / INDEX).read_bytes() != data:
        problems.append(f"assets/{name}: differs from {INDEX}")
    stale = [n for n in sizes if n.startswith("assets/content-index-") and n != f"assets/{name}"]
    problems += [f"{n}: stale named index" for n in stale]
    return problems


def godot_pck_problems(tree: Path, html: str, sizes: dict[str, int]) -> list[str]:
    """When `godot/main.pck` or `xlqy-godot-pck` is present, verify digest, naming, and signature."""
    metas = GODOT_PCK_META_TAG.findall(html)
    has_pck_files = any(n == GODOT_PCK or n.startswith("godot/") for n in sizes)
    if not metas and not has_pck_files:
        return []
    if len(metas) != 1:
        return [f"index.html: {len(metas)} {GODOT_PCK_META} metas (want 1)"]
    fields = metas[0].split()
    if len(fields) not in (3, 4):
        return [f"index.html: bad {GODOT_PCK_META} {metas[0]!r}"]
    named, size_str, sha256_hex = fields[0], fields[1], fields[2]
    if not NAMED_GODOT_PCK.match(named) or not size_str.isdigit() or not HEX_64.match(sha256_hex):
        return [f"index.html: bad {GODOT_PCK_META} {metas[0]!r}"]
    if named not in sizes:
        return [f"index.html names missing {named}"]
    if GODOT_PCK not in sizes:
        return [f"{GODOT_PCK}: missing fixed-path copy"]
    data = (tree / named).read_bytes()
    problems = []
    if len(data) < 4 or data[:4] != b"GDPC":
        problems.append(f"{named}: missing GDPC magic")
    if len(data) != int(size_str):
        problems.append(f"{named}: size is not {size_str}")
    actual_sha = hashlib.sha256(data).hexdigest()
    if actual_sha != sha256_hex or named != f"godot/main-{actual_sha[:16]}.pck":
        problems.append(f"{named}: sha256 does not match {GODOT_PCK_META}")
    if (tree / GODOT_PCK).read_bytes() != data:
        problems.append(f"{named}: differs from {GODOT_PCK}")
    if len(fields) == 4:
        pub_hex, sep, sig_hex = fields[3].partition(":")
        if sep != ":" or not HEX_64.match(pub_hex) or not HEX_128.match(sig_hex):
            problems.append(f"index.html: malformed {GODOT_PCK_META} signature")
        elif not ed25519_verify(
            bytes.fromhex(pub_hex),
            godot_pck_signing_message(named, int(size_str), sha256_hex),
            bytes.fromhex(sig_hex),
        ):
            problems.append(f"{named}: invalid Ed25519 signature")
    stale = [n for n in sizes if n.startswith("godot/main-") and n != named]
    problems += [f"{n}: stale named godot pck" for n in stale]
    return problems


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    for name in ("finish", "verify"):
        command = sub.add_parser(name)
        command.add_argument("--tree", type=Path, required=True)
        command.add_argument("--ws-url", default=DEFAULT_WS_URL)
        defaults = reporting_from_env()
        if name == "finish":
            command.add_argument("--server-http-base", default=DEFAULT_HTTP_BASE)
            command.add_argument("--mirror-bases", default=DEFAULT_MIRRORS)
            command.add_argument("--fallback-entry", default=DEFAULT_FALLBACK_ENTRY)
            command.add_argument("--signing-key", default=DEFAULT_SIGNING_KEY)
            command.add_argument("--app-icon", type=Path, default=None)
            for meta in SENTRY_METAS:
                command.add_argument(f"--sentry-{meta}", default=defaults[meta])
        else:
            command.add_argument("--sentry-dsn", default=None)
    options = parser.parse_args()
    if options.command == "finish":
        reporting = {meta: getattr(options, f"sentry_{meta}") for meta in SENTRY_METAS}
        finish(options.tree, options.ws_url, options.server_http_base, reporting,
               options.mirror_bases, options.fallback_entry, options.signing_key, options.app_icon)
    expected_dsn = options.sentry_dsn if options.command == "verify" else None
    summary = verify(options.tree, options.ws_url, expected_dsn)
    print(" ".join(f"{key}={value}" for key, value in summary.items()))


if __name__ == "__main__":
    try:
        main()
    except TreeError as error:
        print(error.code, file=sys.stderr)
        sys.exit(1)
