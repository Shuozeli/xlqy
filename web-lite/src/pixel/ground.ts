// The pixel ground. The map says which plates (paving, river, lake…) lie
// where; every art pixel takes the topmost plate's material, and each material
// is a small pattern in world space, so plates join without seams.

import { FLOORS, ObjectKind, objectMeta, objectShape, tileColor, type ObjectMeta } from '../art';
import type { SceneMapObjectView, SceneMapResourceView } from '../generated/facade/xlqy_web_facade.js';
import { packagePath, tilePath } from '../world/paths';
import { filled, lean } from './pieces';
import { cloud, hash, hex, ramp, settle, shades, type Rgb } from './tones';

/** World px per art pixel. */
export const WORLD_PER_PX = 2.5;
export const CHUNK_W = 128;
export const CHUNK_H = 96;

/** The materials after Dirt take their colour from the map itself. */
const enum M { Grass, Road, Plaza, Brick, Green, Water, Medallion, Steps, Wood, Dirt, Earth, Slab, Plank, Carpet, Crop, Stairs, StairsLeft, StairsRight }
/** dark … light */
const GRASS = ramp('4b7a3a 5c9144 6da64c 86bd5a b2d672');
const STONE: Record<number, Rgb[]> = {
  [M.Road]: ramp('a3937f b7a78f c2b299 c9baa0 d1c3a9'),
  [M.Plaza]: ramp('b39b80 c9b193 d2bb9c d9c4a5 e0cdae'),
  [M.Brick]: ramp('8b8784 9c9791 a5a099 aca79f b4afa6'),
};
const WATER = ramp('2f6f8f 3b86a3 4c9db4 72bfc6 c4ecdf');
const DIRT = ramp('8a6a49 a5825a b8966a c9a97c d9bd90');
const WOOD = ramp('5e3f33 85593f a06f4a b98658 cfa06e');

interface Plate { x0: number; y0: number; x1: number; y1: number; material: M; tone: number; shape: Uint8Array | null; loose: boolean }

/** By the words of the object table. */
const FLOOR: Record<string, M> = {
  natural: M.Earth, slab: M.Slab, plank: M.Plank, water: M.Water, carpet: M.Carpet, steps: M.Stairs, crop: M.Crop, grass: M.Grass,
  plaza: M.Plaza, road: M.Road, green: M.Green, medallion: M.Medallion, dirt: M.Dirt,
};
const ragged = (m: M): boolean => m === M.Dirt || m === M.Earth || m === M.Grass || m === M.Crop;

export class PixelGround {
  private map: SceneMapResourceView | null = null;
  private plates: Plate[] = [];
  private chunks = new Map<string, HTMLCanvasElement>();
  /** Palettes of this map's own colours; plates and tiles name them by number. */
  private tones: Rgb[][] = [];
  private toneOf = new Map<Rgb[], number>();
  private tiles: { material: M; tone: number }[] = [];

  use(map: SceneMapResourceView): void {
    if (this.map === map) return;
    this.map = map;
    this.chunks.clear();
    this.plates = [];
    this.tones = [];
    this.toneOf.clear();
    const measured = map.tile_names.map((name) => tileColor(tilePath(map.tile_base, name))?.color ?? ([70, 80, 60] as const));
    const calm = settle(Array.from(map.tile_indices, (i) => measured[i - 1]).filter(Boolean), 75);
    // Lake beds and caves have blue rock underfoot, not water.
    const dry = /洞[^庭]|洞$|底|秘道/.test(map.tile_base.replace(/\/$/, '')) || (/洞庭湖/.test(map.tile_base) && map.map !== '洞庭湖');
    this.tiles = measured.map((c) => this.tileOf(c, calm(c), dry));
    const ground = calm(measured[(map.tile_indices.find((i) => i > 0) ?? 1) - 1] ?? [70, 80, 60]);
    const floors = [...map.ground_objects, ...map.scene_objects].flatMap((o) => {
      const path = packagePath(o.sprite), meta = objectMeta(path);
      if (meta?.kind === ObjectKind.Floor) return [{ o, path, meta, forceWater: false }];
      // Moat bridge tiles carry the water channel under the bridge so the moat never breaks into grass.
      if (meta && /护城河加桥/.test(path)) return [{ o, path, meta, forceWater: true }];
      return [];
    });
    const byKind = FLOORS.map((_, look) => settle(floors.filter((f) => !f.forceWater && f.meta.look === look).map((f) => f.meta.color), 100));
    // Bare earth takes after the ground it lies on (snow stays white).
    const blend = (c: Rgb): Rgb => (Math.min(...c) > 150 ? c : (c.map((v, i) => Math.round(v * 0.45 + ground[i] * 0.55)) as unknown as Rgb));
    for (const f of floors) {
      if (f.forceWater) {
        this.plates.push(this.plateOf(f.o, f.path, f.meta, f.meta.color, M.Water));
      } else {
        this.plates.push(this.plateOf(f.o, f.path, f.meta, FLOORS[f.meta.look] === 'natural' ? blend(byKind[f.meta.look](f.meta.color)) : byKind[f.meta.look](f.meta.color)));
      }
    }
  }

  private tone(c: Rgb): number {
    const t = shades(c);
    let n = this.toneOf.get(t);
    if (n === undefined) {
      n = this.tones.push(t) - 1;
      this.toneOf.set(t, n);
    }
    return n;
  }

  private tileOf(c: Rgb, calm: Rgb, dry: boolean): { material: M; tone: number } {
    const light = Math.max(...c), spread = light - Math.min(...c);
    if (!dry && c[2] > c[0] + 12 && c[2] >= c[1] - 4 && spread > 24) return { material: M.Water, tone: 0 };
    // The meadow green of the sample; darker or odd greens keep their own.
    if (!dry && c[1] > c[0] + 8 && c[1] > c[2] + 12 && light > 60) return { material: M.Grass, tone: 0 };
    return { material: M.Earth, tone: this.tone(calm) };
  }

  private plateOf(o: SceneMapObjectView, path: string, meta: ObjectMeta, colour: Rgb, overrideMaterial?: M): Plate {
    let material = overrideMaterial ?? FLOOR[FLOORS[meta.look]];
    // Paving that is mostly green is lawn; steps run along the edge they end in.
    if (material === M.Slab && colour[1] > colour[0] + 6 && colour[1] > colour[2] + 10) material = M.Grass;
    if (material === M.Stairs) material += [2, 0, 1][lean(objectShape(path)) + 1];
    const sx = (o.x2 - o.x1) / meta.w, sy = (o.y2 - o.y1) / meta.h;
    const full = /砖地\/00[12]\//.test(path) && material !== M.Road && meta.w === 512;
    return {
      x0: o.x1 + meta.x0 * sx, y0: o.y1 + meta.y0 * sy, x1: o.x1 + (meta.x1 + 1) * sx, y1: o.y1 + (meta.y1 + 1) * sy,
      material, tone: this.tone(colour), shape: full ? null : (objectShape(path) ?? null),
      // Canals are built straight; lakes, meadows and bare earth end raggedly.
      loose: ragged(material) || /江陵府\/地面\/(路|过渡)|地表变化/.test(path) || (material === M.Water && !/城里河|护城河|水池|码头/.test(path)),
    };
  }

  chunk(cx: number, cy: number): HTMLCanvasElement {
    const key = `${cx},${cy}`;
    const old = this.chunks.get(key);
    if (old) {
      this.chunks.delete(key);
      this.chunks.set(key, old);
      return old;
    }
    const canvas = document.createElement('canvas');
    canvas.width = CHUNK_W;
    canvas.height = CHUNK_H;
    this.paint(canvas.getContext('2d')!, cx * CHUNK_W, cy * CHUNK_H);
    this.chunks.set(key, canvas);
    if (this.chunks.size > 90) this.chunks.delete(this.chunks.keys().next().value!);
    return canvas;
  }

  private paint(ctx: CanvasRenderingContext2D, ox: number, oy: number): void {
    const pad = 4;
    const w = CHUNK_W + pad * 2, h = CHUNK_H + pad * 2;
    const grid = new Uint8Array(w * h);
    const tint = new Uint16Array(w * h);
    const wx0 = (ox - pad) * WORLD_PER_PX, wy0 = (oy - pad) * WORLD_PER_PX;
    const near = this.plates.filter((p) => p.x1 > wx0 && p.x0 < wx0 + w * WORLD_PER_PX && p.y1 > wy0 && p.y0 < wy0 + h * WORLD_PER_PX);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const wx = wx0 + (x + 0.5) * WORLD_PER_PX, wy = wy0 + (y + 0.5) * WORLD_PER_PX;
      // Earth and grass meet in a ragged line, not along the map's cells.
      const jx = (cloud(ox + x, oy + y, 7, 41) - 0.5) * 44 + (cloud(ox + x, oy + y, 24, 42) - 0.5) * 90;
      const grit = (hash(ox + x, oy + y, 45) - 0.5) * 16;
      const jy = (cloud(ox + x, oy + y, 7, 43) - 0.5) * 30 + (cloud(ox + x, oy + y, 24, 44) - 0.5) * 60;
      let hit: { material: M; tone: number } | null = null;
      for (let i = near.length - 1; i >= 0 && !hit; i--) {
        const p = near[i], loose = p.loose;
        if (covers(p, loose ? wx + jx + grit : wx, loose ? wy + jy + grit * 0.6 : wy)) hit = p;
      }
      hit ??= this.base(wx + jx * 1.7 + grit, wy + jy * 1.7 + grit);
      grid[y * w + x] = hit.material;
      tint[y * w + x] = hit.tone;
    }
    const image = ctx.createImageData(CHUNK_W, CHUNK_H);
    for (let y = 0; y < CHUNK_H; y++) for (let x = 0; x < CHUNK_W; x++) {
      let c = colour(grid, w, x + pad, y + pad, ox + x, oy + y, this.tones[tint[(y + pad) * w + x + pad]] ?? DIRT);
      if (grid[(y + pad) * w + x + pad] === M.Medallion) c = this.medallion((ox + x + 0.5) * WORLD_PER_PX, (oy + y + 0.5) * WORLD_PER_PX) ?? c;
      const at = (y * CHUNK_W + x) * 4;
      image.data[at] = c[0]; image.data[at + 1] = c[1]; image.data[at + 2] = c[2]; image.data[at + 3] = 255;
    }
    ctx.putImageData(image, 0, 0);
  }

  /** A round lotus inlay in the middle of an ornamented plate (seen at the 2:1 angle). */
  private medallion(wx: number, wy: number): Rgb | null {
    const p = this.plates.find((q) => q.material === M.Medallion && wx >= q.x0 && wx <= q.x1 && wy >= q.y0 && wy <= q.y1 && covers(q, wx, wy));
    if (!p) return null;
    const dx = (wx - (p.x0 + p.x1) / 2) / WORLD_PER_PX, dy = ((wy - (p.y0 + p.y1) / 2) / WORLD_PER_PX) * 2;
    const r = Math.hypot(dx, dy) / ((p.x1 - p.x0) / WORLD_PER_PX / 2), a = Math.atan2(dy, dx);
    if (r > 0.66) return null;
    const line = hex('8f5f4a'), rose = hex('c98a6b'), pale = hex('efdcb6'), jade = hex('6f9a86');
    if (r > 0.62 || (r > 0.52 && r < 0.545)) return line;
    if (r > 0.545) return Math.floor((a / Math.PI) * 16 + 32) % 2 ? jade : pale;
    const petal = Math.abs(Math.cos(a * 4)), inner = Math.abs(Math.sin(a * 4));
    if (r < 0.1) return r > 0.08 ? line : hex('e3b45a');
    if (r < 0.14 + 0.18 * inner) return r > 0.115 + 0.18 * inner ? line : pale;
    if (r < 0.2 + 0.28 * petal) return r > 0.175 + 0.28 * petal ? line : rose;
    return hex('dcc7a4');
  }

  private base(wx: number, wy: number): { material: M; tone: number } {
    const map = this.map!;
    const col = Math.max(0, Math.min(map.tile_cols - 1, Math.floor((wx / map.world_w) * map.tile_cols)));
    const row = Math.max(0, Math.min(map.tile_rows - 1, Math.floor((wy / map.world_h) * map.tile_rows)));
    return this.tiles[map.tile_indices[row * map.tile_cols + col] - 1] ?? this.tiles[0] ?? { material: M.Grass, tone: 0 };
  }
}

function covers(p: Plate, wx: number, wy: number): boolean {
  if (wx < p.x0 || wx > p.x1 || wy < p.y0 || wy > p.y1) return false;
  const u = (wx - p.x0) / (p.x1 - p.x0), v = (wy - p.y0) / (p.y1 - p.y0);
  return p.shape ? filled(p.shape, u, v) : Math.abs(u - 0.5) + Math.abs(v - 0.5) <= 0.502;
}

const soft = (m: number) => m === M.Grass;

function colour(grid: Uint8Array, w: number, gx: number, gy: number, x: number, y: number, tone: Rgb[]): Rgb {
  const m = grid[gy * w + gx];
  const at = (dx: number, dy: number) => grid[(gy + dy) * w + gx + dx];
  if (m === M.Water) {
    for (let d = 1; d <= 4; d++) if (at(0, -d) !== M.Water) return d === 1 ? hex('6b625f') : d < 4 ? hex(hash(x >> 3, y >> 1) > 0.5 ? '9a8f86' : '8a807a') : WATER[0];
    if (at(0, 1) !== M.Water || at(1, 0) !== M.Water || at(-1, 0) !== M.Water) return hex('d9cfba');
    if (at(0, 2) !== M.Water) return WATER[0];
    const n = cloud(x, y * 3, 60, 7);
    const wave = Math.sin(x / 7 + Math.floor(y / 4) * 2.4) > 0.86 && hash(x >> 4, y >> 2, 3) > 0.55 && y % 4 === 0;
    return wave ? WATER[hash(x >> 4, y >> 2, 4) > 0.7 ? 4 : 3] : n > 0.55 ? WATER[2] : WATER[1];
  }
  // Grass grows a little over every hard edge.
  if (m !== M.Grass && (soft(at(0, 1)) || soft(at(0, 2)))) {
    if (hash(x >> 1, y, 21) > 0.62) return GRASS[2];
    if (soft(at(0, 1))) return hex('5d5048');
  }
  if (m !== M.Grass && (soft(at(1, 0)) || soft(at(-1, 0)) || soft(at(0, -1))) && hash(x, y, 22) > 0.45) return GRASS[1];
  if (m === M.Grass) {
    if (!soft(at(0, -1)) && at(0, -1) !== M.Water) return GRASS[0];
    return grass(x, y);
  }
  if (m === M.Earth || m === M.Crop) {
    const n = cloud(x, y * 2, 34, 9);
    if (m === M.Crop && ((((x + 2 * y) % 14) + 14) % 14) < 4) return tone[(((x + 2 * y) % 14) + 14) % 14 < 1 ? 0 : 1];
    const gx9 = Math.floor(x / 11), gy9 = Math.floor(y / 8), r = hash(gx9, gy9, 81);
    // Pebbles and cracks.
    const px = x - gx9 * 11 - Math.floor(hash(gx9, gy9, 82) * 7), py = y - gy9 * 8 - Math.floor(hash(gx9, gy9, 83) * 5);
    if (r > 0.86 && px >= 0 && px < 3 && py >= 0 && py < 2) return tone[py === 0 ? 4 : 1];
    if (r < 0.1 && py === px >> 1 && px >= 0 && px < 7) return tone[1];
    return n > 0.68 ? tone[3] : tone[2];
  }
  if (m === M.Slab) return slab(x, y, [tone[1], tone[2], tone[2], tone[3], tone[4]], 24, 48, 0);
  if (m >= M.Stairs) {
    const step = Math.floor(m === M.Stairs ? y : m === M.StairsLeft ? y - x / 2 : y + x / 2);
    return tone[[1, 4, 3, 3, 2][((step % 5) + 5) % 5]];
  }
  if (m === M.Plank) return (((x + 2 * y) % 12) + 12) % 12 < 1 ? tone[0] : tone[hash(Math.floor((x + 2 * y) / 12), 1) > 0.5 ? 2 : 3];
  if (m === M.Carpet) return at(0, 1) !== m || at(0, -1) !== m || at(2, 0) !== m || at(-2, 0) !== m ? hex('e3b45a') : (((x + 2 * y) >> 3) + ((x - 2 * y) >> 3)) % 3 === 0 ? tone[3] : tone[2];
  if (m === M.Dirt) {
    const n = cloud(x, y * 2, 34, 9);
    if (hash(x >> 1, y, 5) > 0.996) return DIRT[1];
    return n > 0.62 ? DIRT[3] : DIRT[2];
  }
  if (m === M.Steps) return ((y % 5) + 5) % 5 === 0 ? STONE[M.Road][0] : ((y % 5) + 5) % 5 === 1 ? STONE[M.Road][4] : STONE[M.Road][2];
  if (m === M.Wood) return (((x + 2 * y) % 12) + 12) % 12 < 1 ? WOOD[0] : WOOD[hash(Math.floor((x + 2 * y) / 12), 1) > 0.5 ? 2 : 3];
  if (m === M.Green) return slab(x, y, STONE[M.Brick], 24, 48, 0.2);
  return m === M.Plaza || m === M.Medallion ? slab(x, y, STONE[M.Plaza], 32, 32, 0) : m === M.Road ? slab(x, y, STONE[M.Road], 24, 48, 0) : slab(x, y, STONE[M.Brick], 24, 48, 0.03);
}

function grass(x: number, y: number): Rgb {
  // Tufts: a three pixel "v" stamped on a jittered grid.
  const gx = Math.floor(x / 9), gy = Math.floor(y / 7);
  const r = hash(gx, gy, 11);
  const tx = x - gx * 9 - Math.floor(hash(gx, gy, 12) * 6), ty = y - gy * 7 - Math.floor(hash(gx, gy, 13) * 4);
  if (r > 0.7) {
    if ((ty === 0 && (tx === 0 || tx === 2)) || (ty === 1 && tx === 1)) return GRASS[r > 0.9 ? 4 : 3];
    if (ty === 2 && tx >= 0 && tx <= 2) return GRASS[1];
  } else if (r < 0.028 && tx >= 0 && tx < 3 && ty >= 0 && ty < 3 && (tx === 1 || ty === 1)) return tx === 1 && ty === 1 ? hex('f2c14e') : hex(r < 0.014 ? 'f7f1e1' : 'e98a9b');
  const n = cloud(x, y * 2, 30, 1);
  if (n > 0.66) return GRASS[3 - ((x + y) % 2 && n < 0.7 ? 1 : 0)];
  if (n < 0.3) return GRASS[1 + ((x + y) % 2 && n > 0.26 ? 1 : 0)];
  return GRASS[2];
}

/** Slabs along the two isometric axes, laid in running bond; `green` = share of slabs grown over. */
function slab(x: number, y: number, c: Rgb[], across: number, along: number, green: number): Rgb {
  const a = x + 2 * y, b = x - 2 * y;
  const row = Math.floor(a / across), ra = a - row * across;
  const shifted = b + (row % 2 ? along / 2 : 0);
  const col = Math.floor(shifted / along), rb = shifted - col * along;
  const r = hash(row, col, 31);
  if (ra < 2 || rb < 2) return green && hash(x >> 2, y >> 1, 32) > 0.6 ? GRASS[2] : c[0];
  if (r < green) return grass(x, y);
  if (ra < 4) return c[4];
  // Now and then a cracked or a carved slab, so that a wide floor is not empty.
  if (r > 0.965 && Math.abs(ra - across / 2 - Math.round((hash(x >> 2, y, 33) - 0.5) * 5)) < 1.2) return c[0];
  if (r > 0.93 && r <= 0.965 && (((ra === 6 || ra === across - 5) && rb > 7 && rb < along - 6) || ((rb === 8 || rb === along - 7) && ra > 5 && ra < across - 4))) return c[0];
  return c[r > 0.75 ? 3 : r > 0.3 ? 2 : 1];
}
