"""Cut the drawn sheets into true low-resolution pixel sprites with one shared palette.

  uv run --with numpy --with scipy --with pillow scripts/pixel/build_atlas.py <folder with the sheets>

The hand-listed sheets are below; plan/*.json lists the generated ones (what
was asked for in each cell) and says which look every figure and map object of
the game uses. Writes src/pixel/pages/*.webp (one picture per region, loaded
when first needed), src/pixel/atlas_data.ts and public/art/objects.bin.
"""
import hashlib
import json
import pickle
import struct
import sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import numpy as np
from PIL import Image
from scipy import ndimage as nd
from scipy.optimize import linear_sum_assignment

RAW = Path(sys.argv[1])
OUT = Path(__file__).resolve().parents[2] / 'src/pixel'
COLOURS = 120
CHAR = [f'{r}{c}' for r in 'fsb' for c in '0123']
# sheet: (rows, names, size); size = height in art px for people and monsters,
# or a list of widths in art px.
SHEETS = {
    'houses': (2, ['house', 'smith', 'cloth', 'inn'], [190, 225, 225, 235]),
    'grand': (2, ['medicine', 'hall', 'arch', 'pagoda'], [215, 260, 210, 150]),
    'trees': (2, ['willow', 'tree1', 'tree2', 'peach', 'tree3', 'bush'], [140, 116, 116, 108, 140, 40]),
    'props': (4, ['stall1', 'stall2', 'crates', 'jars', 'lantern', 'stonelamp', 'board', 'banner', 'lion', 'flowers', 'well', 'cart', 'bucket', 'rack', 'lotus', 'boat'],
              [62, 62, 34, 28, 16, 18, 40, 20, 30, 62, 34, 56, 26, 46, 40, 84]),
    'walls': (2, ['wall', 'wallwin', 'wallgate', 'rail', 'citywall', 'bridge'], [90, 90, 96, 100, 200, 210]),
    'npcs': (3, ['smithman', 'pawn', 'clothlady', 'doctor', 'peddler', 'swordlady', 'oldman', 'guard', 'girl', 'keeper', 'monk', 'lady'], 46),
    'mobs': (3, ['bfly1', 'bfly2', 'ant', 'hare', 'pheasant', 'wolf', 'snake', 'bee', 'boar', 'plant', 'bandit', 'tiger'],
             [30, 30, 42, 30, 46, 56, 42, 30, 58, 44, 42, 66]),
    'mobs2': (3, ['mantis', 'goat', 'scarab', 'rhino', 'scorpion', 'spider', 'crab', 'bull', 'deer', 'fox', 'antblack', 'antwhite'],
              [38, 46, 34, 40, 46, 44, 42, 60, 48, 48, 42, 42]),
}
SHEETS['mounts'] = (1, ['mount_w', 'mount_m', 'mount_t'], [52, 66, 60])
SHEETS.update({f'p_{p}': (3, [f'{p}_{c}' for c in CHAR], 48) for p in ('wm', 'wf', 'mm', 'mf', 'tm', 'tf')})


def cells(sheet: Path, rows: int, count: int, holes=False):
    """The `count` objects of a sheet as (rgb, mask), row by row."""
    a = np.asarray(Image.open(sheet).convert('RGB')).astype(int)
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    key = (r > 150) & (b > 150) & (g < 120) & (abs(r - b) < 90)
    # Violet clothes stay: only key colour joined to the border or large and flat.
    lab, n = nd.label(key)
    size = nd.sum(key, lab, range(1, n + 1))
    keep = np.isin(lab, [i + 1 for i, s in enumerate(size) if s > 60])
    if holes:  # Background seen through a tower or a fence; nobody's clothes here.
        keep |= (r > 190) & (b > 190) & (g < 90)
    fg = nd.binary_erosion(~keep, iterations=1 if holes else 2)
    lab, n = nd.label(nd.binary_dilation(fg, iterations=5))
    size = np.asarray(nd.sum(fg, lab, range(1, n + 1)))
    order = np.argsort(-size)
    main = [int(i) + 1 for i in order[:count]]
    centre = {i: nd.center_of_mass(lab == i) for i in main}
    owner = {i: i for i in main}
    for i in (int(i) + 1 for i in order[count:]):
        if size[i - 1] < 40:
            continue
        c = nd.center_of_mass(lab == i)
        owner[i] = min(main, key=lambda m: np.hypot(c[0] - centre[m][0], c[1] - centre[m][1]))
    per = -(-count // rows)
    # Which row: the nearest one that still has room, over the whole sheet at once.
    seats = [r for r in range(rows) for _ in range(min(per, count - r * per))]
    height = a.shape[0] / rows
    cost = [[(centre[i][0] - (r + 0.5) * height) ** 2 for r in seats] for i in main]
    _, seat = linear_sum_assignment(cost)
    ordered = [i for r in range(rows) for i in sorted((m for m, s in zip(main, seat) if seats[s] == r), key=lambda i: centre[i][1])]
    for m in ordered:
        mask = np.isin(lab, [i for i, o in owner.items() if o == m]) & fg
        ys, xs = np.where(mask)
        box = np.s_[ys.min():ys.max() + 1, xs.min():xs.max() + 1]
        yield a[box].astype(np.uint8), mask[box]


def shrink(rgb, mask, scale, least=0.45):
    """Dominant colour of every block, so that edges stay hard."""
    h, w = mask.shape
    nh, nw = max(1, round(h * scale)), max(1, round(w * scale))
    pal = Image.fromarray(rgb).quantize(48, kmeans=1, dither=Image.Dither.NONE)
    idx = np.asarray(pal)
    table = np.asarray(pal.getpalette()[:48 * 3] + [0] * 144)[:144].reshape(48, 3)
    out = np.zeros((nh, nw, 4), np.uint8)
    for y in range(nh):
        y0, y1 = int(y * h / nh), max(int(y * h / nh) + 1, int((y + 1) * h / nh))
        for x in range(nw):
            x0, x1 = int(x * w / nw), max(int(x * w / nw) + 1, int((x + 1) * w / nw))
            m = mask[y0:y1, x0:x1]
            if m.mean() < least:
                continue
            c = np.bincount(idx[y0:y1, x0:x1][m], minlength=48)
            out[y, x] = [*table[c.argmax()], 255]
    solid = out[..., 3] > 0
    # Thin things (poles, chains) fall through the grid: keep more of them.
    if solid.sum() < 0.6 * mask.mean() * solid.size and least > 0.2:
        return shrink(rgb, mask, scale, least - 0.15)
    ys, xs = np.where(solid)
    out = out[ys.min():ys.max() + 1, xs.min():xs.max() + 1]
    solid = out[..., 3] > 0
    edge = solid & ~nd.binary_erosion(solid)
    dark = out[..., :3].astype(float).mean(-1) > 70
    out[edge & dark, :3] = (out[edge & dark, :3] * 0.42 + np.array([26, 14, 24]) * 0.3).astype(np.uint8)
    return out



PLAN = Path(__file__).parent / 'plan'
figures = json.loads((PLAN / 'figures.json').read_text())   # looks: {name: height px}, of: {asset id: name}, pages: {name: page}
objects = json.loads((PLAN / 'objects.json').read_text())   # use: {path: [kind, look or material]}, sizes: {look: width px}, pages, meta
sheets = json.loads((PLAN / 'sheets.json').read_text())     # [{id, cols, kind, items}]
WORLD_PER_PX = 2.5
# Shorter than their picture suggests: things that fly or lie flat.
SMALL = {'蝶': 24, '蜂': 26, '蜗牛': 24, '人参果': 26}


def figure_height(name: str, person: bool = False) -> int:
    for key, size in SMALL.items():
        if key in name:
            return size
    size = figures['looks'][name] / WORLD_PER_PX * 1.42
    if person:  # Sitting and bowed people were measured too short.
        return 34 if '小孩' in name else round(min(60, max(44, size)))
    return round(min(150 if name[-1] in '树杨柳桐' else 112, max(24, size)))


def object_width(look: str) -> int:
    px = objects['sizes'][look]
    # Small things grow like the people do, big ones keep their place on the map.
    grow = 1.8 if px < 60 else 1.3 if px < 120 else 1.0 if px > 320 else 1.3 - 0.3 * (px - 120) / 200
    return round(min(400 if look[0] == 'w' else 300, max(14, px / WORLD_PER_PX * grow)))


def listed(sheet):
    rows, names, size = SHEETS[sheet]
    parts = list(cells(RAW / f'{sheet}.png', rows, len(names)))
    if isinstance(size, int):
        stand = [p[1].shape[0] for i, p in enumerate(parts) if len(names) != 12 or not sheet.startswith('p_') or i % 4 == 0]
        scales = [size / np.median(stand)] * len(parts)
    else:
        scales = [s / p[1].shape[1] for s, p in zip(size, parts)]
    return [(n, shrink(rgb, mask, s)) for n, (rgb, mask), s in zip(names, parts, scales)]


def planned(s):
    file = RAW / f"{s['id']}.png"
    if not file.exists():
        return []
    names = [i[0] for i in s['items']]
    cols = s.get('cols', 4)
    out = []
    for name, (rgb, mask) in zip(names, cells(file, -(-len(names) // cols), len(names), s['kind'] == 'obj')):
        h, w = mask.shape
        if s['kind'] == 'obj':
            scale = object_width(name) / w
        else:
            tall = figure_height(name, s['kind'] == 'npc')
            scale = min(tall / h, tall * 1.7 / w)
        out.append((name, shrink(rgb, mask, scale)))
    return out


def job(x):
    """The sprites of one sheet; kept until the sheet, its sizes or this program change."""
    file = RAW / f"{x if isinstance(x, str) else x['id']}.png"
    if not file.exists():
        return []
    sizes = [] if isinstance(x, str) else [object_width(i[0]) if x['kind'] == 'obj' else figure_height(i[0]) for i in x['items']]
    state = repr((x, sizes, file.stat().st_mtime_ns)).encode() + Path(__file__).read_bytes().split(b'def main')[0]
    kept = RAW / '.cut' / f'{hashlib.sha1(state).hexdigest()}.pickle'
    if kept.exists():
        return pickle.loads(kept.read_bytes())
    made = listed(x) if isinstance(x, str) else planned(x)
    kept.parent.mkdir(exist_ok=True)
    kept.write_bytes(pickle.dumps(made))
    return made


def main():
    sprites = {}
    with ProcessPoolExecutor(6) as pool:
        for part in pool.map(job, [n for n in SHEETS if n not in ('npcs', 'mobs', 'mobs2')] + sheets):
            sprites.update(part)
    wanted = {**figures['pages'], **objects['pages']}
    page_of = {n: wanted.get(n) or ('core' if n not in wanted else None) for n in sprites}
    pages = defaultdict(list)
    for n, p in page_of.items():
        if p:
            pages[p].append(n)
    order = ['core'] + sorted(p for p in pages if p != 'core')
    folder = OUT / 'pages'
    folder.mkdir(parents=True, exist_ok=True)
    for old in folder.glob('*'):
        old.unlink()
    place, total = {}, 0
    for number, page in enumerate(order):
        names = sorted(pages[page], key=lambda n: (-sprites[n].shape[0], n))
        width = max(320 if len(names) > 1 else 1, min(1024, int((sum(sprites[n].shape[0] * sprites[n].shape[1] for n in names) * 1.15) ** 0.5)))
        width = max(width, max(sprites[n].shape[1] for n in names))
        x = y = row = 0
        for n in names:
            h, w = sprites[n].shape[:2]
            if x + w > width:
                x, y, row = 0, y + row + 1, 0
            place[n] = (number, x, y, w, h, anchor(sprites[n]))
            x, row = x + w + 1, max(row, h)
        atlas = np.zeros((y + row, width, 4), np.uint8)
        for n in names:
            _, px, py, w, h, _ = place[n]
            atlas[py:py + h, px:px + w] = sprites[n]
        solid = atlas[..., 3] > 0
        flat = Image.fromarray(atlas[solid][:, :3].reshape(1, -1, 3)).quantize(COLOURS, kmeans=3, dither=Image.Dither.NONE)
        index = np.zeros(solid.shape, np.uint8)
        index[solid] = np.asarray(flat).ravel() + 1
        png = Image.fromarray(index, 'P')
        png.putpalette([0, 0, 0] + flat.getpalette()[:COLOURS * 3])
        png.info['transparency'] = 0
        file = folder / f'{page}.webp'
        png.convert('RGBA').save(file, lossless=True, quality=100, method=6)
        total += file.stat().st_size
        print(page, len(names), atlas.shape[:2], file.stat().st_size, 'bytes')
    write_data(place, order)
    print(len(place), 'sprites', total, 'bytes; not placed:', [n for n in sprites if n not in place][:20])


def anchor(sprite):
    """The column of the feet, so that a drawn weapon does not shift the body."""
    a = sprite[..., 3] > 0
    if a.shape[0] > 56 or a.shape[1] > a.shape[0] * 1.2:
        return a.shape[1] // 2
    return round(float(np.where(a[-5:])[1].mean()))


def write_data(place, order):
    names = list(place)
    number = {n: i for i, n in enumerate(names)}
    rows = ';'.join(f"{n},{','.join(map(str, place[n]))}" for n in names)
    ids = defaultdict(list)
    for asset, look in figures['of'].items():
        if look in number:
            ids[look].append(asset[0] + asset.split('/')[1][:6])
    short = [i for v in ids.values() for i in set(v)]
    clash = [i for i, c in Counter(short).items() if c > 1]
    assert not clash, clash
    actors = ';'.join(f"{number[n]}:{''.join(sorted(set(v)))}" for n, v in ids.items())
    (OUT / 'atlas_data.ts').write_text(
        '// Written by scripts/pixel/build_atlas.py.\n'
        f'export const PAGES = {json.dumps(order, ensure_ascii=False)};\n'
        '/** name, page, x, y, width, height, foot column */\n'
        f"export const SPRITE_ROWS = '{rows}';\n"
        '/** sprite number : kind letter and first six letters of every game figure that looks like it */\n'
        f"export const ACTOR_ROWS = '{actors}';\n")
    # Map objects: "XPO2" u32 n, n x {u32 key, u16 w h, i16 x0 y0 x1 y1, u8 r g b, u8 kind, u16 look, 32 B outline}
    kinds = {'x': 0, 's': 1, 'p': 2, 'f': 3, 'a': 4, 'portal': 5}
    words = {'p': ['rock', 'brick', 'plaster', 'wood', 'roof', 'earth', 'plant', 'ice', 'metal'],
             'f': ['natural', 'slab', 'plank', 'water', 'carpet', 'steps', 'crop', 'grass', 'plaza', 'road', 'green', 'medallion', 'dirt'],
             'a': ['鱼', '鸟', '蝴蝶', '气泡', '烟']}
    rows = []
    for path, (kind, look) in objects['use'].items():
        m = objects['meta'].get(path)
        if not m:
            continue
        if kind == 's' and look not in number:
            print('no picture for', path, look)
            kind = 'x'
        n = number[look] if kind == 's' else words[kind].index(look) if kind in words else 0
        rows.append((m['key'], struct.pack('<I2H4h4BH', m['key'], *m['box'], *m['rgb'], kinds[kind], n) + bytes.fromhex(m['shape'])))
    rows.sort()
    (OUT.parents[1] / 'public/art/objects.bin').write_bytes(b'XPO2' + struct.pack('<I', len(rows)) + b''.join(r for _, r in rows))
    print(len(rows), 'map objects')


if __name__ == '__main__':
    main()
