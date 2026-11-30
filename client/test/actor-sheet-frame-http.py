"""Verify every mutable actor sprite response against one installed atlas."""

from __future__ import annotations

import argparse
import hashlib
import json
from io import BytesIO
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import urlopen

from PIL import Image


def sprite_url(
    base_url: str,
    sheet_id: str,
    *,
    direction: int,
    frame: int,
    frame_width: int,
    frame_height: int,
    columns: int,
    rows: int,
    action: str,
) -> str:
    query = urlencode(
        {
            "asset-revision": 3,
            "d": direction,
            "f": frame,
            "fw": frame_width,
            "fh": frame_height,
            "cols": columns,
            "rows": rows,
            "a": action,
        }
    )
    return f"{base_url.rstrip('/')}/sprite/{sheet_id}?{query}"


def rgba_sha256(image: Image.Image) -> str:
    return hashlib.sha256(image.convert("RGBA").tobytes()).hexdigest()


def verify(args: argparse.Namespace) -> dict:
    with Image.open(args.atlas) as opened:
        atlas = opened.convert("RGBA")
    expected_size = (
        args.frame_width * args.columns,
        args.frame_height * args.rows,
    )
    if atlas.size != expected_size:
        raise ValueError(f"atlas size {atlas.size} differs from {expected_size}")
    rows = []
    for direction in range(args.rows):
        for frame in range(args.columns):
            url = sprite_url(
                args.base_url,
                args.sheet_id,
                direction=direction,
                frame=frame,
                frame_width=args.frame_width,
                frame_height=args.frame_height,
                columns=args.columns,
                rows=args.rows,
                action=args.action,
            )
            with urlopen(url, timeout=30) as response:
                payload = response.read()
                response_status = response.status
                content_type = response.headers.get_content_type()
                cache_control = response.headers.get("Cache-Control")
            with Image.open(BytesIO(payload)) as opened:
                actual = opened.convert("RGBA")
            box = (
                frame * args.frame_width,
                direction * args.frame_height,
                (frame + 1) * args.frame_width,
                (direction + 1) * args.frame_height,
            )
            expected = atlas.crop(box)
            actual_hash = rgba_sha256(actual)
            expected_hash = rgba_sha256(expected)
            if (
                response_status != 200
                or content_type != "image/png"
                or cache_control != "no-cache"
                or actual.size != expected.size
                or actual_hash != expected_hash
            ):
                raise ValueError(f"sprite response differs at d={direction}, f={frame}")
            rows.append(
                {
                    "direction": direction,
                    "frame": frame,
                    "url": url,
                    "status": response_status,
                    "content_type": content_type,
                    "cache_control": cache_control,
                    "png_bytes": len(payload),
                    "png_sha256": hashlib.sha256(payload).hexdigest(),
                    "rgba_sha256": actual_hash,
                    "expected_rgba_sha256": expected_hash,
                    "match": True,
                }
            )
    return {
        "status": "passed",
        "scope": "all mutable actor sprite cells match installed atlas RGBA",
        "base_url": args.base_url,
        "sheet_id": args.sheet_id,
        "atlas": str(args.atlas.resolve()),
        "atlas_sha256": hashlib.sha256(args.atlas.read_bytes()).hexdigest(),
        "action": args.action,
        "frame_width": args.frame_width,
        "frame_height": args.frame_height,
        "columns": args.columns,
        "directions": args.rows,
        "checked": len(rows),
        "matching": len(rows),
        "mismatching": 0,
        "frames": rows,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--sheet-id", required=True)
    parser.add_argument("--atlas", type=Path, required=True)
    parser.add_argument("--action", required=True)
    parser.add_argument("--frame-width", type=int, required=True)
    parser.add_argument("--frame-height", type=int, required=True)
    parser.add_argument("--columns", type=int, required=True)
    parser.add_argument("--rows", type=int, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.out.exists():
        raise ValueError("preserve prior actor sheet frame evidence")
    report = verify(args)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    print(json.dumps({key: report[key] for key in ("status", "checked", "matching")}))


if __name__ == "__main__":
    main()
