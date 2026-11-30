#!/usr/bin/env python3
"""Check the English variants with OCR (macOS Vision, see ocr_ui_images.py).

For every image of data/i18n/images/en.json:
- no Chinese is recognized (confidence >= 0.5) inside a cleaned label
  rectangle of the variant: the original text is gone;
- outside the cleaned rectangles and slots the variant is pixel-identical
  to the source;
- for baked images, how much of each English label the recognizer reads
  back (reported; the 6 px font is hard for it, so this is not a gate).

Writes data/i18n/work/images/verify.json and exits 1 on a failure.

  uv run --with pyobjc-framework-Vision --with pillow --with numpy \
      python tools/i18n/images/verify_variants.py
"""
from __future__ import annotations

import json
import re
import sys
import tempfile
from difflib import SequenceMatcher
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE))
import ocr_ui_images as ocr  # noqa: E402

DECL = ROOT / "data/i18n/images/en.json"
OUT = ROOT / "data/i18n/work/images/verify.json"


def inside(box, rect, pad=2):
    cx, cy = box[0] + box[2] / 2, box[1] + box[3] / 2
    return rect[0] - pad <= cx <= rect[0] + rect[2] + pad and rect[1] - pad <= cy <= rect[1] + rect[3] + pad


def norm(text):
    return re.sub(r"[^a-z0-9]", "", text.lower())


def main():
    decl = json.loads(DECL.read_text())
    report = []
    failures = 0
    with tempfile.TemporaryDirectory() as tmp:
        for image in decl["images"]:
            src = np.array(Image.open(ROOT / "assets" / image["source"]).convert("RGBA"))
            var = np.array(Image.open(ROOT / "assets" / image["variant"]).convert("RGBA"))
            allowed = np.zeros(src.shape[:2], bool)
            for lab in image["labels"]:
                for key in ("clean_rect", "slot"):
                    x, y, w, h = lab[key]
                    allowed[max(0, y - 2):y + h + 2, max(0, x - 1):x + w + 1] = True
            outside_changed = int((np.any(src != var, axis=-1) & ~allowed).sum())
            res = ocr.ocr_image(ROOT / "assets" / image["variant"], Path(tmp))
            texts = res["texts"]
            residue = []
            labels = []
            for lab in image["labels"]:
                rect = lab["clean_rect"]
                residue.extend(t["text"] for t in texts
                               if t["has_cjk"] and inside(t["box"], rect) and t["confidence"] >= 0.5)
                if image["render"] == "baked":
                    near = " ".join(t["text"] for t in texts if inside(t["box"], lab["slot"], pad=4))
                    score = SequenceMatcher(None, norm(lab["en"]), norm(near)).ratio() if near else 0.0
                    labels.append({"zh": lab["zh"], "en": lab["en"], "ocr": near, "match": round(score, 2)})
            weak = [lab for lab in labels if lab["match"] < 0.6]
            ok = not residue and outside_changed == 0
            failures += 0 if ok else 1
            report.append({"source": image["source"], "render": image["render"], "ok": ok,
                           "chinese_residue": residue, "changed_outside_labels": outside_changed,
                           "english_read": f"{len(labels) - len(weak)}/{len(labels)}" if labels else None,
                           "weak_reads": weak})
            print("ok  " if ok else "FAIL", image["source"], "residue:", residue,
                  "outside:", outside_changed, "read:", report[-1]["english_read"],
                  [w["en"] + "->" + w["ocr"] for w in weak][:6])
    OUT.write_text(json.dumps({"format": "xlqy-ui-image-verify", "version": 1, "engine": ocr.ENGINE,
                               "images": report}, ensure_ascii=False, indent=1) + "\n")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
