// Joining pieces of the map (cave walls, cliffs, slices of big buildings).
// They must meet their neighbours exactly, so each one is painted by the
// program inside its own outline instead of being a drawn sprite.

import { objectShape } from '../art';
import { cloud, hash, hex, ramp, shades, type Rgb } from './tones';

const cache = new Map<string, HTMLCanvasElement>();
const KEEP = 260;
const CITYWALL = ramp('3b3533 635b55 837a72 9e958b b9b0a5');
const STONE_RAIL = ramp('4a3f3a 8f8074 b8a99a d3c5b4 ebe0d0');
const TILE_COPING = ramp('2a272c 434752 585d6b 707685 8b92a1');
const PLASTER_WALL = ramp('463d39 746b63 c9bfa9 ded5c3 ece4d3');
const BRIDGE_STONE = ramp('4a3f3a 8a7c6d b7a78f c9baa0 e2d6be');

/** Is the outline filled at u, v (0..1 over the opaque box)? */
export function filled(shape: Uint8Array | undefined, u: number, v: number): boolean {
  if (u < 0 || v < 0 || u > 1 || v > 1) return false;
  if (!shape) return true;
  const gx = Math.min(14.999, Math.max(0, u * 16 - 0.5)), gy = Math.min(14.999, Math.max(0, v * 16 - 0.5));
  const x = Math.floor(gx), y = Math.floor(gy), fx = gx - x, fy = gy - y;
  const bit = (cx: number, cy: number) => (shape[(cy * 16 + cx) >> 3] >> ((cy * 16 + cx) & 7)) & 1;
  return (bit(x, y) * (1 - fx) + bit(x + 1, y) * fx) * (1 - fy) + (bit(x, y + 1) * (1 - fx) + bit(x + 1, y + 1) * fx) * fy > 0.45;
}

/** -1, 0 or 1: does the lower edge fall to the left or to the right? */
export function lean(shape: Uint8Array | null | undefined): number {
  if (!shape) return 0;
  const low = (from: number, to: number) => {
    let sum = 0;
    for (let x = from; x < to; x++) for (let y = 15; y >= 0; y--) if ((shape[(y * 16 + x) >> 3] >> ((y * 16 + x) & 7)) & 1) { sum += y; break; }
    return sum / (to - from);
  };
  const d = low(1, 6) - low(10, 15);
  return Math.abs(d) < 1.2 ? 0 : d > 0 ? -1 : 1;
}

export function piece(path: string, material: string, colour: Rgb, w: number, h: number): HTMLCanvasElement {
  const key = `${path}|${material}|${colour}|${w}x${h}`;
  const old = cache.get(key);
  if (old) {
    cache.delete(key);
    cache.set(key, old);
    return old;
  }
  const canvas = paint(material, colour, objectShape(path), Math.max(1, w), Math.max(1, h));
  cache.set(key, canvas);
  if (cache.size > KEEP) cache.delete(cache.keys().next().value!);
  return canvas;
}

/** Crisp top-down pixel stone bridge crossing perpendicular to a moat channel (`护城河加桥2/3`). */
export function moatBridge(path: string, w: number, h: number): HTMLCanvasElement {
  const key = `moatbridge|${path}|${w}x${h}`;
  const old = cache.get(key);
  if (old) {
    cache.delete(key);
    cache.set(key, old);
    return old;
  }
  const cw = Math.max(1, w), ch = Math.max(1, h);
  const canvas = document.createElement('canvas');
  canvas.width = cw;
  canvas.height = ch;
  const ctx = canvas.getContext('2d')!;
  const image = ctx.createImageData(cw, ch);
  // 护城河加桥2 sits in the NW-SE (`\`) moat, so the bridge crosses SW-NE (`/`).
  // 护城河加桥3 sits in the SW-NE (`/`) moat, so the bridge crosses NW-SE (`\`).
  const crossNE = /加桥2/.test(path) || lean(objectShape(path)) < 0;
  const cx = cw / 2, cy = ch / 2;
  const halfLen = 204, halfWid = 112;
  for (let y = 0; y < ch; y++) for (let x = 0; x < cw; x++) {
    const dx = x + 0.5 - cx, dy = y + 0.5 - cy;
    const uNE = dx - 2 * dy, uSE = dx + 2 * dy;
    const along = crossNE ? uNE : uSE;
    const across = crossNE ? uSE : uNE;
    const at = (y * cw + x) * 4;
    if (Math.abs(along) > halfLen) continue;
    // Soft stone shadow cast onto the water just south of the bridge deck.
    if (Math.abs(across) > halfWid) {
      const south = crossNE ? across > halfWid : across < -halfWid;
      const dist = Math.abs(across) - halfWid;
      if (south && dist <= 16 && Math.abs(along) <= halfLen - 8) {
        // Under-bridge stone arch apron + dark water shadow.
        if (dist <= 9) {
          const arch = Math.abs(along) < 70 && dist > 3;
          const c = arch ? hex('203b4a') : dist <= 2 ? BRIDGE_STONE[0] : BRIDGE_STONE[1];
          image.data[at] = c[0]; image.data[at + 1] = c[1]; image.data[at + 2] = c[2]; image.data[at + 3] = arch ? 165 : 255;
        } else {
          image.data[at] = 20; image.data[at + 1] = 44; image.data[at + 2] = 60; image.data[at + 3] = 115;
        }
      }
      continue;
    }
    const edge = halfWid - Math.abs(across);
    const end = halfLen - Math.abs(along);
    let c: Rgb;
    if (edge < 3) {
      c = BRIDGE_STONE[0];
    } else if (edge < 12) {
      // Carved stone bridge parapet curbs on both sides (meeting 护城河栏杆).
      const post = (((Math.floor(along) % 44) + 44) % 44) < 10;
      c = edge < 5 ? BRIDGE_STONE[4] : post ? BRIDGE_STONE[4] : edge < 9 ? BRIDGE_STONE[3] : BRIDGE_STONE[1];
    } else if (end < 3) {
      c = BRIDGE_STONE[1];
    } else {
      // Clean pixel stone slabs laid across the bridge road.
      const row = Math.floor((along + 500) / 22), ra = (along + 500) - row * 22;
      const col = Math.floor((across + 500 + (row & 1 ? 16 : 0)) / 32), rb = (across + 500 + (row & 1 ? 16 : 0)) - col * 32;
      if (ra < 2 || rb < 2) c = BRIDGE_STONE[1];
      else if (ra < 4) c = BRIDGE_STONE[4];
      else c = hash(row, col, 77) > 0.55 ? BRIDGE_STONE[3] : BRIDGE_STONE[2];
    }
    image.data[at] = c[0]; image.data[at + 1] = c[1]; image.data[at + 2] = c[2]; image.data[at + 3] = 255;
  }
  ctx.putImageData(image, 0, 0);
  cache.set(key, canvas);
  if (cache.size > KEEP) cache.delete(cache.keys().next().value!);
  return canvas;
}

function paint(material: string, colour: Rgb, shape: Uint8Array | undefined, w: number, h: number): HTMLCanvasElement {
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d')!;
  const image = ctx.createImageData(w, h);
  const rough = material === 'rock' || material === 'earth' || material === 'plant' || material === 'ice';
  const mask = new Uint8Array(w * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const j = rough ? (cloud(x, y, 5, 51) - 0.5) * 8 : 0;
    mask[y * w + x] = filled(shape, (x + 0.5 + j) / w, (y + 0.5 + j * 0.6) / h) ? 1 : 0;
  }
  if (rough) {
    // Rock never ends in a right angle: round the lower corners of the outline.
    const bottom = new Int16Array(w).fill(-1);
    let x0 = w, x1 = 0;
    for (let x = 0; x < w; x++) for (let y = 0; y < h; y++) if (mask[y * w + x]) { bottom[x] = y; x0 = Math.min(x0, x); x1 = Math.max(x1, x); }
    for (let x = x0; x <= x1; x++) {
      const side = Math.min(x - x0, x1 - x), cut = Math.max(0, 9 - side) * 0.8 + cloud(x, 3, 6, 52) * 4;
      for (let y = Math.max(0, bottom[x] - Math.round(cut)); y <= bottom[x]; y++) if (y >= h * 0.5) mask[y * w + x] = 0;
    }
  }
  // Depth below the upper edge of the outline, column by column.
  const depth = new Int16Array(w * h), rest = new Int16Array(w * h);
  for (let x = 0; x < w; x++) {
    for (let y = 0, d = 0; y < h; y++) depth[y * w + x] = d = mask[y * w + x] ? d + 1 : 0;
    for (let y = h - 1, d = 0; y >= 0; y--) rest[y * w + x] = d = mask[y * w + x] ? d + 1 : 0;
  }
  if (material === 'citywall') {
    // Carve crisp pixel battlements along the top of wide fortress walls (keeping outer edges solid for seamless joins).
    for (let y = 0; y < h; y++) for (let x = 6; x < w - 6; x++) {
      const at = y * w + x;
      if (mask[at] && depth[at] <= 5 && rest[at] > 18 && (x % 16) >= 10) mask[at] = 0;
    }
    for (let x = 0; x < w; x++) {
      for (let y = 0, d = 0; y < h; y++) depth[y * w + x] = d = mask[y * w + x] ? d + 1 : 0;
      for (let y = h - 1, d = 0; y >= 0; y--) rest[y * w + x] = d = mask[y * w + x] ? d + 1 : 0;
    }
  }
  // Masonry is grey stone everywhere, like the drawn walls it continues.
  const grey = (colour[0] + colour[1] + colour[2]) / 3;
  const woodyRail = material === 'rail' && colour[0] > colour[2] + 24 && colour[0] < 185;
  const tone = material === 'citywall'
    ? CITYWALL
    : material === 'rail'
      ? (woodyRail ? shades(colour) : STONE_RAIL)
      : shades(material === 'brick' ? (colour.map((v, i) => Math.round(grey + (v - grey) * 0.25 + [3, 0, -3][i])) as unknown as Rgb) : colour);
  const slope = lean(shape) * 0.5;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const at = y * w + x;
    if (!mask[at]) continue;
    const edge = (x > 0 && !mask[at - 1]) || (x + 1 < w && !mask[at + 1]);
    const c = texel(material, tone, x, y, depth[at], rest[at], slope, edge);
    if (!c) continue;
    image.data[at * 4] = c[0]; image.data[at * 4 + 1] = c[1]; image.data[at * 4 + 2] = c[2]; image.data[at * 4 + 3] = 255;
  }
  ctx.putImageData(image, 0, 0);
  return canvas;
}

/** One pixel; `t` = five shades, dark to light, and an outline shade. */
function texel(material: string, t: Rgb[], x: number, y: number, depth: number, rest: number, slope: number, edge = false): Rgb | null {
  if (depth === 1) return t[0];
  const run = y - x * slope;
  switch (material) {
    case 'citywall': {
      if (rest === 1 || (edge && (depth <= 10 || rest <= 6))) return t[0];
      if (depth <= 8) return depth <= 3 ? t[4] : depth === 8 ? t[0] : t[3];
      if (rest <= 7) return rest === 7 ? t[4] : rest <= 3 ? t[1] : t[2];
      const row = Math.floor(run / 7), a = run - row * 7;
      const shifted = x + (row & 1 ? 8 : 0), col = Math.floor(shifted / 16);
      if (a < 1 || shifted - col * 16 < 1) return t[1];
      return a < 2 ? t[4] : hash(row, col, 62) > 0.65 ? t[2] : t[3];
    }
    case 'courtyard': {
      if (rest === 1) return PLASTER_WALL[0];
      if (depth <= 14) {
        if (edge || depth === 14) return TILE_COPING[0];
        if (depth <= 4) return TILE_COPING[4];
        const rib = ((x % 5) + 5) % 5;
        return rib === 0 ? TILE_COPING[1] : rib === 1 ? TILE_COPING[3] : TILE_COPING[2];
      }
      if (edge) return PLASTER_WALL[0];
      if (rest <= 9) return rest === 9 ? PLASTER_WALL[3] : rest <= 3 ? PLASTER_WALL[1] : PLASTER_WALL[2];
      if (depth <= 17) return PLASTER_WALL[2];
      return hash(x >> 2, y >> 2, 61) > 0.9 ? PLASTER_WALL[3] : PLASTER_WALL[4];
    }
    case 'rail': {
      if (rest === 1 || edge) return t[0];
      if (depth <= 5) return depth <= 3 ? t[4] : depth === 5 ? t[1] : t[3];
      if (rest <= 5) return rest === 5 ? t[4] : t[2];
      const px = ((x % 18) + 18) % 18;
      if (px < 5) return px === 0 || px === 4 ? t[1] : px === 1 ? t[4] : t[3];
      // Carved open balustrade slot between stone posts.
      if (depth <= 8 || rest <= 8) return t[2];
      const bar = ((px - 5) % 4);
      if (bar === 1 || bar === 2) return t[3];
      return null;
    }
    case 'brick': case 'plaster': {
      // A coping of tiles on top, a darker foot, courses along the wall.
      if (depth <= 7) return depth <= 3 ? t[4] : depth === 7 ? t[0] : (((x >> 1) % 3) + 3) % 3 === 0 ? t[1] : t[2];
      if (rest <= 5) return rest === 5 ? t[4] : t[1];
      if (material === 'plaster') return hash(x >> 2, y >> 1, 61) > 0.93 ? t[3] : depth < 11 ? t[2] : t[4];
      const row = Math.floor(run / 6), a = run - row * 6;
      const shifted = x + (row & 1 ? 7 : 0), col = Math.floor(shifted / 14);
      if (a < 1 || shifted - col * 14 < 1) return t[1];
      return a < 2 ? t[4] : hash(row, col, 62) > 0.75 ? t[2] : t[3];
    }
    case 'wood': case 'metal': {
      if (depth <= 3 || rest === 2) return depth === 3 ? t[1] : t[4];
      const col = Math.floor(x / 7), a = x - col * 7;
      if (a === 0) return t[0];
      if (Math.floor(run / 26) !== Math.floor((run - 2) / 26)) return t[1];
      return a === 1 ? t[4] : hash(x, y >> 4, 63) > 0.86 ? t[2] : hash(col, 1, 64) > 0.5 ? t[3] : t[2];
    }
    case 'roof': {
      const row = ((Math.floor(run) % 5) + 5) % 5, a = (((x + (Math.floor(run / 5) & 1) * 3) % 6) + 6) % 6;
      return rest <= 2 ? t[4] : row === 0 ? t[0] : a === 0 ? t[1] : row === 1 ? t[4] : t[2];
    }
    case 'plant': {
      const n = cloud(x, y, 7, 65), leaf = hash(x >> 1, y >> 1, 66);
      return leaf > 0.86 ? t[4] : n > 0.6 ? t[3] : n < 0.32 ? t[1] : t[2];
    }
    default: {
      // Rock: slanted faces, each with a lit upper left and a dark lower right rim.
      const size = 15;
      const sx = x + (cloud(x, y, 9, 67) - 0.5) * 8, sy = (y + (cloud(x, y, 9, 68) - 0.5) * 8) * 0.8;
      let best = 1e9, second = 1e9, gx = 0, gy = 0, dx = 0, dy = 0;
      const cx = Math.floor(sx / size), cy = Math.floor(sy / size);
      for (let j = -1; j <= 1; j++) for (let i = -1; i <= 1; i++) {
        const px = (cx + i + 0.15 + hash(cx + i, cy + j, 69) * 0.7) * size, py = (cy + j + 0.15 + hash(cx + i, cy + j, 70) * 0.7) * size;
        const d = Math.abs(sx - px) + Math.abs(sy - py);
        if (d < best) { second = best; best = d; gx = cx + i; gy = cy + j; dx = sx - px; dy = sy - py; } else if (d < second) second = d;
      }
      if (rest <= 3) return t[rest === 1 ? 0 : 1];
      if (second - best < 1.6) return t[dx + dy > 0 ? 0 : 1];
      if (depth <= 5) return t[4];
      const lit = dx + dy < -5 ? 1 : dx + dy > 7 ? -1 : 0;
      const face = hash(gx, gy, 71) > 0.6 ? 3 : 2;
      return t[Math.max(1, Math.min(4, face + lit))];
    }
  }
}
