#!/usr/bin/env python3
"""Verify that every item asset id serves the PNG pinned by the manifest.

The client resolves an item asset id through the asset registry to a static
file under the static asset origin's ``/assets/`` mount (``--static-sample-url``);
``--asset-endpoint``/``--sample-url`` audit a by-id ``/asset/<id>`` endpoint.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
from typing import Any, Callable
from urllib.parse import quote, urlsplit, urlunsplit
from urllib.request import urlopen


MAX_ICON_BYTES = 10 * 1024 * 1024


def strict_json_loads(raw: str, label: str) -> dict[str, Any]:
    def reject_duplicates(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
        result: dict[str, Any] = {}
        for key, value in pairs:
            if key in result:
                raise ValueError(f"{label}: duplicate JSON key {key!r}")
            result[key] = value
        return result

    value = json.loads(raw, object_pairs_hook=reject_duplicates)
    if not isinstance(value, dict):
        raise ValueError(f"{label}: root must be an object")
    return value


def asset_endpoint_from_sample(sample_url: str) -> str:
    parsed = urlsplit(sample_url)
    marker = "/asset/"
    marker_at = parsed.path.rfind(marker)
    if parsed.scheme not in {"http", "https"} or not parsed.netloc or marker_at < 0:
        raise ValueError(f"sample icon URL has no HTTP asset endpoint: {sample_url!r}")
    endpoint_path = parsed.path[: marker_at + len(marker) - 1]
    return urlunsplit((parsed.scheme, parsed.netloc, endpoint_path, "", ""))


def static_assets_base_from_sample(sample_url: str) -> str:
    """The ``.../assets`` mount of a runtime static item icon URL."""
    parsed = urlsplit(sample_url)
    marker = "/assets/"
    marker_at = parsed.path.rfind(marker)
    if parsed.scheme not in {"http", "https"} or not parsed.netloc or marker_at < 0:
        raise ValueError(f"sample icon URL has no static /assets/ mount: {sample_url!r}")
    mount_path = parsed.path[: marker_at + len(marker) - 1]
    return urlunsplit((parsed.scheme, parsed.netloc, mount_path, "", ""))


def fetch_asset(url: str, timeout: float) -> tuple[str, bytes]:
    with urlopen(url, timeout=timeout) as response:  # noqa: S310 - explicit test URL
        content_type = response.headers.get_content_type()
        payload = response.read(MAX_ICON_BYTES + 1)
        if len(payload) > MAX_ICON_BYTES:
            raise ValueError(f"response exceeds {MAX_ICON_BYTES} bytes")
        return content_type, payload


def audit_http(
    manifest: dict[str, Any],
    asset_endpoint: str,
    *,
    workers: int = 16,
    timeout: float = 20,
    attempts: int = 3,
    fetcher: Callable[[str, float], tuple[str, bytes]] = fetch_asset,
    static_files: bool = False,
) -> dict[str, Any]:
    if attempts < 1:
        raise ValueError("attempts must be at least 1")
    entries = manifest.get("entries")
    if not isinstance(entries, list):
        raise ValueError("manifest entries must be a list")
    expected: dict[str, str] = {}
    urls: dict[str, str] = {}
    for row in entries:
        if not isinstance(row, dict):
            raise ValueError("manifest entry must be an object")
        asset_id = row.get("id")
        digest = row.get("png_sha256")
        if not isinstance(asset_id, str) or not asset_id.startswith("item-visual/"):
            raise ValueError(f"invalid item asset id: {asset_id!r}")
        if not isinstance(digest, str) or len(digest) != 64:
            raise ValueError(f"invalid PNG digest for {asset_id!r}")
        if asset_id in expected:
            raise ValueError(f"duplicate item asset id: {asset_id!r}")
        expected[asset_id] = digest
        if static_files:
            png = row.get("png")
            if not isinstance(png, str) or not png.startswith("items/") or ".." in png:
                raise ValueError(f"invalid static PNG path for {asset_id!r}: {png!r}")
            urls[asset_id] = f"{asset_endpoint.rstrip('/')}/{quote(png)}"
        else:
            urls[asset_id] = f"{asset_endpoint.rstrip('/')}/{quote(asset_id, safe='')}"

    failures: list[dict[str, str]] = []

    def check(asset_id: str, expected_digest: str) -> list[dict[str, str]]:
        url = urls[asset_id]
        for attempt in range(1, attempts + 1):
            try:
                content_type, payload = fetcher(url, timeout)
                break
            except Exception as error:  # report persistent transport failures
                if attempt == attempts:
                    return [
                        {
                            "code": "http_fetch",
                            "detail": f"{asset_id}: {error}",
                        }
                    ]
                time.sleep(0.05 * attempt)
        result = []
        if content_type != "image/png":
            result.append(
                {
                    "code": "http_content_type",
                    "detail": f"{asset_id}: {content_type!r}",
                }
            )
        digest = hashlib.sha256(payload).hexdigest()
        if digest != expected_digest:
            result.append(
                {
                    "code": "http_png_sha256",
                    "detail": f"{asset_id}: {digest}",
                }
            )
        return result

    with ThreadPoolExecutor(max_workers=workers) as executor:
        futures = {
            executor.submit(check, asset_id, digest): asset_id
            for asset_id, digest in expected.items()
        }
        for future in as_completed(futures):
            failures.extend(future.result())
    failures.sort(key=lambda row: (row["code"], row["detail"]))
    counts = Counter(row["code"] for row in failures)
    return {
        "schema_version": 1,
        "passed": not failures,
        "asset_endpoint": asset_endpoint,
        "fetch_attempts": attempts,
        "checked_count": len(expected),
        "passed_count": len(expected)
        - len({row["detail"].split(":", 1)[0] for row in failures}),
        "failure_counts": dict(sorted(counts.items())),
        "failures": failures,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", type=Path, required=True)
    endpoint = parser.add_mutually_exclusive_group(required=True)
    endpoint.add_argument("--asset-endpoint")
    endpoint.add_argument("--sample-url")
    endpoint.add_argument("--static-sample-url")
    parser.add_argument("--workers", type=int, default=16)
    parser.add_argument("--timeout", type=float, default=20)
    parser.add_argument("--attempts", type=int, default=3)
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    if args.workers < 1 or args.workers > 64:
        parser.error("--workers must be between 1 and 64")

    static_files = args.static_sample_url is not None
    if static_files:
        asset_endpoint = static_assets_base_from_sample(args.static_sample_url)
    else:
        asset_endpoint = args.asset_endpoint or asset_endpoint_from_sample(args.sample_url)
    report = audit_http(
        strict_json_loads(args.manifest.read_text(encoding="utf-8"), "manifest"),
        asset_endpoint,
        workers=args.workers,
        timeout=args.timeout,
        attempts=args.attempts,
        static_files=static_files,
    )
    rendered = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(rendered, encoding="utf-8")
    print(rendered, end="")
    raise SystemExit(0 if report["passed"] else 1)


if __name__ == "__main__":
    main()
