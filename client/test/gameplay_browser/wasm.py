"""SHA-256 of the Web WASM a page actually loaded.

The release web build splits the Bevy module into `<name>_bg.part<N>-<hash>.wasm`
files that the loader fetches and concatenates in part order (the hosting
size limit, see tools/web_assets). The logical module is that concatenation,
so a pinned WASM digest is the SHA-256 of the parts joined by part index; an
unsplit build serves exactly one `.wasm`.
"""

from __future__ import annotations

import hashlib
import re
from pathlib import Path
from typing import Callable, Iterable
from urllib.request import Request, urlopen

PART = re.compile(r"_bg\.part(\d+)-[0-9a-f]+\.wasm$")


def ordered_wasm_parts(names: Iterable[str]) -> list[str]:
    """The one module's files in load order; fail closed on anything else."""
    names = sorted(set(names))
    assert names, {"wasm_resources": names}
    if len(names) == 1 and not PART.search(names[0]):
        return names
    indexed = []
    for name in names:
        match = PART.search(name)
        assert match, {"unexpected_wasm": name, "wasm_resources": names}
        indexed.append((int(match.group(1)), name))
    indexed.sort()
    assert [index for index, _ in indexed] == list(range(len(indexed))), {
        "wasm_parts": names
    }
    return [name for _, name in indexed]


def digest_parts(names: Iterable[str], read: Callable[[str], Iterable[bytes]]) -> str:
    digest = hashlib.sha256()
    for name in ordered_wasm_parts(names):
        for chunk in read(name):
            digest.update(chunk)
    return digest.hexdigest()


def _read_url(url: str) -> Iterable[bytes]:
    with urlopen(Request(url, method="GET"), timeout=30) as response:
        assert response.status == 200, (url, response.status)
        while chunk := response.read(1024 * 1024):
            yield chunk


def served_wasm_digest(browser) -> dict:
    """The loaded module's URLs (load order) and the SHA-256 of their bytes."""
    urls = browser.ev(
        "[...new Set(performance.getEntriesByType('resource')"
        ".map(e=>e.name).filter(name=>new URL(name).pathname.endsWith('.wasm')))]"
    )
    assert urls, {"wasm_resources": urls}
    return {"urls": ordered_wasm_parts(urls), "sha256": digest_parts(urls, _read_url)}


def built_wasm_digest(web_dir: Path) -> str:
    """The same digest from a built web directory (for pinning)."""
    names = [str(path) for path in Path(web_dir).glob("*.wasm")]
    return digest_parts(names, lambda name: [Path(name).read_bytes()])
