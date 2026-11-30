#!/usr/bin/env python3
"""OCR pass over UI images: which ones carry baked Chinese text, and where.

Some Gemini proxies drops image parts (its backends drive the Gemini web
UI; every image request on 2026-11-19 was answered "no image attached"), so
this pass uses the macOS Vision text recognizer (zh-Hans + en-US, accurate
level, no language correction). Each image is composited on a dark and a
light matte and enlarged with nearest-neighbour scaling so 12 px song12
glyphs are readable; the two passes are merged (overlapping boxes keep the
more confident reading).

Output: data/i18n/work/images/ocr.json (work data). Boxes are pixel
rectangles in the original image, `[x, y, w, h]`, top-left origin.

Usage (macOS only):
  uv run --with pyobjc-framework-Vision --with pillow \
      python tools/i18n/images/ocr_ui_images.py --list paths.txt [--out FILE]
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import tempfile
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
OUT = ROOT / "data/i18n/work/images/ocr.json"
ENGINE = "macos-vision-accurate-zh-Hans-v1"
CJK = re.compile(r"[㐀-鿿]")
MATTES = {"dark": (24, 24, 24, 255), "light": (235, 235, 235, 255)}


def scales_for(w: int, h: int) -> list[int]:
    big = max(1, min(6, 2400 // max(w, h), max(4, 96 // max(1, h))))
    return sorted({1, big, max(1, min(3, 2400 // max(w, h)))})


def vision_ocr(png_path: Path) -> list[tuple[str, float, tuple[float, float, float, float]]]:
    import Vision  # noqa: PLC0415 - macOS only
    from Foundation import NSURL  # noqa: PLC0415

    req = Vision.VNRecognizeTextRequest.alloc().init()
    req.setRecognitionLanguages_(["zh-Hans", "en-US"])
    req.setRecognitionLevel_(0)  # accurate
    req.setUsesLanguageCorrection_(False)
    req.setMinimumTextHeight_(0.0)
    handler = Vision.VNImageRequestHandler.alloc().initWithURL_options_(
        NSURL.fileURLWithPath_(str(png_path)), None)
    ok, err = handler.performRequests_error_([req], None)
    if not ok:
        raise RuntimeError(f"vision failed: {err}")
    out = []
    for obs in req.results() or []:
        cand = obs.topCandidates_(1)[0]
        bb = obs.boundingBox()
        out.append((str(cand.string()), float(cand.confidence()),
                    (bb.origin.x, bb.origin.y, bb.size.width, bb.size.height)))
    return out


def iou(a, b) -> float:
    ax2, ay2, bx2, by2 = a[0] + a[2], a[1] + a[3], b[0] + b[2], b[1] + b[3]
    iw = max(0, min(ax2, bx2) - max(a[0], b[0]))
    ih = max(0, min(ay2, by2) - max(a[1], b[1]))
    inter = iw * ih
    union = a[2] * a[3] + b[2] * b[3] - inter
    return inter / union if union else 0.0


def ocr_image(path: Path, tmp: Path) -> dict:
    img = Image.open(path).convert("RGBA")
    w, h = img.size
    scales = scales_for(w, h)
    found = []
    for s in scales:
        for name, colour in MATTES.items():
            matte = Image.new("RGBA", img.size, colour)
            matte.alpha_composite(img)
            big = matte.convert("RGB").resize((w * s, h * s), Image.NEAREST)
            p = tmp / f"{name}{s}.png"
            big.save(p)
            for text, conf, (nx, ny, nw, nh) in vision_ocr(p):
                text = text.strip()
                if not text:
                    continue
                box = [round(nx * w), round((1 - ny - nh) * h), max(1, round(nw * w)), max(1, round(nh * h))]
                found.append({"text": text, "confidence": round(conf, 2), "box": box,
                              "pass": f"{name}x{s}", "has_cjk": bool(CJK.search(text))})
    merged: list[dict] = []
    # Most confident first, then the reading with more Chinese characters.
    for item in sorted(found, key=lambda e: (-e["confidence"], -len(CJK.findall(e["text"])), e["pass"])):
        if any(iou(item["box"], m["box"]) > 0.4 for m in merged):
            continue
        merged.append(item)
    merged.sort(key=lambda e: (e["box"][1], e["box"][0]))
    return {"w": w, "h": h, "scales": scales, "texts": merged}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--list", required=True, help="file with paths relative to assets/ui")
    ap.add_argument("--out", default=str(OUT))
    ap.add_argument("--root", default="assets/ui", help="directory the list is relative to")
    args = ap.parse_args()
    rels = sorted({l.strip().removeprefix("./") for l in Path(args.list).read_text().splitlines() if l.strip()})
    images = []
    with tempfile.TemporaryDirectory() as tmp:
        for rel in rels:
            path = ROOT / args.root / rel
            res = ocr_image(path, Path(tmp))
            sha = hashlib.sha256(path.read_bytes()).hexdigest()
            images.append({"path": rel, "sha256": sha, **res})
            texts = [t["text"] for t in res["texts"] if t["has_cjk"]]
            print(rel, "|", " / ".join(texts)[:160], file=sys.stderr, flush=True)
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    # Only images with a reading are kept; `scanned` counts all of them.
    hits = [i for i in images if i["texts"]]
    out.write_text(json.dumps({"format": "xlqy-ui-image-ocr", "version": 1, "engine": ENGINE,
                               "root": args.root, "scanned": len(images), "images": hits},
                              ensure_ascii=False, indent=1) + "\n")
    with_text = sum(1 for i in images if any(t["has_cjk"] for t in i["texts"]))
    print(f"done: {len(images)} images, {with_text} with Chinese text", file=sys.stderr)


if __name__ == "__main__":
    main()
