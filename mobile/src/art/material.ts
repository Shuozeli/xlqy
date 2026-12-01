// Scene objects drawn as a procedural material inside their silhouette.
//
// The map frame places every object by its rect; the art tables give its
// opaque box, mean colour and a 16x16 silhouette (no pixels). The folder and
// file names say what it is (民居, 城墙, 护城河, 砖地, 桥, 石头, 树, 灯笼 …), which
// picks a material shader; the shader fills the smoothed silhouette.

import type { ImageDataLike } from './paint';
import type { Rgb8 } from './color';
import { shadeMaterial } from './material_shaders';

export type Material =
  | 'building' | 'wall' | 'water' | 'paving' | 'wood' | 'rock' | 'tree' | 'plant'
  | 'stone' | 'prop' | 'light' | 'cloud' | 'shadow' | 'plain';

/** Keyword -> material, first match wins; checked against the whole path. */
const RULES: ReadonlyArray<[RegExp, Material]> = [
  [/阴影/, 'shadow'],
  [/灯|火把|火焰|光线|烛/, 'light'],
  [/云|雾|烟/, 'cloud'],
  [/喷泉|瀑布|河|湖(?!拦)|水池|水岸|水纹|水草|护城河|西湖|海/, 'water'],
  [/桥|码头|栈|木梯|竹梯|栅栏|栏杆|湖拦|网|船|木头|木柴|桶|货摊|地摊|箱子|车|轿|棺材|竹杆/, 'wood'],
  [/城墙|墙|围墙|迷室/, 'wall'],
  [/民居|客栈|店|铺|酒楼|寺庙|门派|房|屋|楼|建筑|茅|亭|塔|牌坊|城门|天门|大门|水寨|比武场|马厩|棚|衙门|铁匠|水房|主体|黄鹤|老君/, 'building'],
  [/砖地|地面|地表|地形|台阶|台|地块|块|菜地|地毯|月台|路|广场|湖底地面/, 'paving'],
  [/柱|石像|雕塑|碑|石雕|标志|龙/, 'stone'],
  [/石|岩|悬崖|山体|丘陵|洞|壁|骷髅/, 'rock'],
  [/树|竹|枝|叶|森林/, 'tree'],
  [/花|草|芦苇|荷|菜/, 'plant'],
  [/物件|装饰|杂物|生活|摆设|花鼓|喜排|红缎|蝴蝶|鸟|鱼|招牌|幌子|衣架|告示/, 'prop'],
];

const REGIONS = new Set(['华东', '华中', '华北', '西北', '西南', '海岛']);

/** The descriptive part of an `img/...` path: region folders carry a map name
 * (天台山, 杭州城 …) that must not decide the material. */
export function describedPart(path: string): string {
  const parts = path.replace(/^img\//, '').split('/');
  return (REGIONS.has(parts[0]) ? parts.slice(2) : parts).join('/');
}

/** By name; an unnamed numbered image (`<map>/012_f000.png`) by its colour. */
export function materialOf(path: string, color?: Rgb8, cover = 255): Material {
  const described = describedPart(path);
  for (const [pattern, material] of RULES) if (pattern.test(described)) return material;
  if (!color) return 'plain';
  const [r, g, b] = color;
  if (b > r + 12 && b >= g - 4) return 'water';
  if (g > r + 4 && g > b + 4) return cover < 120 ? 'plant' : 'tree';
  return 'rock';
}

export const MASK_SIDE = 16;

/** Smooth 0..1 occupancy of the silhouette at box-relative (u, v) in 0..1. */
export function coverage(mask: Uint8Array | undefined, u: number, v: number): number {
  if (!mask) return u >= 0 && u <= 1 && v >= 0 && v <= 1 ? 1 : 0;
  const fx = u * MASK_SIDE - 0.5;
  const fy = v * MASK_SIDE - 0.5;
  const x0 = Math.floor(fx);
  const y0 = Math.floor(fy);
  const tx = fx - x0;
  const ty = fy - y0;
  const bit = (x: number, y: number) => {
    if (x < 0 || y < 0 || x >= MASK_SIDE || y >= MASK_SIDE) return 0;
    const i = y * MASK_SIDE + x;
    return (mask[i >> 3] >> (i & 7)) & 1;
  };
  const top = bit(x0, y0) * (1 - tx) + bit(x0 + 1, y0) * tx;
  const bottom = bit(x0, y0 + 1) * (1 - tx) + bit(x0 + 1, y0 + 1) * tx;
  return top * (1 - ty) + bottom * ty;
}

/** Per column, where the silhouette starts and ends (0..1 of the box height). */
export function columnSpans(mask: Uint8Array | undefined): Float32Array {
  const spans = new Float32Array(MASK_SIDE * 2);
  for (let x = 0; x < MASK_SIDE; x++) {
    let top = 1;
    let bottom = 0;
    for (let y = 0; y < MASK_SIDE; y++) {
      const i = y * MASK_SIDE + x;
      const on = mask ? (mask[i >> 3] >> (i & 7)) & 1 : 1;
      if (on) {
        top = Math.min(top, y / MASK_SIDE);
        bottom = Math.max(bottom, (y + 1) / MASK_SIDE);
      }
    }
    spans[x * 2] = top;
    spans[x * 2 + 1] = bottom;
  }
  return spans;
}

export interface ObjectPaint {
  material: Material;
  /** Opaque box in image pixels. */
  box: { x0: number; y0: number; x1: number; y1: number };
  mask: Uint8Array | undefined;
  color: Rgb8;
  seed: number;
  frame: number;
  /** Image px per source px (the cached image may be downscaled). */
  scale: number;
}

/** Fill `image` (transparent) with the object's material inside its silhouette. */
export function paintObject(image: ImageDataLike, p: ObjectPaint): void {
  const { x0, y0, x1, y1 } = p.box;
  const bw = Math.max(1, x1 - x0);
  const bh = Math.max(1, y1 - y0);
  const spans = columnSpans(p.mask);
  const data = image.data;
  const edge = Math.max(1.5, Math.min(bw, bh) / MASK_SIDE / 2);
  const px = Math.max(0, Math.floor(x0));
  const py = Math.max(0, Math.floor(y0));
  const qx = Math.min(image.width, Math.ceil(x1));
  const qy = Math.min(image.height, Math.ceil(y1));
  const out: [number, number, number, number] = [0, 0, 0, 0];
  for (let y = py; y < qy; y++) {
    const v = (y + 0.5 - y0) / bh;
    for (let x = px; x < qx; x++) {
      const u = (x + 0.5 - x0) / bw;
      const c = coverage(p.mask, u, v);
      if (c < 0.35) continue;
      const column = Math.min(MASK_SIDE - 1, Math.max(0, Math.floor(u * MASK_SIDE)));
      const top = spans[column * 2];
      const bottom = spans[column * 2 + 1];
      const h = bottom > top ? (v - top) / (bottom - top) : v;
      // Distance-to-edge proxy: soft rim from the smoothed occupancy.
      const rim = Math.min(1, (c - 0.35) / 0.3);
      shadeMaterial(out, p, x / p.scale, y / p.scale, u, v, h, rim, edge);
      const a = out[3] * Math.min(1, (c - 0.35) / 0.15);
      if (a <= 0) continue;
      const o = (y * image.width + x) * 4;
      data[o] = out[0];
      data[o + 1] = out[1];
      data[o + 2] = out[2];
      data[o + 3] = Math.round(a * 255);
    }
  }
}
