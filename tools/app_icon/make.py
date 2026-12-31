"""Every size of the app icon, made from the one picture the owner chose.

    uv run --with pillow --with numpy --with scipy python tools/app_icon/make.py

reads  app-icon/source.jpg   (square, 1024 pixels)
writes app-icon/out/         (see README.md beside this file)

The folder app-icon/ is not in the repository: the picture is not public. The
picture is only cut, scaled and masked. Its thin white frame is left out where
a mask or a small size would cut it into pieces; the paint around the letters
is then continued outwards with the picture's own colours. The smallest sizes
show the letters alone, on one colour of the picture.
"""

import argparse
import pathlib
import shutil
import struct
import subprocess
import sys
from io import BytesIO

import numpy as np
from PIL import Image, ImageDraw, ImageFilter
from scipy import ndimage

REPO = pathlib.Path(__file__).resolve().parents[2]
SIDE = 1024
BORDER = 512
FRAME = 50  # from the edge to the paint inside the white frame
OUTLINE, SHADOW = 38, 95  # how far the white border and the shadow of the ink reach
# The smallest circle around the ink of the letters: middle and radius.
LETTERS, REACH = (530, 564), 498
# Android: 108 units wide; every mask shows the inner circle of 66.
CANVAS, SAFE = 108, 33
DENSITIES = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}
WINDOWS = (32, 16, 20, 24, 40, 48, 64, 128, 256)  # 32 first: Tauri's window icon
SMALL = 40  # up to this size the frame is left out
TINY = 24  # up to this size only the letters are left, on one colour
GROUND = (214, 104, 164)
CLOSE = (20, 58, 972, 1010)  # the square around the letters and their white border


def from_ink(picture: np.ndarray) -> np.ndarray:
    """How far each pixel is from the ink of the letters."""
    ink = ndimage.binary_opening(picture.max(2) < 24, iterations=2)
    label, _ = ndimage.label(ink)
    size = np.bincount(label.ravel())
    size[0] = 0
    return ndimage.distance_transform_edt(~(size > 800)[label])


def continued(picture: np.ndarray, paint: np.ndarray) -> np.ndarray:
    """The colours of the `paint` pixels, carried on over all others."""
    side = len(paint)

    def eighth(values: np.ndarray) -> np.ndarray:  # smooth anyway, and fast
        return values.reshape(side // 8, 8, side // 8, 8).mean((1, 3))

    weight = eighth(paint.astype(float))
    known = [eighth(picture[..., c] * paint) for c in range(3)]
    colour, share = [np.zeros_like(weight) for _ in known], np.zeros_like(weight)
    # Near pixels first, far ones where there are no near ones.
    for reach in (3, 8, 20, 50):
        amount = ndimage.gaussian_filter(weight, reach)
        take = np.clip(amount * 12, 0, 1) * (1 - share)
        for c, values in enumerate(known):
            colour[c] += ndimage.gaussian_filter(values, reach) / np.maximum(amount, 1e-6) * take
        share += take
    planes = [Image.fromarray((c / np.maximum(share, 1e-6)).astype("float32")) for c in colour]
    return np.dstack([np.asarray(p.resize((side, side), Image.BICUBIC)) for p in planes])


def without_frame(whole: Image.Image) -> Image.Image:
    """The picture with `BORDER` more pixels on each side and no white frame."""
    picture = np.asarray(whole).astype(int)
    distance = from_ink(picture)
    inside = np.zeros((SIDE, SIDE), bool)
    inside[FRAME:-FRAME, FRAME:-FRAME] = True
    # The left stroke is the only part of the letters that lies over the frame.
    over = (distance < OUTLINE) & ~inside
    paint = inside & (distance >= OUTLINE + 4)

    def pad(values: np.ndarray) -> np.ndarray:
        return np.pad(values, [(BORDER, BORDER)] * 2 + [(0, 0)] * (values.ndim - 2))

    wide = pad(picture).astype(float)
    # The shadow of the letters fades out, the paint goes on.
    beyond = ndimage.distance_transform_edt(~pad(inside))
    near = np.exp(-((beyond / 26) ** 2))[..., None]
    fill = continued(wide, pad(paint)) * near
    fill += continued(wide, pad(paint & (distance > SHADOW))) * (1 - near)
    # The brush marks go on as in a mirror, the letters do not.
    box = picture[FRAME:-FRAME, FRAME:-FRAME].astype(float)
    free = ndimage.binary_erosion(paint[FRAME:-FRAME, FRAME:-FRAME], iterations=10, border_value=1)
    marks = (box - ndimage.gaussian_filter(box, (12, 12, 0))) * free[..., None]
    fill += np.pad(marks, [(BORDER + FRAME, BORDER + FRAME)] * 2 + [(0, 0)], "reflect")
    keep = pad(inside | over).astype(float)
    soft = (ndimage.gaussian_filter(keep, 2.5) * 2 - 1).clip(0, 1)[..., None]
    return Image.fromarray((wide * soft + fill * (1 - soft)).clip(0, 255).astype("uint8"))


def letters_only(whole: Image.Image) -> Image.Image:
    """The same letters with their white border, on one colour of the picture."""
    distance = from_ink(np.asarray(whole).astype(int))
    out = np.full((SIDE, SIDE, 3), GROUND, "uint8")
    out[distance < 30] = 255
    out[distance < 2] = 0
    return Image.fromarray(out).crop(CLOSE)


def scaled(picture: Image.Image, size: int) -> Image.Image:
    """A smaller copy; small ones get their edges back."""
    small = picture.resize((size, size), Image.LANCZOS)
    return small.filter(ImageFilter.UnsharpMask(0.7, 110, 0)) if size <= 64 else small


def rounded(size: int, radius: float) -> Image.Image:
    big = Image.new("L", (size * 4, size * 4), 0)
    ImageDraw.Draw(big).rounded_rectangle((0, 0, size * 4 - 1, size * 4 - 1), radius * 4, fill=255)
    return big.resize((size, size), Image.LANCZOS)


def png(picture: Image.Image) -> bytes:
    data = BytesIO()
    picture.save(data, "PNG", optimize=True)
    return data.getvalue()


def ico(pictures: list[Image.Image]) -> bytes:
    """A Windows icon that keeps the order of `pictures`."""
    data = [png(p.convert("RGBA")) for p in pictures]
    head, place = struct.pack("<HHH", 0, 1, len(data)), 6 + 16 * len(data)
    for picture, one in zip(pictures, data):
        side = picture.width % 256
        head += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(one), place)
        place += len(one)
    return head + b"".join(data)


def mac(plain: Image.Image) -> Image.Image:
    """The usual form on a Mac: a rounded tile of 824 in 1024, and its shadow."""
    mask = rounded(824, 185.4)
    shadow = Image.new("L", (SIDE, SIDE), 0)
    shadow.paste(mask.point(lambda v: round(v * 0.3)), (100, 112))
    out = Image.new("RGBA", (SIDE, SIDE), (0, 0, 0, 0))
    out.putalpha(shadow.filter(ImageFilter.GaussianBlur(14)))
    tile = Image.new("RGBA", (SIDE, SIDE), (0, 0, 0, 0))
    tile.paste(plain.resize((824, 824), Image.LANCZOS), (100, 100), mask)
    return Image.alpha_composite(out, tile)


def write_mac(picture: Image.Image, out: pathlib.Path) -> None:
    if sys.platform != "darwin":
        print("no icon.icns: iconutil is only on a Mac")
        return
    folder = out / "icon.iconset"
    folder.mkdir()
    for size in (16, 32, 128, 256, 512):
        for times, tail in ((1, ""), (2, "@2x")):
            name = f"icon_{size}x{size}{tail}.png"
            (folder / name).write_bytes(png(scaled(picture, size * times)))
    subprocess.run(["iconutil", "-c", "icns", str(folder), "-o", str(out / "icon.icns")], check=True)
    shutil.rmtree(folder)


def write_android(wide: Image.Image, out: pathlib.Path) -> None:
    half = CANVAS / 2 * REACH / SAFE  # in pixels of the picture
    x, y = (at + BORDER for at in LETTERS)
    layer = wide.crop((round(x - half), round(y - half), round(x + half), round(y + half)))
    seen = layer.crop(tuple(round(layer.width * at / CANVAS) for at in (18, 18, 90, 90)))
    colour = "#%02X%02X%02X" % layer.resize((1, 1), Image.BOX).getpixel((0, 0))
    res = out / "res"
    for name, times in DENSITIES.items():
        folder = res / f"mipmap-{name}"
        folder.mkdir(parents=True)
        size = round(CANVAS * times)
        layer.resize((size, size), Image.LANCZOS).save(folder / "ic_launcher_fg.webp", quality=92, method=6)
        old = scaled(seen, round(48 * times)).convert("RGBA")
        old.putalpha(rounded(old.width, old.width * 0.2))
        (folder / "ic_launcher.png").write_bytes(png(old))
    space = 'xmlns:android="http://schemas.android.com/apk/res/android"'
    for name, text in {
        "drawable/ic_launcher_bg.xml": f'<shape {space} android:shape="rectangle">\n'
        f'    <solid android:color="{colour}" />\n</shape>\n',
        "mipmap-anydpi-v26/ic_launcher.xml": f"<adaptive-icon {space}>\n"
        '    <background android:drawable="@drawable/ic_launcher_bg" />\n'
        '    <foreground android:drawable="@mipmap/ic_launcher_fg" />\n</adaptive-icon>\n',
    }.items():
        (res / name).parent.mkdir()
        (res / name).write_text('<?xml version="1.0" encoding="utf-8"?>\n' + text)
    (out / "store-512.png").write_bytes(png(seen.resize((512, 512), Image.LANCZOS)))


def make(source: pathlib.Path, out: pathlib.Path) -> None:
    whole = Image.open(source).convert("RGB")
    if whole.size != (SIDE, SIDE):
        raise SystemExit(f"{source} is {whole.width}x{whole.height}, not {SIDE}x{SIDE}")
    wide = without_frame(whole)
    plain = wide.crop((BORDER, BORDER, BORDER + SIDE, BORDER + SIDE))
    letters = letters_only(whole)
    if out.exists():
        shutil.rmtree(out)
    for name in ("android", "windows", "macos", "launcher", "web"):
        (out / name).mkdir(parents=True)

    def flat(size: int) -> Image.Image:
        if size <= TINY:
            return scaled(letters, size)
        return scaled(plain if size <= SMALL else whole, size)

    write_android(wide, out / "android")
    write_mac(mac(plain), out / "macos")
    (out / "windows/icon.ico").write_bytes(ico([flat(size) for size in WINDOWS]))
    for name, size in {"32x32": 32, "128x128": 128, "128x128@2x": 256, "icon": 512}.items():
        (out / f"launcher/{name}.png").write_bytes(png(flat(size).convert("RGBA")))
    web = {"favicon-16": 16, "favicon-32": 32, "favicon-192": 192, "apple-touch-icon": 180, "logo": 102}
    for name, size in web.items():
        (out / f"web/{name}.png").write_bytes(png(scaled(letters if size <= TINY else plain, size)))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--source", type=pathlib.Path, default=REPO / "app-icon/source.jpg")
    parser.add_argument("--out", type=pathlib.Path, default=REPO / "app-icon/out")
    options = parser.parse_args()
    if not options.source.is_file():
        raise SystemExit(f"no picture at {options.source}: it is not in the repository, ask the owner")
    make(options.source, options.out)
    print(options.out)


if __name__ == "__main__":
    main()
