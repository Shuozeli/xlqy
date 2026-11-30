#!/usr/bin/env python3
"""Compare mounted frame output and record candidate RSS.

The server has no decoded-image cache (removed 2026-11-15), so the former
`/debug/simulation/decoded-image-cache` probe no longer exists.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import time
import urllib.parse
import urllib.request
from pathlib import Path


def fetch(url: str) -> tuple[bytes, dict[str, str]]:
    with urllib.request.urlopen(url, timeout=30) as response:
        return response.read(), {key.lower(): value for key, value in response.headers.items()}


def rss_kib(pid: int) -> int:
    output = subprocess.check_output(["ps", "-o", "rss=", "-p", str(pid)], text=True)
    return int(output.strip())


def frame_url(base: str, key: str, action: str, direction: int, frame: int) -> str:
    query = urllib.parse.urlencode(
        {"a": action, "d": direction, "f": frame, "cloth": 7, "weapon": 7}
    )
    return f"{base}/mount/{urllib.parse.quote(key)}?{query}"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--reference", required=True)
    parser.add_argument("--candidate", required=True)
    parser.add_argument("--candidate-pid", type=int, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()

    cases = [
        ("道士-8-女", action, direction, frame)
        for action in ("骑站", "骑行")
        for direction in range(8)
        for frame in range(10)
    ]
    cases.extend(
        (f"{profession}-8-{gender}", "骑站", 0, 0)
        for profession in ("武士", "道士", "法师")
        for gender in ("男", "女")
        if f"{profession}-8-{gender}" != "道士-8-女"
    )

    args.output.mkdir(parents=True, exist_ok=True)
    before_rss = rss_kib(args.candidate_pid)
    started = time.monotonic()
    records = []
    for index, (key, action, direction, frame) in enumerate(cases, start=1):
        reference, _ = fetch(frame_url(args.reference, key, action, direction, frame))
        candidate, headers = fetch(frame_url(args.candidate, key, action, direction, frame))
        reference_sha = hashlib.sha256(reference).hexdigest()
        candidate_sha = hashlib.sha256(candidate).hexdigest()
        records.append(
            {
                "key": key,
                "action": action,
                "direction": direction,
                "frame": frame,
                "reference_sha256": reference_sha,
                "candidate_sha256": candidate_sha,
                "bytes_equal": reference == candidate,
                "cache_control": headers.get("cache-control"),
            }
        )
        if index % 20 == 0 or index == len(cases):
            print(f"compared {index}/{len(cases)} mounted frames", flush=True)

    elapsed_seconds = round(time.monotonic() - started, 3)
    after_rss = rss_kib(args.candidate_pid)
    expected_cache_control = "public, max-age=31536000, immutable"
    passed = (
        all(record["bytes_equal"] for record in records)
        and all(record["cache_control"] == expected_cache_control for record in records)
    )
    summary = {
        "reference": args.reference,
        "candidate": args.candidate,
        "case_count": len(records),
        "elapsed_seconds": elapsed_seconds,
        "rss_before_kib": before_rss,
        "rss_after_kib": after_rss,
        "rss_delta_kib": after_rss - before_rss,
        "records": records,
        "passed": passed,
    }
    output = args.output / "summary.json"
    output.write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {output}")
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
