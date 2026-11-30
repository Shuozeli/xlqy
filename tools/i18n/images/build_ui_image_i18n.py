#!/usr/bin/env python3
"""Build the English variants of UI images with baked Chinese text.

Phase 3 of docs/design/i18n-english.md (§11). Input: the curated selection
in spec.py (from the OCR pass, ocr_ui_images.py). Steps per label:

1. Snap the OCR box to the glyph pixels (pixels that differ from the
   background ring around the box).
2. Slot: the area the English may use. The glyph box grown sideways over
   plain background (panels) or over map art up to the neighbouring labels
   (world map).
3. English: an existing catalog entry (ui.client, glossary, misc, ...) when
   it fits the slot, otherwise the LLM pipeline (configured Gemini endpoint, text
   only) with a character budget; validated (song12 ASCII, budget), cached
   in data/i18n/work/images/translations.json.
4. Clean: the glyph box (plus the 1 px outline) is filled from the
   surrounding pixels, deterministically: per-column interpolation between
   the rows above and below, or OpenCV Telea inpainting, whichever matches
   the border better. No generated art.
5. Text: "baked" images get the English drawn with the song12 glyph atlas
   (assets/ui/dialogue/font/song12.png, 6 px ASCII cells) and the client's
   outline (black 4-neighbours, half-black diagonals). "runtime" images (help
   sheets) stay clean; the client draws the labels.

Outputs:
- assets/ui/i18n/en/<same path>.png (git LFS), loaded only by English
  sessions, on demand (see client/src/screen_ui/image_locale.rs)
- data/i18n/images/en.json, the versioned declaration the client build
  compiles (build_support/ui_image_i18n.rs). Never served.

Usage:
  uv run --with numpy --with opencv-python-headless --with pillow \
      python tools/i18n/images/build_ui_image_i18n.py [--offline] [--check]

--offline: no proxy calls (fails if a translation is missing).
--check: regenerate in memory and fail if any output differs (CI ratchet).
"""
from __future__ import annotations

import argparse
import hashlib
import io
import json
import re
import sys
from pathlib import Path

import cv2
import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(ROOT / "tools/i18n/llm"))
import spec  # noqa: E402

ASSETS = ROOT / "assets"
UI = ASSETS / "ui"
VARIANT_DIR = "ui/i18n/en"
DECLARATION = ROOT / "data/i18n/images/en.json"
TRANSLATIONS = ROOT / "data/i18n/work/images/translations.json"
FONT_ATLAS = UI / "dialogue/font/song12.png"
FONT_MAP = UI / "dialogue/font/cp936-map.json"
CATALOGS = ["ui.client", "glossary", "misc", "ui.web", "server.messages", "script.choice_tables"]
PROMPT_VERSION = "ui-image-labels-v1"
SCHEMA_VERSION = 1
CELL = 6
GLYPH = 12
CJK = re.compile(r"[㐀-鿿＀-￯　-〿]")
ALLOWED = re.compile(r"^[A-Za-z0-9 '\-.,:;!?&()/+%]+$")


# ------------------------------------------------------------------ font

class Song12:
    def __init__(self):
        atlas = np.array(Image.open(FONT_ATLAS).convert("RGBA"))
        entries = json.loads(FONT_MAP.read_text())["entries"]
        self.glyphs: dict[str, np.ndarray] = {}
        for e in entries:
            if len(e["bytes"]) != 2:
                continue
            i = e["font_index"]
            c, r = i % 94, i // 94
            cell = atlas[r * GLYPH:(r + 1) * GLYPH, c * GLYPH:(c + 1) * GLYPH, 3] > 127
            self.glyphs[e["character"]] = cell

    def covers(self, text: str) -> bool:
        return all(ch in self.glyphs for ch in text)

    def mask(self, text: str) -> np.ndarray:
        """Glyph mask of `text`: 12 rows, 6 px per character (+6 px tail)."""
        out = np.zeros((GLYPH, CELL * len(text) + CELL), bool)
        for i, ch in enumerate(text):
            out[:, i * CELL:i * CELL + GLYPH] |= self.glyphs[ch]
        return out


# ------------------------------------------------------------- geometry

def clip(box, w, h):
    x, y, bw, bh = box
    x0, y0 = max(0, x), max(0, y)
    x1, y1 = min(w, x + bw), min(h, y + bh)
    return [x0, y0, max(0, x1 - x0), max(0, y1 - y0)]


def ring_pixels(rgb, box, inner, outer):
    h, w = rgb.shape[:2]
    x, y, bw, bh = box
    ox0, oy0 = max(0, x - outer), max(0, y - outer)
    ox1, oy1 = min(w, x + bw + outer), min(h, y + bh + outer)
    sel = np.zeros((h, w), bool)
    sel[oy0:oy1, ox0:ox1] = True
    ix0, iy0 = max(0, x - inner), max(0, y - inner)
    ix1, iy1 = min(w, x + bw + inner), min(h, y + bh + inner)
    sel[iy0:iy1, ix0:ix1] = False
    return rgb[sel]


def distance(rgb, colour):
    return np.sqrt(((rgb.astype(np.int32) - np.asarray(colour, np.int32)) ** 2).sum(-1))


def snap(rgb, alpha, box):
    """Tight glyph box inside the OCR box (+2 px)."""
    h, w = rgb.shape[:2]
    ring = ring_pixels(rgb, box, 3, 6)
    bg = np.median(ring, axis=0) if len(ring) else np.array([0, 0, 0])
    x, y, bw, bh = clip([box[0] - 2, box[1] - 2, box[2] + 4, box[3] + 4], w, h)
    region = rgb[y:y + bh, x:x + bw]
    fg = (distance(region, bg) > 60) & (alpha[y:y + bh, x:x + bw] > 0)
    ys, xs = np.nonzero(fg)
    if len(xs) < 4:
        return list(box), bg, None
    tight = [x + int(xs.min()), y + int(ys.min()), int(xs.max() - xs.min() + 1), int(ys.max() - ys.min() + 1)]
    return tight, bg, glyph_colour(region[fg], bg)


def glyph_colour(pix, bg):
    """The glyph fill: of the two luminance clusters of the foreground
    (fill and outline/anti-aliasing), the one farther from the background.
    Deterministic 2-means seeded with the darkest and brightest pixel."""
    if len(pix) == 0:
        return np.array([255, 255, 255])
    lum = pix @ np.array([0.299, 0.587, 0.114])
    centres = [lum.min(), lum.max()]
    for _ in range(20):
        upper = np.abs(lum - centres[1]) < np.abs(lum - centres[0])
        if upper.all() or not upper.any():
            break
        centres = [lum[~upper].mean(), lum[upper].mean()]
    clusters = [pix[~upper], pix[upper]] if 0 < upper.sum() < len(pix) else [pix]
    clusters = [c for c in clusters if len(c) >= 0.15 * len(pix)] or [pix]
    return np.median(max(clusters, key=lambda c: float(distance(np.median(c, axis=0)[None], bg)[0])), axis=0)


def plain_column(rgb, bg, x, y0, y1, limit=36):
    col = rgb[y0:y1, x]
    return bool((distance(col, bg) < limit).all())


def grow_slot(rgb, tight, bg, others, policy, align, max_grow=60):
    """Grow the glyph box sideways over plain background.

    A column is plain when every pixel of the band is close to the
    background median of the ring around the label, or close to the
    reference column just outside the glyphs on that side (bands with a
    vertical gradient). `free` (world map) grows over the art and stops only
    at the neighbouring labels.
    """
    h, w = rgb.shape[:2]
    x, y, bw, bh = tight
    y0, y1 = max(0, y - 1), min(h, y + bh + 1)

    def overlaps(cx):
        for o in others:
            vertical = min(o[1] + o[3], y1) - max(o[1], y0)
            if o[0] - 2 <= cx < o[0] + o[2] + 2 and vertical > 3:
                return True
        return False

    def extent(step, start):
        ref_x = min(max(start, 0), w - 1)
        ref = rgb[y0:y1, ref_x]
        n = 0
        while n < max_grow:
            cx = start + step * n
            if cx < 0 or cx >= w or overlaps(cx):
                break
            if policy != "free":
                col = rgb[y0:y1, cx]
                if not ((distance(col, bg) < 36).all() or (distance(col, ref) < 40).all()):
                    break
            n += 1
        return n

    left = extent(-1, x - 1)
    right = extent(1, x + bw)
    if align == "center":
        left = right = min(left, right)
    elif align == "left":
        left = min(left, 2)
    elif align == "right":
        right = min(right, 2)
    return [x - left, y, bw + left + right, bh]


# ------------------------------------------------------------------ fill

def fill_rect(rgba, rect):
    """Fill `rect` from the pixels around it; returns (method, image)."""
    h, w = rgba.shape[:2]
    x, y, rw, rh = clip(rect, w, h)
    candidates = {}
    # Vertical interpolation between the row above and the row below.
    if y > 0 and y + rh < h:
        out = rgba.copy()
        top = rgba[y - 1, x:x + rw].astype(np.float32)
        bottom = rgba[y + rh, x:x + rw].astype(np.float32)
        for i in range(rh):
            t = (i + 1) / (rh + 1)
            out[y + i, x:x + rw] = np.round(top * (1 - t) + bottom * t).astype(np.uint8)
        candidates["vertical"] = out
    # Telea inpainting (RGB and alpha separately).
    mask = np.zeros((h, w), np.uint8)
    mask[y:y + rh, x:x + rw] = 255
    rgb = cv2.inpaint(np.ascontiguousarray(rgba[:, :, :3]), mask, 3, cv2.INPAINT_TELEA)
    a = cv2.inpaint(np.ascontiguousarray(rgba[:, :, 3]), mask, 3, cv2.INPAINT_TELEA)
    candidates["telea"] = np.dstack([rgb, a])

    def seam(img):
        """Mean second difference across the rectangle border: 0 when the
        fill continues the outside pixels (including a linear gradient)."""
        a = img.astype(int)
        errs = []
        if x > 1:
            errs.append(np.abs((a[y:y + rh, x] - a[y:y + rh, x - 1]) - (a[y:y + rh, x - 1] - a[y:y + rh, x - 2])).mean())
        if x + rw + 1 < w:
            e, o1, o2 = a[y:y + rh, x + rw - 1], a[y:y + rh, x + rw], a[y:y + rh, x + rw + 1]
            errs.append(np.abs((e - o1) - (o1 - o2)).mean())
        if y > 1:
            errs.append(np.abs((a[y, x:x + rw] - a[y - 1, x:x + rw]) - (a[y - 1, x:x + rw] - a[y - 2, x:x + rw])).mean())
        if y + rh + 1 < h:
            e, o1, o2 = a[y + rh - 1, x:x + rw], a[y + rh, x:x + rw], a[y + rh + 1, x:x + rw]
            errs.append(np.abs((e - o1) - (o1 - o2)).mean())
        return float(np.mean(errs)) if errs else 0.0

    method = min(sorted(candidates), key=lambda k: seam(candidates[k]))
    return method, candidates[method]


# ------------------------------------------------------------------ text

OUTLINE = [((-1, 0), 255), ((1, 0), 255), ((0, -1), 255), ((0, 1), 255),
           ((-1, -1), 128), ((-1, 1), 128), ((1, -1), 128), ((1, 1), 128)]


def draw_text(rgba, font: Song12, text, x, y, colour):
    """Draw like client/src/screen_ui/source_text.rs: outline then fill."""
    h, w = rgba.shape[:2]
    m = font.mask(text)
    mh, mw = m.shape
    out = rgba.astype(np.float32)
    for (dx, dy), a in OUTLINE:
        for gy, gx in zip(*np.nonzero(m)):
            px, py = x + gx + dx, y + gy + dy
            if 0 <= px < w and 0 <= py < h:
                k = a / 255.0
                out[py, px, :3] = out[py, px, :3] * (1 - k)
                out[py, px, 3] = max(out[py, px, 3], a)
    for gy, gx in zip(*np.nonzero(m)):
        px, py = x + gx, y + gy
        if 0 <= px < w and 0 <= py < h:
            out[py, px, :3] = colour
            out[py, px, 3] = 255
    return np.round(out).astype(np.uint8)


def wrap(text, cells):
    lines, line = [], ""
    for word in text.split(" "):
        while len(word) > cells:
            if line:
                lines.append(line)
                line = ""
            lines.append(word[:cells])
            word = word[cells:]
        if not line:
            line = word
        elif len(line) + 1 + len(word) <= cells:
            line += " " + word
        else:
            lines.append(line)
            line = word
    if line:
        lines.append(line)
    return lines


# ----------------------------------------------------------- translation

def catalog_index():
    index: dict[str, list[tuple[str, str]]] = {}
    for domain in CATALOGS:
        path = ROOT / f"data/i18n/en/{domain}.json"
        for e in json.loads(path.read_text())["entries"]:
            index.setdefault(e["source"], []).append((domain, e["target"]))
    return index


def map_name(index, zh, cap):
    """A glossary map name that fits: the full name, then `Mt. X` for
    mountains, then the name without its generic word."""
    names = [t for d, t in index.get(zh, []) if d == "glossary"]
    if not names:
        return None
    full = names[0]
    forms = [full]
    m = re.fullmatch(r"(?:Mount (\w+)|(\w+) Mountain)", full)
    if m:
        forms.append(f"Mt. {m.group(1) or m.group(2)}")
    forms.append(re.sub(r"^(?:Mount|Lake) | (?:Mountain|City|Lake|Prefecture|Ridge|Forest)$", "", full))
    for form in forms:
        if len(form) <= cap:
            return form
    return None


def budget(label) -> int:
    slot = label["slot"]
    cells = slot[2] // CELL
    if label["kind"] == "paragraph":
        lines = max(1, slot[3] // label["line_height"])
        return cells * lines
    return cells


def translate(labels, offline, font):
    cache = json.loads(TRANSLATIONS.read_text()) if TRANSLATIONS.exists() else {"entries": {}}
    entries = cache["entries"]
    index = catalog_index()
    pending = []
    for lab in labels:
        cap = budget(lab)
        lab["max_chars"] = cap
        key = f"{lab['zh']}|{cap}|{lab['context']}"
        lab["cache_key"] = key
        if lab["en_override"]:
            lab["en"], lab["origin"], lab["status"] = lab["en_override"], "reviewed:spec.py", "reviewed"
            continue
        if lab["kind"] == "map_label":
            short = map_name(index, lab["zh"], cap)
            if short:
                entries[key] = {"en": short, "origin": "catalog:glossary (map name)"}
                continue
        if key in entries:
            continue
        for domain, target in index.get(lab["zh"], []):
            if len(target) <= cap and font.covers(target) and ALLOWED.match(target):
                entries[key] = {"en": target, "origin": f"catalog:{domain}"}
                break
        else:
            pending.append(lab)
    if pending:
        if offline:
            raise SystemExit(f"{len(pending)} labels need a translation (run without --offline)")
        llm_translate(pending, entries, index, font)
    for lab in labels:
        if lab["en_override"]:
            continue
        lab["status"] = "machine"
        got = entries.get(lab["cache_key"])
        if not got:
            raise SystemExit(f"no translation for {lab['zh']!r} ({lab['image']})")
        lab["en"] = got["en"]
        lab["origin"] = got["origin"]
    TRANSLATIONS.parent.mkdir(parents=True, exist_ok=True)
    TRANSLATIONS.write_text(json.dumps({"format": "xlqy-ui-image-translations", "version": 1,
                                        "prompt_version": PROMPT_VERSION,
                                        "entries": dict(sorted(entries.items()))},
                                       ensure_ascii=False, indent=1) + "\n")


LLM_PROMPT = """You translate user-interface text that is baked into images of the 2004 Chinese 2D MMORPG
仙侣奇缘 into English for an English version of the game. The English is drawn with a fixed 6 px
bitmap font, so every unit has a hard limit max_chars (count every character, spaces included).
Use standard MMO UI vocabulary and abbreviations when the limit is tight (Lv, EXP, HP, MP, ATK,
DEF, STR, AGI, CON, INT, Inv, Equip, Mt.). Title Case for titles and labels, sentence case for
paragraphs. Keep game terms consistent with the hints (existing translations used elsewhere in
the game; shorten them, do not contradict them). Only ASCII letters, digits, space and
' - . , : ; ! ? & ( ) / + %.

Units (JSON):
{units}

Reply with a JSON array only: [{{"id": "<id>", "en": "<English>"}}, ...] with every id."""


def llm_translate(pending, entries, index, font):
    import translate_glossary as tg  # noqa: PLC0415 - proxy client (config.json)

    model = tg.CONFIG["models"]["bulk"]
    batches = [pending[i:i + 30] for i in range(0, len(pending), 30)]
    for batch in batches:
        todo = {f"u{i}": lab for i, lab in enumerate(batch)}
        errors: dict[str, str] = {}
        for attempt in range(4):
            units = []
            for uid, lab in todo.items():
                u = {"id": uid, "zh": lab["zh"], "kind": lab["kind"], "where": lab["context"],
                     "max_chars": lab["max_chars"],
                     "hints": sorted({t for _, t in index.get(lab["zh"], [])})[:4]}
                if uid in errors:
                    u["previous_error"] = errors[uid]
                units.append(u)
            reply = tg.call_gemini(model, LLM_PROMPT.format(units=json.dumps(units, ensure_ascii=False, indent=0)))
            try:
                rows = tg.parse_json(reply, "[")
            except (ValueError, json.JSONDecodeError):
                tg.log(f"  unparsable reply (attempt {attempt + 1})")
                continue
            for row in rows if isinstance(rows, list) else []:
                uid = str(row.get("id", "")) if isinstance(row, dict) else ""
                if uid not in todo:
                    continue
                en = tg.normalize_en(str(row.get("en", "")))
                lab = todo[uid]
                err = None
                if not en:
                    err = "empty"
                elif CJK.search(en) or not ALLOWED.match(en) or not font.covers(en):
                    err = "only ASCII letters, digits and basic punctuation"
                elif len(en) > lab["max_chars"]:
                    err = f"{len(en)} characters, the limit is {lab['max_chars']}"
                if err:
                    errors[uid] = f"'{en}': {err}"
                    continue
                entries[lab["cache_key"]] = {"en": en, "origin": f"llm:{model}:{PROMPT_VERSION}"}
                del todo[uid]
            if not todo:
                break
        for uid, lab in todo.items():
            tg.log(f"  untranslated: {lab['zh']} ({lab['image']}) {errors.get(uid, '')}")
    tg.log(f"proxy calls: {tg.STATS.calls}")


# ------------------------------------------------------------------ build

def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def png_bytes(rgba: np.ndarray) -> bytes:
    buf = io.BytesIO()
    Image.fromarray(rgba, "RGBA").save(buf, "PNG", optimize=True)
    return buf.getvalue()


# Labels default to right alignment: the client draws the value right of a
# label, so the English grows to the left over plain background instead.
DEFAULT_ALIGN = {"title": "center", "label": "right", "paragraph": "left",
                 "map_label": "center", "map_region": "center", "notice": "center"}
DEFAULT_GROW = {"title": 60, "label": 40, "paragraph": 0, "map_label": 30, "map_region": 30, "notice": 40}


def collect():
    images = []
    labels = []
    for rel, item in sorted(spec.IMAGES.items()):
        src = UI / rel
        rgba = np.array(Image.open(src).convert("RGBA"))
        rgb, alpha = rgba[:, :, :3], rgba[:, :, 3]
        h, w = rgb.shape[:2]
        image_labels = []
        for n, entry in enumerate(item["labels"]):
            zh, box, kind = entry[0], entry[1], entry[2]
            opts = entry[3] if len(entry) > 3 else {}
            tight, bg, fill = snap(rgb, alpha, box) if kind != "paragraph" else (list(box), None, None)
            if kind == "paragraph":
                ring = ring_pixels(rgb, box, 1, 4)
                bg = np.median(ring, axis=0)
                fg = distance(rgb[box[1]:box[1] + box[3], box[0]:box[0] + box[2]], bg) > 60
                fill = glyph_colour(rgb[box[1]:box[1] + box[3], box[0]:box[0] + box[2]][fg], bg)
            image_labels.append({"image": rel, "n": n, "zh": zh, "kind": kind, "ocr_box": list(box),
                                 "box": tight, "bg": bg, "fill": fill,
                                 "align": opts.get("align", DEFAULT_ALIGN[kind]),
                                 "grow": opts.get("grow", DEFAULT_GROW[kind]),
                                 "line_height": opts.get("line_height", 20),
                                 "en_override": opts.get("en"), "slot_override": opts.get("slot"),
                                 "context": f"{item['group']}:{rel.rsplit('/', 1)[0]}"})
        for lab in image_labels:
            others = [o["box"] for o in image_labels if o is not lab]
            if lab["slot_override"]:
                lab["slot"] = list(lab["slot_override"])
            elif lab["kind"] == "paragraph":
                lab["slot"] = list(lab["box"])
            else:
                lab["slot"] = grow_slot(rgb, lab["box"], lab["bg"], others,
                                        item.get("slot_policy", "plain"), lab["align"],
                                        max_grow=lab["grow"])
        images.append({"rel": rel, "item": item, "rgba": rgba, "w": w, "h": h, "labels": image_labels})
        labels.extend(image_labels)
    return images, labels


def render(image, font):
    rgba = image["rgba"].copy()
    methods = []
    for lab in image["labels"]:
        x, y, bw, bh = lab["box"]
        rect = [x - 1, y - 1, bw + 2, bh + 2]
        method, rgba = fill_rect(rgba, rect)
        methods.append(method)
        lab["fill_method"] = method
        lab["clean_rect"] = clip(rect, image["w"], image["h"])
    fixed = image["item"].get("colors", {})
    if image["item"]["render"] == "baked":
        for lab in image["labels"]:
            colour = [int(round(v)) for v in (lab["fill"] if lab["fill"] is not None else [255, 255, 255])]
            if lab["kind"] in fixed:
                colour = [int(fixed[lab["kind"]][k:k + 2], 16) for k in (1, 3, 5)]
            lab["color"] = "#%02x%02x%02x" % tuple(colour)
            sx, sy, sw, sh = lab["slot"]
            text = lab["en"]
            tw = len(text) * CELL
            if lab["align"] == "center":
                tx = sx + (sw - tw) // 2
            elif lab["align"] == "right":
                tx = sx + sw - tw
            else:
                tx = lab["box"][0]
                if tx + tw > sx + sw:
                    tx = sx + sw - tw
            cy = lab["box"][1] + lab["box"][3] / 2
            ty = int(round(cy - 5.5))  # song12 ASCII glyph rows 2..9 of the 12 px cell
            rgba = draw_text(rgba, font, text, tx, ty, colour)
            lab["text_origin"] = [int(tx), ty]
    else:
        for lab in image["labels"]:
            colour = [int(round(v)) for v in (lab["fill"] if lab["fill"] is not None else [255, 255, 255])]
            lab["color"] = "#%02x%02x%02x" % tuple(colour)
            if lab["kind"] == "paragraph":
                # Same word wrap as client/src/screen_ui/image_locale.rs.
                lines = wrap(lab["en"], lab["slot"][2] // CELL)
                if len(lines) * lab["line_height"] > lab["slot"][3] + lab["line_height"] - GLYPH:
                    raise SystemExit(f"{image['rel']}: paragraph needs {len(lines)} lines: {lab['zh'][:12]}")
    return rgba


def declaration(images):
    out = []
    for image in images:
        rel = image["rel"]
        labels = []
        for lab in image["labels"]:
            d = {"zh": lab["zh"], "en": lab["en"], "kind": lab["kind"], "box": lab["box"],
                 "slot": lab["slot"], "clean_rect": lab["clean_rect"], "fill": lab["fill_method"],
                 "align": lab["align"], "color": lab["color"], "max_chars": lab["max_chars"],
                 "origin": lab["origin"], "status": lab["status"]}
            if lab["kind"] == "paragraph":
                d["line_height"] = lab["line_height"]
            if "text_origin" in lab:
                d["text_origin"] = lab["text_origin"]
            labels.append(d)
        out.append({"source": f"ui/{rel}", "source_sha256": image["source_sha256"],
                    "variant": f"{VARIANT_DIR}/{rel}", "variant_sha256": image["variant_sha256"],
                    "width": image["w"], "height": image["h"], "render": image["item"]["render"],
                    "group": image["item"]["group"], "labels": labels})
    return {"schema_version": SCHEMA_VERSION, "format": "xlqy-ui-image-i18n", "locale": "en",
            "note": "Generated by tools/i18n/images/build_ui_image_i18n.py from spec.py; compiled into the "
                    "client at build time (build_support/ui_image_i18n.rs). Never served.",
            "images": out,
            "left": [{"source": k, "reason": v} for k, v in sorted(spec.LEFT.items())]}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--offline", action="store_true")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    font = Song12()
    images, labels = collect()
    translate(labels, args.offline or args.check, font)
    changed = []
    for image in images:
        src_bytes = (UI / image["rel"]).read_bytes()
        image["source_sha256"] = sha256_bytes(src_bytes)
        rgba = render(image, font)
        data = png_bytes(rgba)
        image["variant_sha256"] = sha256_bytes(data)
        dest = ASSETS / VARIANT_DIR / image["rel"]
        if not dest.exists() or dest.read_bytes() != data:
            changed.append(str(dest.relative_to(ROOT)))
            if not args.check:
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
    decl = json.dumps(declaration(images), ensure_ascii=False, indent=1) + "\n"
    if not DECLARATION.exists() or DECLARATION.read_text() != decl:
        changed.append(str(DECLARATION.relative_to(ROOT)))
        if not args.check:
            DECLARATION.parent.mkdir(parents=True, exist_ok=True)
            DECLARATION.write_text(decl)
    n = sum(len(i["labels"]) for i in images)
    print(f"{len(images)} images, {n} labels, {len(changed)} files {'differ' if args.check else 'written'}")
    if args.check and changed:
        print("\n".join(changed))
        raise SystemExit(1)


if __name__ == "__main__":
    main()
