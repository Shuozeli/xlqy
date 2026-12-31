#!/usr/bin/env python3
# /// script
# # Another version draws glyph edges slightly differently.
# dependencies = ["pillow==11.3.0"]
# ///
"""Deterministic generator for XLQY 3.0 Calligraphy Art-Text & SDF Atlases.

Generates three compact embedded PNG atlases from SIL OFL 1.1 fonts
(NotoSerifSC Heavy for ultra-legible carved calligraphy titles & digits,
MaShanZheng brush calligraphy for heroic 「战」「战斗力」 badges):

  1. client/src/overhead_titles/art/titles_sdf_atlas.png  (1024x1152 L8 SDF)
  2. client/src/screen_ui/title_vfx/art/titles_art_atlas.png  (1024x1152 RGBA)
  3. client/src/screen_ui/cp_hud/art/cp_art_atlas.png         (640x384 RGBA)

Re-run whenever new titles are added to data/v3/titles.json:

    XLQY_FONT_DIR=<folder> uv run tools/bake_v3_art_atlases.py

The folder holds the two font files named in FONTS, both from Google Fonts.
Only those exact files are used. A font that comes with an operating system
must never end up in the game's art, so there is no fallback.
"""

from __future__ import annotations

import hashlib
import json
import math
import os
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

REPO_ROOT = Path(__file__).resolve().parent.parent
TITLES_JSON = REPO_ROOT / "data" / "v3" / "titles.json"
TITLE_ART_DIR = REPO_ROOT / "client" / "src" / "screen_ui" / "title_vfx" / "art"
TITLE_SDF_DIR = REPO_ROOT / "client" / "src" / "overhead_titles" / "art"
CP_ART_DIR = REPO_ROOT / "client" / "src" / "screen_ui" / "cp_hud" / "art"

# File name -> SHA-256 of the SIL OFL 1.1 fonts.
FONTS = {
    "NotoSerifSC-VF.ttf": "050080d9255a86808f2945bffac582b31ef32bc36411ce29563b4961670c66f9",
    "MaShanZheng-Regular.ttf": "6d2546bb189c732a8ca29af9e22457b152387d158aa459e4ac2ce1e51788b7fb",
}
SERIF = "NotoSerifSC-VF.ttf"
BRUSH = "MaShanZheng-Regular.ttf"


def font_path(name: str) -> Path:
    folder = os.environ.get("XLQY_FONT_DIR")
    if not folder:
        raise SystemExit("set XLQY_FONT_DIR to the folder with " + " and ".join(FONTS))
    path = Path(folder) / name
    if not path.is_file():
        raise SystemExit(f"{name} is not in XLQY_FONT_DIR")
    if hashlib.sha256(path.read_bytes()).hexdigest() != FONTS[name]:
        raise SystemExit(f"{name} is not the font this art was made with")
    return path


def load_font(name: str, size: int, weight: int | None = None) -> ImageFont.FreeTypeFont:
    font = ImageFont.truetype(str(font_path(name)), size=size)
    if weight is not None:
        font.set_variation_by_axes([weight])
    return font


# Exact O(W*H) 2D Euclidean Distance Transform (Felzenszwalb & Huttenlocher)
def _edt1d(f: list[float], n: int) -> list[float]:
    v = [0] * n
    z = [0.0] * (n + 1)
    k = 0
    v[0] = 0
    z[0] = -1e20
    z[1] = 1e20
    for q in range(1, n):
        while True:
            r = v[k]
            s = ((f[q] + q * q) - (f[r] + r * r)) / (2.0 * (q - r))
            if s > z[k]:
                break
            k -= 1
        k += 1
        v[k] = q
        z[k] = s
        z[k + 1] = 1e20
    d = [0.0] * n
    k = 0
    for q in range(n):
        while z[k + 1] < q:
            k += 1
        r = v[k]
        d[q] = (q - r) * (q - r) + f[r]
    return d


def compute_sdf(mask_img: Image.Image, spread: float = 11.0) -> list[float]:
    """Return normalized SDF array in [0.0, 1.0], contour at 0.5, >0.5 inside."""
    w, h = mask_img.size
    pix = mask_img.tobytes()
    inf = 1e12
    out_g = [0.0 if pix[i] > 118 else inf for i in range(w * h)]
    in_g = [inf if pix[i] > 118 else 0.0 for i in range(w * h)]

    def edt2d(grid: list[float]) -> list[float]:
        tmp = [0.0] * (w * h)
        for x in range(w):
            col = [grid[y * w + x] for y in range(h)]
            res = _edt1d(col, h)
            for y in range(h):
                tmp[y * w + x] = res[y]
        out = [0.0] * (w * h)
        for y in range(h):
            row = tmp[y * w : (y + 1) * w]
            res = _edt1d(row, w)
            base = y * w
            for x in range(w):
                out[base + x] = math.sqrt(res[x])
        return out

    d_out = edt2d(out_g)
    d_in = edt2d(in_g)
    inv = 1.0 / (2.0 * spread)
    return [max(0.0, min(1.0, 0.5 + (d_in[i] - d_out[i]) * inv)) for i in range(w * h)]


def smoothstep(e0: float, e1: float, x: float) -> float:
    t = max(0.0, min(1.0, (x - e0) / (e1 - e0)))
    return t * t * (3.0 - 2.0 * t)


def lerp3(a: tuple[float, float, float], b: tuple[float, float, float], t: float) -> tuple[float, float, float]:
    return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t)


def classify_palette(title: str, tier: str) -> tuple[tuple[float, float, float], tuple[float, float, float], tuple[float, float, float], tuple[float, float, float], tuple[float, float, float]]:
    """Returns (top_col, mid_col, bot_col, outline_col, glow_col) in 0..1 RGB."""
    if any(k in title for k in ("五神", "火", "炎", "魔尊")) and "魔尊" not in title:
        return ((1.0, 0.96, 0.78), (1.0, 0.68, 0.16), (0.86, 0.22, 0.04), (0.14, 0.03, 0.01), (1.0, 0.45, 0.08))
    if any(k in title for k in ("魔尊", "破界", "雷", "镇压")) and "五神" not in title:
        return ((0.96, 0.99, 1.0), (0.52, 0.84, 1.0), (0.24, 0.40, 0.95), (0.04, 0.05, 0.16), (0.36, 0.72, 1.0))
    if any(k in title for k in ("绝世", "万兽", "神匠")):
        return ((1.0, 0.97, 0.88), (0.98, 0.64, 0.94), (0.58, 0.34, 0.96), (0.10, 0.04, 0.16), (0.95, 0.56, 0.95))
    if any(k in title for k in ("剑圣", "登峰", "凌霄", "金身", "富甲", "巨贾")):
        return ((1.0, 0.98, 0.82), (0.98, 0.78, 0.24), (0.66, 0.38, 0.06), (0.14, 0.08, 0.02), (1.0, 0.80, 0.24))
    if any(k in title for k in ("四飞", "登仙", "眷侣", "御风", "摘星", "登云")):
        return ((0.96, 1.0, 1.0), (0.48, 0.92, 0.98), (0.14, 0.52, 0.84), (0.03, 0.10, 0.20), (0.34, 0.86, 1.0))
    if tier == "divine":
        return ((1.0, 0.96, 0.78), (1.0, 0.68, 0.16), (0.86, 0.22, 0.04), (0.14, 0.03, 0.01), (1.0, 0.46, 0.08))
    if tier == "immortal":
        return ((1.0, 0.97, 0.82), (0.96, 0.76, 0.24), (0.64, 0.36, 0.06), (0.14, 0.08, 0.02), (1.0, 0.78, 0.24))
    if tier == "treasure":
        return ((0.96, 0.99, 1.0), (0.54, 0.82, 1.0), (0.24, 0.44, 0.92), (0.04, 0.06, 0.16), (0.38, 0.72, 1.0))
    if tier == "spirit":
        return ((0.94, 1.0, 0.96), (0.50, 0.92, 0.74), (0.16, 0.56, 0.42), (0.03, 0.12, 0.08), (0.34, 0.88, 0.66))
    return ((0.97, 0.97, 0.94), (0.86, 0.84, 0.76), (0.56, 0.54, 0.48), (0.06, 0.06, 0.08), (0.72, 0.76, 0.80))


def shade_sdf_to_rgba(
    sdf: list[float],
    w: int,
    h: int,
    palette: tuple[tuple[float, float, float], ...],
    bevel_depth: float = 1.0,
    glow_strength: float = 0.75,
) -> Image.Image:
    """Shade a crisp SDF field into a high-contrast 3D beveled metallic RGBA strip."""
    top_c, mid_c, bot_c, out_c, glow_c = palette
    buf = bytearray(w * h * 4)
    lx, ly, lz = 0.28, -0.68, 0.68
    ln = math.sqrt(lx * lx + ly * ly + lz * lz)
    lx, ly, lz = lx / ln, ly / ln, lz / ln
    hx, hy, hz = lx, ly, lz + 1.0
    hn = math.sqrt(hx * hx + hy * hy + hz * hz)
    hx, hy, hz = hx / hn, hy / hn, hz / hn

    for y in range(h):
        ym = max(0, y - 1)
        yp = min(h - 1, y + 1)
        v_grad = max(0.0, min(1.0, 1.0 - (y - h * 0.16) / (h * 0.68)))
        row_base = lerp3(bot_c, mid_c, smoothstep(0.0, 0.52, v_grad))
        row_base = lerp3(row_base, top_c, smoothstep(0.48, 1.0, v_grad))
        for x in range(w):
            idx = y * w + x
            d = sdf[idx]
            if d < 0.04:
                continue
            xm = max(0, x - 1)
            xp = min(w - 1, x + 1)
            gx = sdf[y * w + xp] - sdf[y * w + xm]
            gy = sdf[yp * w + x] - sdf[ym * w + x]

            # 3D bevel normal
            nx = -gx * 9.5 * bevel_depth
            ny = -gy * 9.5 * bevel_depth
            nz = 0.52
            nn = math.sqrt(nx * nx + ny * ny + nz * nz)
            nx, ny, nz = nx / nn, ny / nn, nz / nn
            ndotl = max(0.0, nx * lx + ny * ly + nz * lz)
            spec = max(0.0, nx * hx + ny * hy + nz * hz) ** 18

            # Drop shadow offset (+2, +3)
            sx = max(0, x - 2)
            sy = max(0, y - 3)
            ds = sdf[sy * w + sx]
            sh_a = smoothstep(0.40, 0.52, ds) * 0.85

            body = smoothstep(0.488, 0.514, d)
            outline = smoothstep(0.34, 0.375, d) * (1.0 - body)
            glow = math.exp(-max(0.46 - d, 0.0) * 11.0) * smoothstep(0.04, 0.36, d) * glow_strength

            # Fill RGB
            fr = row_base[0] * (0.78 + 0.36 * ndotl) + 0.36 * spec
            fg = row_base[1] * (0.78 + 0.36 * ndotl) + 0.35 * spec
            fb = row_base[2] * (0.78 + 0.36 * ndotl) + 0.31 * spec

            # Composite premultiplied-style cleanly into straight RGBA
            alpha = max(body, outline * 0.98, sh_a * 0.72, glow * 0.55)
            if alpha <= 0.005:
                continue
            r = glow_c[0] * glow * 0.72
            g = glow_c[1] * glow * 0.72
            b = glow_c[2] * glow * 0.72
            # Drop shadow darkens glow
            r = r * (1.0 - sh_a * 0.85) + 0.02 * sh_a * 0.85
            g = g * (1.0 - sh_a * 0.85) + 0.02 * sh_a * 0.85
            b = b * (1.0 - sh_a * 0.85) + 0.03 * sh_a * 0.85
            # Crisp dark outline
            oa = outline * 0.98
            r = r * (1.0 - oa) + out_c[0] * oa
            g = g * (1.0 - oa) + out_c[1] * oa
            b = b * (1.0 - oa) + out_c[2] * oa
            # Crisp body face
            r = r * (1.0 - body) + fr * body
            g = g * (1.0 - body) + fg * body
            b = b * (1.0 - body) + fb * body

            o = idx * 4
            buf[o] = int(max(0.0, min(1.0, r)) * 255)
            buf[o + 1] = int(max(0.0, min(1.0, g)) * 255)
            buf[o + 2] = int(max(0.0, min(1.0, b)) * 255)
            buf[o + 3] = int(max(0.0, min(1.0, alpha)) * 255)
    return Image.frombytes("RGBA", (w, h), bytes(buf))


def rasterize_title_mask(text: str, w: int, h: int) -> Image.Image:
    """Render ultra-crisp classical serif-calligraphy mask with wide tracking (zero bloat)."""
    img = Image.new("L", (w, h), 0)
    draw = ImageDraw.Draw(img)
    chars = list(text.strip())
    n = max(2, len(chars))
    # Keep comfortable vertical & horizontal margin so SDF spread never clips!
    font_px = min(64, int(360 / n))
    font_main = load_font(SERIF, font_px, weight=900)
    font_edge = load_font(SERIF, int(font_px * 1.05), weight=900)
    advance = font_px * 1.15
    total_w = (n - 1) * advance
    start_x = w * 0.5 - total_w * 0.5
    cy = h * 0.52

    for idx, ch in enumerate(chars):
        f = font_edge if (idx == 0 or idx == n - 1) else font_main
        x = start_x + idx * advance
        draw.text((x, cy), ch, fill=255, font=f, anchor="mm")

    # Apply subtle heroic italic shear (-0.06) cleanly with bicubic resampling
    return img.transform((w, h), Image.Transform.AFFINE, (1.0, 0.06, -h * 0.03, 0.0, 1.0, 0.0), resample=Image.Resampling.BICUBIC)


def bake_titles_atlases() -> None:
    TITLE_ART_DIR.mkdir(parents=True, exist_ok=True)
    TITLE_SDF_DIR.mkdir(parents=True, exist_ok=True)
    data = json.loads(TITLES_JSON.read_text(encoding="utf-8"))
    titles = data["titles"]
    cols, rows = 2, 12
    cw, ch = 512, 96
    sdf_atlas = Image.new("L", (cols * cw, rows * ch), 0)
    art_atlas = Image.new("RGBA", (cols * cw, rows * ch), (0, 0, 0, 0))

    print(f"Baking {len(titles)} titles into {cols * cw}x{rows * ch} SDF + Art atlases...")
    for idx, t in enumerate(titles):
        if idx >= cols * rows:
            break
        col = idx % cols
        row = idx // cols
        ox, oy = col * cw, row * ch
        mask = rasterize_title_mask(t["name"], cw, ch)
        sdf = compute_sdf(mask, spread=11.0)
        sdf_cell = Image.frombytes("L", (cw, ch), bytes(int(v * 255) for v in sdf))
        sdf_atlas.paste(sdf_cell, (ox, oy))

        pal = classify_palette(t["name"], t["tier"])
        art_cell = shade_sdf_to_rgba(sdf, cw, ch, pal, bevel_depth=1.0, glow_strength=0.72)
        art_atlas.paste(art_cell, (ox, oy))
        print(f"  [{idx:02d}] {t['id']:22s} ({t['tier']:8s}) -> {t['name']}")

    sdf_path = TITLE_SDF_DIR / "titles_sdf_atlas.png"
    art_path = TITLE_ART_DIR / "titles_art_atlas.png"
    sdf_atlas.save(sdf_path, optimize=True)
    art_atlas.save(art_path, optimize=True)
    print(f"Wrote {sdf_path} ({sdf_path.stat().st_size // 1024} KB)")
    print(f"Wrote {art_path} ({art_path.stat().st_size // 1024} KB)")


def bake_cp_art_atlas() -> None:
    """Bake 3D sculpted gold/emerald/crimson art-digits & 「战」「战斗力」 hero headers."""
    CP_ART_DIR.mkdir(parents=True, exist_ok=True)
    W, H = 640, 384
    atlas = Image.new("RGBA", (W, H), (0, 0, 0, 0))

    gold_pal = ((1.0, 0.99, 0.86), (1.0, 0.80, 0.24), (0.82, 0.36, 0.04), (0.14, 0.05, 0.01), (1.0, 0.64, 0.12))
    emerald_pal = ((0.94, 1.0, 0.96), (0.42, 0.98, 0.64), (0.10, 0.68, 0.32), (0.02, 0.14, 0.06), (0.26, 0.95, 0.54))
    crimson_pal = ((1.0, 0.92, 0.92), (1.0, 0.44, 0.40), (0.72, 0.10, 0.10), (0.18, 0.02, 0.02), (0.98, 0.28, 0.26))

    # Rows 0..2: 16 glyph cells (40x64 each) in Gold, Emerald, Crimson
    glyphs = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", ",", "+", "-", "▲", "▼", "."]
    f_num = load_font(SERIF, 46, weight=900)
    f_sym = load_font(SERIF, 36, weight=900)

    for row_idx, pal in enumerate([gold_pal, emerald_pal, crimson_pal]):
        for col_idx, ch in enumerate(glyphs):
            cell_w, cell_h = 40, 64
            m = Image.new("L", (cell_w, cell_h), 0)
            d = ImageDraw.Draw(m)
            if ch == "▲":
                d.polygon([(20, 14), (33, 48), (7, 48)], fill=255)
            elif ch == "▼":
                d.polygon([(7, 16), (33, 16), (20, 50)], fill=255)
            else:
                f = f_sym if ch in (",", "+", "-", ".") else f_num
                d.text((cell_w * 0.5, cell_h * 0.52), ch, fill=255, font=f, anchor="mm")
            sdf = compute_sdf(m, spread=8.0)
            shaded = shade_sdf_to_rgba(sdf, cell_w, cell_h, pal, bevel_depth=1.15, glow_strength=0.70)
            atlas.paste(shaded, (col_idx * cell_w, row_idx * cell_h))

    # Row 3 (y=192..256): CJK unit art glyphs (万, 亿, 千, 战) in 64x64 cells × Gold/Emerald/Crimson
    f_cjk = load_font(SERIF, 44, weight=900)
    f_seal = load_font(BRUSH, 50)
    row3_specs = [
        (0, "万", f_cjk, gold_pal),
        (1, "亿", f_cjk, gold_pal),
        (2, "千", f_cjk, gold_pal),
        (3, "战", f_seal, gold_pal),
        (4, "万", f_cjk, emerald_pal),
        (5, "亿", f_cjk, emerald_pal),
        (6, "千", f_cjk, emerald_pal),
        (7, "万", f_cjk, crimson_pal),
        (8, "亿", f_cjk, crimson_pal),
        (9, "千", f_cjk, crimson_pal),
    ]
    for ci, ch, font_u, pal in row3_specs:
        m = Image.new("L", (64, 64), 0)
        ImageDraw.Draw(m).text((32, 33), ch, fill=255, font=font_u, anchor="mm")
        sdf = compute_sdf(m, spread=9.0)
        shaded = shade_sdf_to_rgba(sdf, 64, 64, pal, bevel_depth=1.2, glow_strength=0.75)
        atlas.paste(shaded, (ci * 64, 192))

    # Row 4-5 (y=256..384): Hero sculpted headers 「战斗力」 (320x128) and 「战力飙升」 (320x128)
    f_hero = load_font(SERIF, 76, weight=900)
    f_hero4 = load_font(SERIF, 66, weight=900)
    for ox, text, f_use in [(0, "战斗力", f_hero), (320, "战力飙升", f_hero4)]:
        m = Image.new("L", (320, 128), 0)
        dr = ImageDraw.Draw(m)
        chars = list(text)
        adv = 82 if len(chars) == 3 else 70
        sx = 160 - (len(chars) - 1) * adv * 0.5
        for i, ch in enumerate(chars):
            dr.text((sx + i * adv, 66), ch, fill=255, font=f_use, anchor="mm")
        m = m.transform((320, 128), Image.Transform.AFFINE, (1.0, 0.07, -4.5, 0.0, 1.0, 0.0), resample=Image.Resampling.BICUBIC)
        sdf = compute_sdf(m, spread=11.0)
        shaded = shade_sdf_to_rgba(sdf, 320, 128, gold_pal, bevel_depth=1.25, glow_strength=0.80)
        atlas.paste(shaded, (ox, 256))

    out_path = CP_ART_DIR / "cp_art_atlas.png"
    atlas.save(out_path, optimize=True)
    print(f"Wrote {out_path} ({out_path.stat().st_size // 1024} KB)")


if __name__ == "__main__":
    bake_titles_atlases()
    bake_cp_art_atlas()
