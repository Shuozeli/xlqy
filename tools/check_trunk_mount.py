#!/usr/bin/env python3
"""Fail when a Trunk dist points outside the route that will serve it."""

from __future__ import annotations

import argparse
import hashlib
import re
from pathlib import Path
from urllib.parse import urlsplit, urlunsplit
from urllib.request import Request, urlopen

PUBLIC_ASSET = re.compile(
    r"(?:from\s+|module_or_path:\s*|(?:src|href)=)[\"'](?P<url>/[^\"']+)[\"']"
)
SELF_SCOPED_ASSET_BASE = re.compile(
    r"new\s+URL\(\s*(['\"])\.\1\s*,\s*window\.location\.href\s*\)"
)
RUNTIME_ASSET_SENTINELS = (
    Path("assets/ui/cursors/move_f000.png"),
    Path("assets/ui/game-hud/main-panel_f000.png"),
)
STREAM_CHUNK_SIZE = 1024 * 1024
MAX_INDEX_BYTES = 1024 * 1024
EXPECTED_SCRIPT_MIME = {"text/javascript", "application/javascript"}


def normalize_mount(mount: str) -> str:
    path = urlsplit(mount).path
    if not path.startswith("/"):
        raise ValueError("mount must be an absolute URL path")
    return path.rstrip("/") + "/"


def audit_index(
    dist: Path, mount: str, *, require_runtime_assets: bool = True
) -> list[str]:
    """Return every mount or local-file violation in a generated index."""
    index = dist / "index.html"
    expected = normalize_mount(mount)
    source = index.read_text()
    urls = sorted({match.group("url") for match in PUBLIC_ASSET.finditer(source)})
    errors: list[str] = []
    if not urls:
        errors.append("index contains no absolute Trunk asset URLs")
    for url in urls:
        path = urlsplit(url).path
        if not path.startswith(expected):
            errors.append(f"asset URL escapes mount {expected}: {path}")
            continue
        relative = path.removeprefix(expected)
        if not relative or not (dist / relative).is_file():
            errors.append(f"asset URL has no dist file: {path}")
    if require_runtime_assets and SELF_SCOPED_ASSET_BASE.search(source):
        for sentinel in RUNTIME_ASSET_SENTINELS:
            if not (dist / sentinel).is_file():
                errors.append(
                    f"self-scoped asset base has no runtime asset: {sentinel}"
                )
    return errors


def _sha256_file(path: Path) -> tuple[int, str]:
    digest = hashlib.sha256()
    size = 0
    with path.open("rb") as source:
        while chunk := source.read(STREAM_CHUNK_SIZE):
            digest.update(chunk)
            size += len(chunk)
    return size, digest.hexdigest()


def _sha256_response(response, max_bytes: int) -> tuple[int, str]:
    """Bound and hash a response without retaining a large WASM payload."""
    digest = hashlib.sha256()
    size = 0
    while chunk := response.read(min(STREAM_CHUNK_SIZE, max_bytes + 1 - size)):
        digest.update(chunk)
        size += len(chunk)
        if size > max_bytes:
            break
    return size, digest.hexdigest()


def audit_served_dist(
    dist: Path, entry_url: str, *, timeout: int = 30, opener=urlopen
) -> list[str]:
    """Check that an HTTP route serves this exact Trunk index, JS, and WASM."""
    entry = urlsplit(entry_url)
    if entry.scheme not in {"http", "https"} or not entry.netloc:
        return [f"entry URL must be absolute HTTP(S): {entry_url}"]
    if entry.path.endswith("/index.html"):
        mount = entry.path.removesuffix("index.html")
    elif entry.path.endswith("/"):
        mount = entry.path
    else:
        return [f"entry URL must end in / or /index.html: {entry_url}"]
    index = dist / "index.html"
    if not index.is_file():
        return [f"client dist has no index.html: {index}"]
    if index.stat().st_size > MAX_INDEX_BYTES:
        return [f"client dist index exceeds {MAX_INDEX_BYTES} bytes: {index}"]
    # The live route may mount runtime images from a separate serve-lib
    # registration. This gate owns the Trunk shell and its JS/WASM only.
    errors = audit_index(dist, mount, require_runtime_assets=False)
    source = index.read_bytes()
    assets = sorted(
        {match.group("url") for match in PUBLIC_ASSET.finditer(source.decode("utf-8"))}
    )
    scripts = [url for url in assets if urlsplit(url).path.endswith(".js")]
    wasm = [url for url in assets if urlsplit(url).path.endswith(".wasm")]
    if not scripts:
        errors.append("index contains no referenced JS asset")
    if not wasm:
        errors.append("index contains no referenced WASM asset")
    if errors:
        return errors

    request_headers = {"Accept-Encoding": "identity", "Cache-Control": "no-cache"}
    try:
        with opener(
            Request(entry_url, headers=request_headers), timeout=timeout
        ) as response:
            if response.status != 200:
                return [f"entry returned HTTP {response.status}: {entry_url}"]
            mime = response.headers.get_content_type()
            if mime != "text/html":
                return [f"entry has wrong MIME {mime}: {entry_url}"]
            actual = response.read(len(source) + 1)
    except OSError as error:
        return [f"entry request failed: {entry_url}: {error}"]
    if actual != source:
        return [f"served index bytes differ from {index}: {entry_url}"]

    for asset_url in sorted(set(scripts + wasm)):
        parsed = urlsplit(asset_url)
        local = dist / parsed.path.removeprefix(mount)
        expected_size, expected_hash = _sha256_file(local)
        url = urlunsplit((entry.scheme, entry.netloc, parsed.path, parsed.query, ""))
        expected_mime = (
            {"application/wasm"}
            if parsed.path.endswith(".wasm")
            else EXPECTED_SCRIPT_MIME
        )
        try:
            with opener(
                Request(url, headers=request_headers), timeout=timeout
            ) as response:
                if response.status != 200:
                    errors.append(f"asset returned HTTP {response.status}: {url}")
                    continue
                mime = response.headers.get_content_type()
                if mime not in expected_mime:
                    errors.append(f"asset has wrong MIME {mime}: {url}")
                    continue
                actual_size, actual_hash = _sha256_response(response, expected_size)
        except OSError as error:
            errors.append(f"asset request failed: {url}: {error}")
            continue
        if actual_size != expected_size or actual_hash != expected_hash:
            errors.append(
                f"served asset bytes differ from {local}: {url} "
                f"(served {actual_size} bytes, dist {expected_size} bytes)"
            )
    return errors


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("dist", type=Path)
    parser.add_argument("mount")
    args = parser.parse_args()
    errors = audit_index(args.dist, args.mount)
    if errors:
        for error in errors:
            print(error)
        return 1
    print(f"Trunk mount verified: {normalize_mount(args.mount)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
