// Pure 2D flat top-down tile-grid ("魔塔" / Magic Tower) map & sprite renderer.
// Every grid cell (32x32 world px = 16x16 art px, scaled 2x to 32x32 CSS px)
// is strictly one flat square: zero 2.5D height, zero overlapping roofs, and
// 1:1 field of view with the original PC client (40x22.5 squares on 1280x720).
// Walkability comes directly from the server's nav grid (`SceneMapGridView`).

import { FLOORS, ObjectKind, objectMeta, objectShape, tileColor, type ObjectMeta } from '../art';
import type { SceneMapGridView, SceneMapResourceView } from '../generated/facade/xlqy_web_facade.js';
import { packagePath, tilePath } from '../world/paths';
import { filled } from './pieces';
import { footOf, sizeOf, stamp } from './sprites';
import { cloud, hash, hex, ramp, settle, shades, type Rgb } from './tones';

/** One square tile on the flat 2D grid (32x32 world px = 16x16 art px). */
export const TILE_WORLD = 32;
export const TILE_PX = 16;
export const GRID_WORLD_PER_PX = TILE_WORLD / TILE_PX;
/** Tiles per cached terrain chunk (16x16 tiles = 256x256 art px). */
export const CHUNK_TILES = 16;

export const enum Tile {
  // Walkable flat floor tiles
  Grass,
  Road,
  Plaza,
  Medallion,
  Bridge,
  GateFloor,
  Steps,
  Carpet,
  Dirt,
  Crop,
  Snow,
  // Solid 1-tile obstacle blocks (strictly flat inside 16x16)
  Water,
  CityWall,
  Wall,
  House,
  HouseDoor,
  Rail,
  Tree,
  PeachTree,
  Flowerbed,
  Prop,
  Rock,
}

const GRASS = ramp('467336 568a40 659c4a 7bb357 9ecf6a');
const ROAD = ramp('8c7d68 a99982 bfb096 cec0a7 ddd1b9');
const PLAZA = ramp('9c8b72 b8a68a cebc9e ddccb0 eae0c8');
const BRIDGE = ramp('4f3421 7c5536 a6784c c29460 dbb47f');
const GATE_FLOOR = ramp('8f6f42 b8955e d2b278 e3c891 f2deae');
const WATER = ramp('215370 2d6d8f 3b84a6 62b0c2 b8e6dc');
const CITY_WALL = ramp('2d2827 59524d 79716a 948c84 b4aca3');
const COURTYARD_WALL = ramp('332d2b 6c645c c9bfa9 ded5c3 eee6d6');
const ROOF = ramp('252933 3c4354 50596e 67728a 8692ad');
const TREE_GREEN = ramp('213c21 315e2c 49853b 67a84a 91cf60');
const TREE_PEACH = ramp('472533 8e465c c96f88 e898ad f9c5d3');
const STONE_RAIL = ramp('3e3632 827468 b2a495 d0c3b2 ebe0d0');
const CARPET = ramp('541b1f 852b30 a8383d c4494e e5ba5c');
const SNOW = ramp('8b9eb0 b6c6d4 d6e2eb ebf2f7 faffff');

interface PlateRef {
  x0: number; y0: number; x1: number; y1: number;
  kind: 'water' | 'road' | 'plaza' | 'medallion' | 'steps' | 'carpet' | 'dirt' | 'crop' | 'grass' | 'plank';
  shape: Uint8Array | null;
}

interface ObjRef {
  x0: number; y0: number; x1: number; y1: number;
  cat: 'portal' | 'bridge' | 'gate' | 'citywall' | 'rail' | 'house' | 'wall' | 'tree' | 'peach' | 'flowerbed' | 'prop' | 'rock';
  shape: Uint8Array | null;
}

export interface PortalSpot {
  gx: number;
  gy: number;
}

function classifyObject(path: string, meta: ObjectMeta): ObjRef['cat'] | null {
  if (meta.kind === ObjectKind.Portal) return 'portal';
  if (meta.kind === ObjectKind.Nothing || meta.kind === ObjectKind.Floor || meta.kind === ObjectKind.Alive) return null;
  if (/护城河加桥|\/桥\/|桥\d*_|石桥|木桥|吊桥/.test(path)) return 'bridge';
  if (/城门|南天门/.test(path)) return /江陵府\/城门\/0(0[459]|1[0-57-9]|2\d)/.test(path) ? 'citywall' : 'gate';
  if (/城墙/.test(path)) return 'citywall';
  if (/栏杆|围栏|栅栏|护栏/.test(path)) return 'rail';
  if (/花坛/.test(path)) return 'flowerbed';
  if (/桃树|桃花/.test(path)) return 'peach';
  if (/树|柳|松|柏|竹|林|灌木|草丛|花丛|荷花/.test(path)) return 'tree';
  if (/墙|围墙|墙壁/.test(path)) return 'wall';
  if (/牌坊|摊|灯|井|狮|车|箱|罐|旗|架|船|亭/.test(path)) return 'prop';
  if (/屋|房|店|楼|寺|庙|阁|铺|客栈|堂|建筑|民居|水寨|宅|殿|宫|院|塔/.test(path)) return 'house';
  if (/石|岩|山|崖|洞|冰|礁/.test(path)) return 'rock';
  if (meta.kind === ObjectKind.Piece) {
    const mat = ['rock', 'brick', 'plaster', 'wood', 'roof', 'earth', 'plant', 'ice', 'metal'][meta.look];
    if (mat === 'roof') return 'house';
    if (mat === 'brick' || mat === 'plaster') return 'wall';
    if (mat === 'plant') return 'tree';
    if (mat === 'wood' || mat === 'metal') return 'prop';
    return 'rock';
  }
  return 'prop';
}

function plateKindOf(path: string, meta: ObjectMeta): PlateRef['kind'] {
  const f = FLOORS[meta.look] ?? 'natural';
  if (f === 'water' || /护城河|城里河|水池/.test(path)) return 'water';
  if (f === 'plank') return 'plank';
  if (f === 'steps') return 'steps';
  if (f === 'carpet') return 'carpet';
  if (f === 'medallion') return 'medallion';
  if (f === 'plaza') return 'plaza';
  if (f === 'road' || f === 'green') return 'road';
  if (f === 'slab') return meta.color[1] > meta.color[0] + 6 && meta.color[1] > meta.color[2] + 10 ? 'grass' : 'road';
  if (f === 'crop') return 'crop';
  if (f === 'grass') return 'grass';
  return 'dirt';
}

function hitBox(r: { x0: number; y0: number; x1: number; y1: number; shape: Uint8Array | null }, wx: number, wy: number): boolean {
  if (wx < r.x0 || wx > r.x1 || wy < r.y0 || wy > r.y1) return false;
  if (!r.shape) return true;
  return filled(r.shape, (wx - r.x0) / (r.x1 - r.x0), (wy - r.y0) / (r.y1 - r.y0));
}

/** Flat 2D 魔塔 tile map cache built from `SceneMapResourceView` + `SceneMapGridView`. */
export class TowerMap {
  private map: SceneMapResourceView | null = null;
  private grid: SceneMapGridView | null = null;
  private dry = false;
  private snowMap = false;
  private earthTone: Rgb[] = ramp('68513c 82664c 9c7d5e b59573 cfb08e');
  private rockTone: Rgb[] = ramp('343033 565054 746d72 91898f b3acb2');
  private tileKinds: ('water' | 'grass' | 'snow' | 'earth')[] = [];
  private plates: PlateRef[] = [];
  private objects: ObjRef[] = [];
  portals: PortalSpot[] = [];
  private chunks = new Map<string, HTMLCanvasElement>();

  use(map: SceneMapResourceView, grid: SceneMapGridView | null): void {
    if (this.map === map && this.grid === grid) return;
    this.map = map;
    this.grid = grid;
    this.chunks.clear();
    this.plates = [];
    this.objects = [];
    this.portals = [];

    const measured = map.tile_names.map((name) => tileColor(tilePath(map.tile_base, name))?.color ?? ([72, 92, 62] as const));
    const calm = settle(Array.from(map.tile_indices, (i) => measured[i - 1]).filter(Boolean), 75);
    this.dry = /洞[^庭]|洞$|底|秘道|墓|塔|室内|殿/.test(map.tile_base.replace(/\/$/, ''))
      || (/洞庭湖/.test(map.tile_base) && map.map !== '洞庭湖');
    const baseSample = calm(measured[(map.tile_indices.find((i) => i > 0) ?? 1) - 1] ?? [80, 95, 65]);
    this.snowMap = Math.min(...baseSample) > 155;
    this.earthTone = this.dry
      ? shades([Math.max(48, Math.min(130, baseSample[0])), Math.max(48, Math.min(130, baseSample[1])), Math.max(52, Math.min(138, baseSample[2]))])
      : shades([Math.max(76, Math.min(165, baseSample[0])), Math.max(66, Math.min(155, baseSample[1])), Math.max(54, Math.min(140, baseSample[2]))]);
    this.rockTone = this.snowMap
      ? ramp('54687d 7790a8 9ab4cc bfd4e6 e3f0fa')
      : this.dry
        ? ramp('222029 3d3948 565164 726c82 948ea6')
        : ramp('332d2b 574e47 756a60 94877b b5a798');

    this.tileKinds = measured.map((c) => {
      const light = Math.max(...c), spread = light - Math.min(...c);
      if (Math.min(...c) > 155) return 'snow';
      if (!this.dry && c[2] > c[0] + 12 && c[2] >= c[1] - 4 && spread > 24) return 'water';
      if (!this.dry && c[1] > c[0] + 8 && c[1] > c[2] + 12 && light > 60) return 'grass';
      return 'earth';
    });

    const all = [...map.ground_objects, ...map.scene_objects];
    for (const o of all) {
      const path = packagePath(o.sprite);
      const meta = objectMeta(path);
      if (!meta || meta.kind === ObjectKind.Nothing) continue;
      const sx = (o.x2 - o.x1) / meta.w, sy = (o.y2 - o.y1) / meta.h;
      const x0 = o.x1 + meta.x0 * sx, x1 = o.x1 + (meta.x1 + 1) * sx;
      const y0 = o.y1 + meta.y0 * sy, y1 = o.y1 + (meta.y1 + 1) * sy;
      const shape = objectShape(path) ?? null;

      if (meta.kind === ObjectKind.Portal) {
        const cx = (o.x1 + o.x2) / 2, cy = (o.y1 + o.y2) / 2;
        this.portals.push({ gx: Math.floor(cx / TILE_WORLD), gy: Math.floor(cy / TILE_WORLD) });
        continue;
      }
      if (meta.kind === ObjectKind.Floor || /护城河加桥/.test(path)) {
        const full = /砖地\/00[12]\//.test(path) && meta.w === 512;
        this.plates.push({
          x0, y0, x1, y1,
          kind: /护城河加桥/.test(path) ? 'water' : plateKindOf(path, meta),
          shape: full ? null : shape,
        });
      }
      if (meta.kind !== ObjectKind.Floor) {
        const cat = classifyObject(path, meta);
        if (cat) this.objects.push({ x0, y0, x1, y1, cat, shape });
      }
    }
  }

  private isBlocked(gx: number, gy: number): boolean {
    const g = this.grid;
    if (!g || g.cols <= 0 || g.rows <= 0) return false;
    const cw = g.cell_width > 0 ? g.cell_width : 64;
    const ch = g.cell_height > 0 ? g.cell_height : 32;
    const col = Math.floor(((gx + 0.5) * TILE_WORLD) / cw);
    const row = Math.floor(((gy + 0.5) * TILE_WORLD) / ch);
    if (col < 0 || row < 0 || col >= g.cols || row >= g.rows) return true;
    const idx = row * g.cols + col;
    return ((g.blocked_bits[idx >> 3] >> (idx & 7)) & 1) === 1;
  }

  private baseKind(wx: number, wy: number): 'water' | 'grass' | 'snow' | 'earth' {
    const m = this.map!;
    const col = Math.max(0, Math.min(m.tile_cols - 1, Math.floor((wx / m.world_w) * m.tile_cols)));
    const row = Math.max(0, Math.min(m.tile_rows - 1, Math.floor((wy / m.world_h) * m.tile_rows)));
    return this.tileKinds[m.tile_indices[row * m.tile_cols + col] - 1] ?? (this.dry ? 'earth' : 'grass');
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
    canvas.width = CHUNK_TILES * TILE_PX;
    canvas.height = CHUNK_TILES * TILE_PX;
    this.paintChunk(canvas.getContext('2d')!, cx * CHUNK_TILES, cy * CHUNK_TILES);
    this.chunks.set(key, canvas);
    if (this.chunks.size > 90) this.chunks.delete(this.chunks.keys().next().value!);
    return canvas;
  }

  private paintChunk(ctx: CanvasRenderingContext2D, ox: number, oy: number): void {
    const N = CHUNK_TILES + 2;
    const wx0 = (ox - 1) * TILE_WORLD, wy0 = (oy - 1) * TILE_WORLD;
    const wx1 = (ox + CHUNK_TILES + 1) * TILE_WORLD, wy1 = (oy + CHUNK_TILES + 1) * TILE_WORLD;
    const nearPlates = this.plates.filter((p) => p.x1 >= wx0 && p.x0 <= wx1 && p.y1 >= wy0 && p.y0 <= wy1);
    const nearObjs = this.objects.filter((o) => o.x1 >= wx0 && o.x0 <= wx1 && o.y1 >= wy0 && o.y0 <= wy1);

    const grid = new Uint8Array(N * N);
    const blockedArr = new Uint8Array(N * N);

    for (let ty = 0; ty < N; ty++) {
      const gy = oy - 1 + ty;
      const wy = (gy + 0.5) * TILE_WORLD;
      for (let tx = 0; tx < N; tx++) {
        const gx = ox - 1 + tx;
        const wx = (gx + 0.5) * TILE_WORLD;
        const idx = ty * N + tx;
        const blocked = this.isBlocked(gx, gy);
        blockedArr[idx] = blocked ? 1 : 0;

        let plate: PlateRef['kind'] | null = null;
        for (let i = nearPlates.length - 1; i >= 0; i--) {
          if (hitBox(nearPlates[i], wx, wy)) { plate = nearPlates[i].kind; break; }
        }
        const base = this.baseKind(wx, wy);
        const isWater = plate === 'water' || (plate === null && base === 'water');

        if (!blocked) {
          let isBridge = plate === 'plank' || isWater;
          let isGate = false;
          for (let i = nearObjs.length - 1; i >= 0; i--) {
            const o = nearObjs[i];
            if (o.cat === 'bridge' && hitBox(o, wx, wy)) { isBridge = true; break; }
            if (o.cat === 'gate' && wx >= o.x0 && wx <= o.x1 && wy >= o.y0 + (o.y1 - o.y0) * 0.35 && wy <= o.y1) isGate = true;
          }
          if (isBridge) grid[idx] = Tile.Bridge;
          else if (isGate) grid[idx] = Tile.GateFloor;
          else if (plate === 'steps') grid[idx] = Tile.Steps;
          else if (plate === 'carpet') grid[idx] = Tile.Carpet;
          else if (plate === 'medallion') grid[idx] = Tile.Medallion;
          else if (plate === 'plaza') grid[idx] = Tile.Plaza;
          else if (plate === 'road') grid[idx] = Tile.Road;
          else if (plate === 'crop') grid[idx] = Tile.Crop;
          else if (plate === 'grass') grid[idx] = Tile.Grass;
          else if (plate === 'dirt') grid[idx] = Tile.Dirt;
          else grid[idx] = base === 'snow' ? Tile.Snow : base === 'grass' ? Tile.Grass : Tile.Dirt;
        } else {
          let bestCat: ObjRef['cat'] | null = null;
          let bestPri = -1;
          const pri = (c: ObjRef['cat'], lower: boolean) => {
            const baseP = c === 'rail' ? 8 : c === 'flowerbed' ? 7 : c === 'citywall' || c === 'gate' ? 6 : c === 'house' ? 5 : c === 'wall' ? 4 : c === 'tree' || c === 'peach' ? 3 : c === 'prop' ? 2 : 1;
            return baseP + (lower ? 10 : 0);
          };
          for (let i = 0; i < nearObjs.length; i++) {
            const o = nearObjs[i];
            if (o.cat === 'bridge' || o.cat === 'portal') continue;
            if (!hitBox(o, wx, wy)) continue;
            const lower = wy >= o.y0 + (o.y1 - o.y0) * 0.32;
            const p = pri(o.cat, lower);
            if (p > bestPri) { bestPri = p; bestCat = o.cat; }
          }
          if (bestCat === 'rail') grid[idx] = Tile.Rail;
          else if (bestCat === 'flowerbed') grid[idx] = Tile.Flowerbed;
          else if (isWater && bestCat !== 'citywall' && bestCat !== 'gate') grid[idx] = Tile.Water;
          else if (bestCat === 'citywall' || bestCat === 'gate') grid[idx] = Tile.CityWall;
          else if (bestCat === 'house') grid[idx] = Tile.House;
          else if (bestCat === 'wall') grid[idx] = Tile.Wall;
          else if (bestCat === 'peach') grid[idx] = Tile.PeachTree;
          else if (bestCat === 'tree') grid[idx] = Tile.Tree;
          else if (bestCat === 'prop') grid[idx] = Tile.Prop;
          else if (isWater) grid[idx] = Tile.Water;
          else grid[idx] = Tile.Rock;
        }
      }
    }

    for (let ty = 1; ty < N - 1; ty++) for (let tx = 1; tx < N - 1; tx++) {
      const idx = ty * N + tx;
      if (grid[idx] === Tile.House && !blockedArr[(ty + 1) * N + tx]) grid[idx] = Tile.HouseDoor;
    }

    const W = CHUNK_TILES * TILE_PX;
    const image = ctx.createImageData(W, W);
    for (let ty = 0; ty < CHUNK_TILES; ty++) {
      const gy = oy + ty;
      for (let tx = 0; tx < CHUNK_TILES; tx++) {
        const gx = ox + tx;
        const gIdx = (ty + 1) * N + (tx + 1);
        const t = grid[gIdx] as Tile;
        const nN = grid[ty * N + tx + 1] as Tile;
        const nS = grid[(ty + 2) * N + tx + 1] as Tile;
        const nW = grid[(ty + 1) * N + tx] as Tile;
        const nE = grid[(ty + 1) * N + tx + 2] as Tile;
        drawTile(image.data, W, tx * TILE_PX, ty * TILE_PX, gx, gy, t, nN, nS, nW, nE, this.earthTone, this.rockTone, this.dry);
      }
    }
    ctx.putImageData(image, 0, 0);
  }
}

function setPx(data: Uint8ClampedArray, stride: number, x: number, y: number, c: Rgb): void {
  const at = (y * stride + x) * 4;
  data[at] = c[0]; data[at + 1] = c[1]; data[at + 2] = c[2]; data[at + 3] = 255;
}

/** Paint one crisp 16x16 flat 魔塔 pixel tile. */
function drawTile(
  data: Uint8ClampedArray,
  stride: number,
  px0: number,
  py0: number,
  gx: number,
  gy: number,
  t: Tile,
  nN: Tile,
  nS: Tile,
  nW: Tile,
  nE: Tile,
  earth: Rgb[],
  rock: Rgb[],
  dry: boolean,
): void {
  const rTile = hash(gx, gy, 17);
  for (let ly = 0; ly < TILE_PX; ly++) {
    const py = py0 + ly;
    for (let lx = 0; lx < TILE_PX; lx++) {
      const px = px0 + lx;
      const border = lx === 0 || ly === 0 || lx === TILE_PX - 1 || ly === TILE_PX - 1;
      const botRight = lx === TILE_PX - 1 || ly === TILE_PX - 1;
      let c: Rgb;

      switch (t) {
        case Tile.Grass: {
          const n = cloud(gx * TILE_PX + lx, gy * TILE_PX + ly, 14, 1);
          c = botRight ? GRASS[1] : n > 0.62 ? GRASS[3] : n < 0.34 ? GRASS[1] : GRASS[2];
          const tx = 3 + Math.floor(rTile * 7), ty = 4 + Math.floor(hash(gx, gy, 18) * 6);
          if ((ly === ty && (lx === tx || lx === tx + 2)) || (ly === ty + 1 && lx === tx + 1)) c = GRASS[4];
          if (rTile < 0.08 && lx >= tx && lx <= tx + 2 && ly >= ty && ly <= ty + 2 && (lx === tx + 1 || ly === ty + 1)) {
            c = lx === tx + 1 && ly === ty + 1 ? hex('f2c14e') : hex(rTile < 0.04 ? 'f7f1e1' : 'eb8ea0');
          }
          break;
        }
        case Tile.Road: {
          if (lx === 0 || ly === 0) c = ROAD[4];
          else if (botRight || ly === 8 || (lx === 8 && ly < 8) || (lx === 4 && ly >= 8) || (lx === 12 && ly >= 8)) c = ROAD[1];
          else c = hash(gx * 2 + (lx > 8 ? 1 : 0), gy * 2 + (ly > 8 ? 1 : 0), 31) > 0.55 ? ROAD[3] : ROAD[2];
          break;
        }
        case Tile.Plaza: {
          if (lx === 0 || ly === 0) c = PLAZA[4];
          else if (botRight) c = PLAZA[1];
          else if (lx === 2 || ly === 2 || lx === TILE_PX - 3 || ly === TILE_PX - 3) c = PLAZA[2];
          else c = rTile > 0.5 ? PLAZA[3] : PLAZA[2];
          break;
        }
        case Tile.Medallion: {
          const d = Math.abs(lx - 7.5) + Math.abs(ly - 7.5);
          if (border) c = PLAZA[1];
          else if (d < 2.5) c = hex('e3b45a');
          else if (d < 4.5) c = hex('c98a6b');
          else if (d < 6.5) c = hex('6f9a86');
          else c = PLAZA[3];
          break;
        }
        case Tile.GateFloor: {
          if (border) c = GATE_FLOOR[0];
          else if (lx === 2 || ly === 2 || lx === TILE_PX - 3 || ly === TILE_PX - 3) c = GATE_FLOOR[4];
          else if (lx === 8 || ly === 8) c = GATE_FLOOR[1];
          else c = GATE_FLOOR[3];
          break;
        }
        case Tile.Steps: {
          const s = ly % 4;
          c = border ? ROAD[0] : s === 0 ? ROAD[0] : s === 1 ? ROAD[4] : ROAD[2];
          break;
        }
        case Tile.Carpet: {
          const edge = (ly < 2 && nN !== Tile.Carpet) || (ly >= TILE_PX - 2 && nS !== Tile.Carpet)
            || (lx < 2 && nW !== Tile.Carpet) || (lx >= TILE_PX - 2 && nE !== Tile.Carpet);
          c = edge ? CARPET[4] : ((lx + ly) % 4 === 0) ? CARPET[3] : CARPET[2];
          break;
        }
        case Tile.Dirt: {
          const n = cloud(gx * TILE_PX + lx, gy * TILE_PX + ly, 16, 9);
          c = botRight ? earth[1] : n > 0.64 ? earth[3] : n < 0.3 ? earth[1] : earth[2];
          if (hash(gx * 4 + (lx >> 2), gy * 4 + (ly >> 2), 81) > 0.93 && (lx & 3) < 2 && (ly & 3) < 2) c = earth[4];
          break;
        }
        case Tile.Crop: {
          const row = ly % 4;
          c = border ? earth[0] : row === 0 ? earth[1] : row === 2 && ((lx + gx * 3) % 4 === 1) ? GRASS[3] : earth[2];
          break;
        }
        case Tile.Snow: {
          c = botRight ? SNOW[1] : ((lx + ly) % 5 === 0 && rTile > 0.5) ? SNOW[4] : SNOW[2];
          break;
        }
        case Tile.Bridge: {
          // Flat wooden bridge planks; stone side rails ONLY along edges touching water!
          const railN = nN === Tile.Water && ly < 2;
          const railS = nS === Tile.Water && ly >= TILE_PX - 2;
          const railW = nW === Tile.Water && lx < 2;
          const railE = nE === Tile.Water && lx >= TILE_PX - 2;
          if (railN || railS || railW || railE) {
            const outer = (railN && ly === 0) || (railS && ly === TILE_PX - 1) || (railW && lx === 0) || (railE && lx === TILE_PX - 1);
            c = outer ? BRIDGE[0] : ((lx + ly) % 4 === 0 ? STONE_RAIL[4] : STONE_RAIL[3]);
          } else {
            const p = ly % 4;
            const seam = (lx === 0 && (Math.floor(ly / 4) & 1) === 0) || (lx === 8 && (Math.floor(ly / 4) & 1) === 1);
            if (p === 0 || seam) c = BRIDGE[0];
            else if (p === 1) c = BRIDGE[4];
            else c = ((Math.floor(ly / 4) + gx + gy) & 1) ? BRIDGE[3] : BRIDGE[2];
          }
          break;
        }
        case Tile.Water: {
          const bankN = nN !== Tile.Water && ly < 2;
          const bankS = nS !== Tile.Water && ly >= TILE_PX - 2;
          const bankW = nW !== Tile.Water && lx < 2;
          const bankE = nE !== Tile.Water && lx >= TILE_PX - 2;
          if (bankN || bankS || bankW || bankE) {
            c = (ly === 0 && bankN) || (lx === 0 && bankW) ? STONE_RAIL[0] : STONE_RAIL[2];
          } else {
            const wave = ((ly === 4 || ly === 11) && ((lx + gx * 3 + (ly === 11 ? 6 : 0)) % 8 < 3));
            c = wave ? WATER[3] : cloud(gx * TILE_PX + lx, gy * TILE_PX + ly, 16, 7) > 0.54 ? WATER[2] : WATER[1];
          }
          break;
        }
        case Tile.CityWall: {
          // Iconic 魔塔 16x16 stone castle brick block.
          if (border) { c = CITY_WALL[0]; break; }
          const row = Math.floor(ly / 5), ry = ly - row * 5;
          const sx = (lx + (row & 1 ? 4 : 0)) % 8;
          if (ry === 0 || sx === 0) c = CITY_WALL[1];
          else if (ry === 1 || sx === 1) c = CITY_WALL[4];
          else c = ((row + Math.floor((lx + (row & 1 ? 4 : 0)) / 8) + gx + gy) & 1) ? CITY_WALL[3] : CITY_WALL[2];
          break;
        }
        case Tile.Wall: {
          if (dry) {
            if (border) { c = rock[0]; break; }
            const row = Math.floor(ly / 5), ry = ly - row * 5;
            const sx = (lx + (row & 1 ? 4 : 0)) % 8;
            c = ry === 0 || sx === 0 ? rock[0] : ry === 1 ? rock[4] : rock[2];
          } else {
            if (border) c = COURTYARD_WALL[0];
            else if (ly < 4) c = ly === 3 ? ROOF[0] : lx % 3 === 0 ? ROOF[1] : ly === 1 ? ROOF[4] : ROOF[2];
            else if (ly >= 13) c = COURTYARD_WALL[1];
            else c = ly === 4 ? COURTYARD_WALL[2] : COURTYARD_WALL[4];
          }
          break;
        }
        case Tile.House:
        case Tile.HouseDoor: {
          if (border) { c = ROOF[0]; break; }
          if (t === Tile.HouseDoor && ly >= 10) {
            const win = (lx >= 3 && lx <= 6) || (lx >= 9 && lx <= 12);
            if (ly === 10) c = hex('4a291a');
            else if (win && ly >= 12 && ly <= 14) c = (lx === 4 || lx === 10) ? hex('5c3420') : hex('f2c86b');
            else c = hex('8c432b');
            break;
          }
          if (ly === 1 || ly === 7) c = ROOF[4];
          else if (ly === 8) c = ROOF[0];
          else if (lx % 3 === 0) c = ROOF[1];
          else c = lx % 3 === 1 ? ROOF[3] : ROOF[2];
          break;
        }
        case Tile.Rail: {
          const bg = botRight ? ROAD[1] : ROAD[2];
          if (ly >= 5 && ly <= 11) {
            const post = lx < 3 || lx >= 13 || (lx >= 7 && lx <= 8);
            if (ly === 5 || ly === 11 || lx === 0 || lx === TILE_PX - 1) c = STONE_RAIL[0];
            else if (ly === 6) c = STONE_RAIL[4];
            else if (post) c = STONE_RAIL[3];
            else if (ly === 10) c = STONE_RAIL[2];
            else c = (lx % 2 === 1) ? STONE_RAIL[3] : bg;
          } else {
            c = bg;
          }
          break;
        }
        case Tile.Flowerbed: {
          const bg = botRight ? ROAD[1] : ROAD[2];
          if (lx >= 2 && lx <= 13 && ly >= 2 && ly <= 13) {
            if (lx === 2 || lx === 13 || ly === 2 || ly === 13) c = STONE_RAIL[0];
            else if (lx === 3 || lx === 12 || ly === 3 || ly === 12) c = STONE_RAIL[3];
            else if ((lx === 6 && ly === 6) || (lx === 10 && ly === 9)) c = hex('f07488');
            else if ((lx === 9 && ly === 6) || (lx === 6 && ly === 9)) c = hex('f2d062');
            else c = TREE_GREEN[3];
          } else {
            c = bg;
          }
          break;
        }
        case Tile.Tree:
        case Tile.PeachTree: {
          const pal = t === Tile.PeachTree ? TREE_PEACH : TREE_GREEN;
          const bg = dry ? earth[2] : GRASS[2];
          const dx = lx - 7.5, dy = ly - 7.5;
          const r = Math.hypot(dx, dy);
          if (r > 6.8) c = botRight ? (dry ? earth[1] : GRASS[1]) : bg;
          else if (r > 5.8) c = pal[0];
          else if (dx + dy < -3.0) c = pal[4];
          else if (dx + dy > 3.2) c = pal[1];
          else c = ((lx * 3 + ly * 5 + gx + gy) % 6 === 0) ? pal[3] : pal[2];
          break;
        }
        case Tile.Prop: {
          const bg = botRight ? ROAD[1] : ROAD[2];
          if (lx >= 2 && lx <= 13 && ly >= 2 && ly <= 13) {
            const pEdge = lx === 2 || lx === 13 || ly === 2 || ly === 13;
            const inner = lx >= 4 && lx <= 11 && ly >= 4 && ly <= 11;
            if (pEdge) c = hex('3b2318');
            else if (!inner) c = (lx === 3 || ly === 3) ? STONE_RAIL[4] : STONE_RAIL[2];
            else if (lx === 4 || lx === 11 || ly === 4 || ly === 11) c = hex('e6b95c');
            else c = ly <= 7 ? hex('c94b3c') : hex('9c352a');
          } else {
            c = bg;
          }
          break;
        }
        default: {
          if (border) { c = rock[0]; break; }
          if (lx === 1 || ly === 1) c = rock[4];
          else if (lx === TILE_PX - 2 || ly === TILE_PX - 2) c = rock[1];
          else if (ly === 8 || (lx === 8 && ly < 8) || (lx === 4 && ly >= 8) || (lx === 12 && ly >= 8)) c = rock[1];
          else if (ly === 9 || (lx === 9 && ly < 8)) c = rock[3];
          else c = hash(gx * 2 + (lx > 8 ? 1 : 0), gy * 2 + (ly > 8 ? 1 : 0), 71) > 0.55 ? rock[3] : rock[2];
          break;
        }
      }
      setPx(data, stride, px, py, c);
    }
  }
}

/** Cache of crisp <=56x56 魔塔-style outlined actor portraits from the atlas. */
const iconCache = new Map<string, HTMLCanvasElement>();
const ICON_BOX = 56;

/** Sample an atlas sprite into a razor-sharp <=56x56 魔塔 pixel portrait with 1px dark outline. */
export function actorTileIcon(name: string, flip: boolean): HTMLCanvasElement | null {
  const key = `${name}|${flip ? 1 : 0}`;
  const hit = iconCache.get(key);
  if (hit) return hit;

  const [sw, sh] = sizeOf(name);
  if (sw <= 0 || sh <= 0) return null;
  const src = document.createElement('canvas');
  src.width = sw;
  src.height = sh;
  const sctx = src.getContext('2d', { willReadFrequently: true })!;
  stamp(sctx, name, footOf(name), sh, { flip });
  const sd = sctx.getImageData(0, 0, sw, sh).data;

  const inner = ICON_BOX - 2;
  const scale = Math.min(inner / sw, inner / sh, 1);
  const dw = Math.max(10, Math.round(sw * scale));
  const dh = Math.max(10, Math.round(sh * scale));

  const out = document.createElement('canvas');
  out.width = dw + 2;
  out.height = dh + 2;
  const octx = out.getContext('2d')!;
  const img = octx.createImageData(dw + 2, dh + 2);
  const solid = new Uint8Array((dw + 2) * (dh + 2));

  for (let y = 0; y < dh; y++) {
    const sy0 = Math.floor((y * sh) / dh);
    const sy1 = Math.max(sy0 + 1, Math.floor(((y + 1) * sh) / dh));
    for (let x = 0; x < dw; x++) {
      const sx0 = Math.floor((x * sw) / dw);
      const sx1 = Math.max(sx0 + 1, Math.floor(((x + 1) * sw) / dw));
      let r = 0, g = 0, b = 0, count = 0, total = 0;
      for (let sy = sy0; sy < sy1; sy++) {
        for (let sx = sx0; sx < sx1; sx++) {
          total++;
          const i = (sy * sw + sx) * 4;
          if (sd[i + 3] > 120) {
            r += sd[i]; g += sd[i + 1]; b += sd[i + 2];
            count++;
          }
        }
      }
      if (count > 0 && count >= total * 0.28) {
        const ox = x + 1, oy = y + 1;
        const oi = (oy * (dw + 2) + ox) * 4;
        img.data[oi] = Math.round(r / count);
        img.data[oi + 1] = Math.round(g / count);
        img.data[oi + 2] = Math.round(b / count);
        img.data[oi + 3] = 255;
        solid[oy * (dw + 2) + ox] = 1;
      }
    }
  }
  const ow = dw + 2, oh = dh + 2;
  for (let y = 0; y < oh; y++) for (let x = 0; x < ow; x++) {
    const idx = y * ow + x;
    if (solid[idx]) continue;
    const touches = (x > 0 && solid[idx - 1]) || (x + 1 < ow && solid[idx + 1])
      || (y > 0 && solid[idx - ow]) || (y + 1 < oh && solid[idx + ow]);
    if (touches) {
      const oi = idx * 4;
      img.data[oi] = 32; img.data[oi + 1] = 22; img.data[oi + 2] = 30; img.data[oi + 3] = 240;
    }
  }
  octx.putImageData(img, 0, 0);
  iconCache.set(key, out);
  return out;
}

/** Composite rider + mount (cloud / crane / flying sword) into one crisp <=60x60 魔塔 square icon. */
export function mountedTileIcon(riderName: string, mountName: string, flip: boolean): HTMLCanvasElement | null {
  const key = `mounted|${riderName}|${mountName}|${flip ? 1 : 0}`;
  const hit = iconCache.get(key);
  if (hit) return hit;

  const [rw, rh] = sizeOf(riderName);
  const [mw, mh] = sizeOf(mountName);
  if (rw <= 0 || rh <= 0 || mw <= 0 || mh <= 0) return actorTileIcon(riderName, flip);

  // Compose rider standing on top of the mount at native sprite scale first.
  const lift = Math.max(8, Math.round(mh * 0.48));
  const cw = Math.max(rw, mw) + 4;
  const ch = rh + lift + 4;
  const src = document.createElement('canvas');
  src.width = cw;
  src.height = ch;
  const sctx = src.getContext('2d', { willReadFrequently: true })!;
  const cx = Math.round(cw / 2);
  stamp(sctx, mountName, cx, ch - 2, { flip });
  stamp(sctx, riderName, cx, ch - 2 - lift, { flip });
  const sd = sctx.getImageData(0, 0, cw, ch).data;

  // Trim empty border around the composite.
  let minX = cw, maxX = -1, minY = ch, maxY = -1;
  for (let y = 0; y < ch; y++) for (let x = 0; x < cw; x++) {
    if (sd[(y * cw + x) * 4 + 3] > 120) {
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
    }
  }
  if (maxX < minX) return actorTileIcon(riderName, flip);
  const tw = maxX - minX + 1, th = maxY - minY + 1;

  // Preserve full crisp detail up to <=60x60 + 1px dark outline for the zoomed-in 魔塔 square!
  const inner = 60;
  const scale = Math.min(inner / tw, inner / th, 1);
  const dw = Math.max(20, Math.round(tw * scale));
  const dh = Math.max(20, Math.round(th * scale));

  const out = document.createElement('canvas');
  out.width = dw + 2;
  out.height = dh + 2;
  const octx = out.getContext('2d')!;
  const img = octx.createImageData(dw + 2, dh + 2);
  const solid = new Uint8Array((dw + 2) * (dh + 2));

  for (let y = 0; y < dh; y++) {
    const sy0 = minY + Math.floor((y * th) / dh);
    const sy1 = Math.max(sy0 + 1, minY + Math.floor(((y + 1) * th) / dh));
    for (let x = 0; x < dw; x++) {
      const sx0 = minX + Math.floor((x * tw) / dw);
      const sx1 = Math.max(sx0 + 1, minX + Math.floor(((x + 1) * tw) / dw));
      let r = 0, g = 0, b = 0, count = 0, total = 0;
      for (let sy = sy0; sy < sy1; sy++) {
        for (let sx = sx0; sx < sx1; sx++) {
          total++;
          const i = (sy * cw + sx) * 4;
          if (sd[i + 3] > 120) {
            r += sd[i]; g += sd[i + 1]; b += sd[i + 2];
            count++;
          }
        }
      }
      if (count > 0 && count >= total * 0.22) {
        const ox = x + 1, oy = y + 1;
        const oi = (oy * (dw + 2) + ox) * 4;
        img.data[oi] = Math.round(r / count);
        img.data[oi + 1] = Math.round(g / count);
        img.data[oi + 2] = Math.round(b / count);
        img.data[oi + 3] = 255;
        solid[oy * (dw + 2) + ox] = 1;
      }
    }
  }
  const ow = dw + 2, oh = dh + 2;
  for (let y = 0; y < oh; y++) for (let x = 0; x < ow; x++) {
    const idx = y * ow + x;
    if (solid[idx]) continue;
    const touches = (x > 0 && solid[idx - 1]) || (x + 1 < ow && solid[idx + 1])
      || (y > 0 && solid[idx - ow]) || (y + 1 < oh && solid[idx + ow]);
    if (touches) {
      const oi = idx * 4;
      img.data[oi] = 26; img.data[oi + 1] = 18; img.data[oi + 2] = 32; img.data[oi + 3] = 245;
    }
  }
  octx.putImageData(img, 0, 0);
  iconCache.set(key, out);
  return out;
}

/** Crisp 24x24 pixel-art 魔塔 icons for gathering resources (灵石/矿藏/药草/泉水/原木/宝箱). */
export function resourceTileIcon(
  kind: 'stone' | 'ore' | 'herb' | 'spring' | 'wood' | 'chest',
  name: string,
): HTMLCanvasElement {
  const variant = kind === 'stone'
    ? (/火|七级/.test(name) ? 'ruby' : /金|三级|四级/.test(name) ? 'gold' : /木|初级|一级/.test(name) ? 'jade' : /土|五级/.test(name) ? 'amber' : /六级|五行/.test(name) ? 'violet' : 'cyan')
    : kind === 'ore'
      ? (/五|六|七|五行/.test(name) ? 'rich' : 'gold')
      : 'base';
  const key = `res|${kind}|${variant}`;
  const hit = iconCache.get(key);
  if (hit) return hit;

  const S = 24;
  const out = document.createElement('canvas');
  out.width = S;
  out.height = S;
  const ctx = out.getContext('2d')!;
  const img = ctx.createImageData(S, S);
  const solid = new Uint8Array(S * S);

  const paint = (x: number, y: number, c: Rgb) => {
    if (x < 1 || y < 1 || x >= S - 1 || y >= S - 1) return;
    const idx = y * S + x;
    const oi = idx * 4;
    img.data[oi] = c[0];
    img.data[oi + 1] = c[1];
    img.data[oi + 2] = c[2];
    img.data[oi + 3] = 255;
    solid[idx] = 1;
  };
  const rect = (x0: number, y0: number, w: number, h: number, c: Rgb) => {
    for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) paint(x, y, c);
  };

  if (kind === 'stone') {
    // Glowing crystalline 灵石 cluster emerging from a stone pedestal!
    const palMap: Record<string, Rgb[]> = {
      cyan: ramp('1c5e78 2d92b5 4fd4f0 9cf0ff e8fcff'),
      jade: ramp('1d5e3b 2f965d 59d98c a4f5c2 e6fff0'),
      gold: ramp('754b14 b57c22 f0be48 ffe48a fff9d9'),
      amber: ramp('6b3f1c a3632c d9944c f2c27e ffebd0'),
      ruby: ramp('6e1d26 b3323b eb5e55 ffa396 ffe3de'),
      violet: ramp('4a246e 7c42b3 b574f0 deb3ff f8ebff'),
    };
    const p = palMap[variant] ?? palMap.cyan;
    const baseRock = ramp('333540 4e5261 6b7082 8b91a6');
    // Rock base
    rect(4, 17, 16, 4, baseRock[1]);
    rect(6, 16, 12, 2, baseRock[2]);
    rect(5, 20, 14, 1, baseRock[0]);
    // Left crystal shard
    for (let row = 0; row < 9; row++) {
      const y = 9 + row;
      const x0 = row < 3 ? 6 - Math.floor(row / 2) : 5;
      const w = row < 3 ? 2 + row : 5;
      for (let x = x0; x < x0 + w; x++) {
        paint(x, y, x === x0 ? p[3] : x === x0 + w - 1 ? p[0] : p[1]);
      }
    }
    // Right crystal shard
    for (let row = 0; row < 8; row++) {
      const y = 10 + row;
      const x0 = row < 2 ? 15 : 14;
      const w = row < 3 ? 2 + row : 5;
      for (let x = x0; x < x0 + w; x++) {
        paint(x, y, x === x0 ? p[3] : x === x0 + w - 1 ? p[0] : p[1]);
      }
    }
    // Tall center spirit crystal spire
    for (let row = 0; row < 15; row++) {
      const y = 3 + row;
      const hw = row < 4 ? row + 1 : row < 12 ? 4 : 3;
      for (let x = 12 - hw; x < 12 + hw; x++) {
        const shade = row <= 1 ? p[4] : x < 11 ? p[3] : x === 11 ? p[2] : x < 14 ? p[1] : p[0];
        paint(x, y, shade);
      }
    }
    // Facet specular sparkle
    paint(11, 5, p[4]); paint(10, 6, p[4]); paint(11, 6, p[4]);
    paint(7, 11, p[4]); paint(16, 12, p[4]);
    // Floating spirit glint above crystal
    paint(11, 1, p[4]); paint(5, 6, p[3]); paint(18, 7, p[3]);
  } else if (kind === 'ore') {
    // Rugged mineral boulder studded with gleaming ore chunks
    const rock = ramp('2e2b30 4c4852 6b6673 8d8796 b0aab8');
    const nugget = variant === 'rich' ? ramp('5e2c82 9952cc d494ff f5e0ff') : ramp('784d12 b87d22 f0bf48 fff0a8');
    for (let y = 7; y <= 20; y++) {
      const t = (y - 7) / 13;
      const half = Math.round(4 + Math.sin(t * Math.PI * 0.85) * 6.5);
      for (let x = 12 - half; x <= 12 + half; x++) {
        const shade = y < 10 ? rock[3] : y < 16 ? (x < 12 ? rock[2] : rock[1]) : rock[0];
        paint(x, y, shade);
      }
    }
    // Metallic ore veins embedded in rock
    rect(7, 10, 4, 3, nugget[2]); paint(7, 10, nugget[3]); paint(10, 12, nugget[0]);
    rect(13, 12, 4, 3, nugget[2]); paint(13, 12, nugget[3]); paint(16, 14, nugget[0]);
    rect(9, 15, 3, 3, nugget[1]); paint(9, 15, nugget[3]);
    rect(12, 8, 3, 2, nugget[2]); paint(12, 8, nugget[3]);
  } else if (kind === 'herb') {
    // Lush medicinal herb cluster with bright blossoms
    const leaf = ramp('1d4a26 2e783a 49a850 7ad46e baf59d');
    const bloom = ramp('8a2335 d94858 ff828c ffe0a8');
    // Soil base
    rect(7, 19, 10, 2, hex('5e432c'));
    // Spreading leaves
    for (let i = 0; i < 6; i++) {
      rect(5 + i, 14 - Math.floor(i / 2), 3, 3, i < 2 ? leaf[3] : leaf[2]);
      rect(16 - i, 14 - Math.floor(i / 2), 3, 3, i < 2 ? leaf[3] : leaf[1]);
    }
    rect(9, 10, 6, 9, leaf[2]);
    rect(10, 9, 4, 6, leaf[3]);
    rect(11, 7, 2, 12, leaf[4]);
    // Medicinal blossoms
    rect(10, 5, 4, 3, bloom[1]); paint(11, 5, bloom[3]); paint(12, 6, bloom[2]);
    rect(5, 10, 3, 3, bloom[1]); paint(6, 10, bloom[3]);
    rect(16, 10, 3, 3, bloom[1]); paint(17, 10, bloom[3]);
  } else if (kind === 'spring') {
    // Bubbling azure spirit spring pool
    const stone = ramp('3d404a 646978 8f96a8 bdc4d4');
    const water = ramp('1b5c80 2c8ec2 52c4eb a8ecff f0fcff');
    for (let y = 7; y <= 20; y++) for (let x = 3; x <= 20; x++) {
      const d = Math.hypot((x - 11.5) / 8.5, (y - 13.5) / 6.2);
      if (d > 1.0) continue;
      if (d > 0.78) paint(x, y, y < 13 ? stone[3] : stone[1]);
      else if (d > 0.45) paint(x, y, water[2]);
      else paint(x, y, water[3]);
    }
    rect(8, 12, 4, 1, water[4]);
    rect(12, 15, 4, 1, water[4]);
    paint(11, 5, water[4]); paint(13, 6, water[3]); paint(9, 7, water[4]);
  } else if (kind === 'wood') {
    // Stacked spirit timber logs with concentric ring ends
    const bark = ramp('422818 6b4226 8c5934 b0784c');
    const ring = ramp('a87642 d4a66a f2d09b');
    const drawLog = (x0: number, y0: number) => {
      rect(x0, y0, 12, 5, bark[1]);
      rect(x0, y0 + 1, 10, 1, bark[2]);
      rect(x0, y0 + 4, 12, 1, bark[0]);
      rect(x0 + 9, y0 + 1, 3, 3, ring[1]);
      paint(x0 + 10, y0 + 2, ring[0]);
    };
    drawLog(4, 15);
    drawLog(8, 15);
    drawLog(6, 10);
    // Tiny spirit leaf sprout on top
    rect(10, 7, 3, 3, hex('59b856'));
    paint(11, 6, hex('a6eb88'));
  } else {
    // Ornate treasure chest
    rect(4, 8, 16, 12, hex('8c5024'));
    rect(4, 8, 16, 4, hex('bf7838'));
    rect(4, 12, 16, 2, hex('f0c254'));
    rect(10, 11, 4, 4, hex('ffe88a'));
  }

  // Crisp 1px dark outline around the icon
  for (let y = 0; y < S; y++) for (let x = 0; x < S; x++) {
    const idx = y * S + x;
    if (solid[idx]) continue;
    const touches = (x > 0 && solid[idx - 1]) || (x + 1 < S && solid[idx + 1])
      || (y > 0 && solid[idx - S]) || (y + 1 < S && solid[idx + S]);
    if (touches) {
      const oi = idx * 4;
      img.data[oi] = 24; img.data[oi + 1] = 18; img.data[oi + 2] = 28; img.data[oi + 3] = 245;
    }
  }
  ctx.putImageData(img, 0, 0);
  iconCache.set(key, out);
  return out;
}
