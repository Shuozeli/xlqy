"""Compare streaming paper-doll frames with the old compositor and record RSS.

The server has no decoded-image cache (removed 2026-11-15), so the former
`/debug/simulation/decoded-image-cache` probe no longer exists.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import time
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def get(url: str) -> tuple[bytes, dict[str, str]]:
    with urlopen(Request(url, headers={"Cache-Control": "no-cache"}), timeout=60) as response:
        return response.read(), {key.lower(): value for key, value in response.headers.items()}


def rss_kib(pid: int) -> int:
    result = subprocess.run(
        ["ps", "-o", "rss=", "-p", str(pid)],
        check=True,
        capture_output=True,
        text=True,
    )
    return int(result.stdout.strip())


def cases(manifest: dict) -> list[dict]:
    planned: list[dict] = []
    for variant, value in sorted(manifest["variants"].items()):
        for index, (action, description) in enumerate(sorted(value["actions"].items())):
            frames = int(description.get("frames_per_direction", 10))
            planned.append(
                {
                    "variant": variant,
                    "action": action,
                    "direction": (index * 3) % 8,
                    "frame": frames - 1 if index % 2 else 0,
                    "cloth": 1,
                    "weapon": 1,
                }
            )
    return planned


def frame_url(origin: str, case: dict) -> str:
    query = urlencode(
        {
            "d": case["direction"],
            "f": case["frame"],
            "a": case["action"],
            "cloth": case["cloth"],
            "weapon": case["weapon"],
        }
    )
    return f'{origin.rstrip("/")}/player/{case["variant"]}?{query}'


def run(args: argparse.Namespace) -> bool:
    args.out.mkdir(parents=True, exist_ok=False)
    manifest = json.loads(args.manifest.read_text())
    planned = cases(manifest)
    errors: list[str] = []
    before_rss = rss_kib(args.candidate_pid)
    started = time.monotonic()
    observations: list[dict] = []

    for index, case in enumerate(planned):
        baseline, baseline_headers = get(frame_url(args.baseline_origin, case))
        candidate, candidate_headers = get(frame_url(args.candidate_origin, case))
        baseline_sha = digest(baseline)
        candidate_sha = digest(candidate)
        row = {
            **case,
            "baseline_sha256": baseline_sha,
            "candidate_sha256": candidate_sha,
            "bytes": len(candidate),
            "candidate_content_type": candidate_headers.get("content-type"),
            "candidate_cache_control": candidate_headers.get("cache-control"),
            "baseline_content_type": baseline_headers.get("content-type"),
        }
        observations.append(row)
        if baseline_sha != candidate_sha:
            errors.append(f"pixel-output-mismatch:{case['variant']}:{case['action']}")
            (args.out / f"mismatch-{index:02}-baseline.png").write_bytes(baseline)
            (args.out / f"mismatch-{index:02}-candidate.png").write_bytes(candidate)
        if candidate_headers.get("content-type") != "image/png":
            errors.append(f"candidate-content-type:{index}")
        if candidate_headers.get("cache-control") != "public, max-age=31536000, immutable":
            errors.append(f"candidate-cache-control:{index}")

    after_rss = rss_kib(args.candidate_pid)

    report = {
        "passed": not errors,
        "scope": "paper-doll-streaming-output-parity",
        "errors": sorted(set(errors)),
        "baseline_origin": args.baseline_origin,
        "candidate_origin": args.candidate_origin,
        "candidate_pid": args.candidate_pid,
        "manifest_sha256": digest(args.manifest.read_bytes()),
        "case_count": len(observations),
        "cases": observations,
        "rss_before_kib": before_rss,
        "rss_after_kib": after_rss,
        "rss_growth_kib": after_rss - before_rss,
        "elapsed_seconds": round(time.monotonic() - started, 3),
        "runtime_approved": False,
    }
    (args.out / "summary.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    )
    print(json.dumps({key: value for key, value in report.items() if key != "cases"}, ensure_ascii=False))
    return report["passed"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--baseline-origin", required=True)
    parser.add_argument("--candidate-origin", required=True)
    parser.add_argument("--candidate-pid", type=int, required=True)
    parser.add_argument("--out", type=Path, required=True)
    raise SystemExit(0 if run(parser.parse_args()) else 1)
