// Fast world-space value noise for the ground: a 256x256 table of uniform
// values sampled with smoothstep interpolation. Every layer is periodic over
// PERIOD_X x PERIOD_Y source pixels (4x4 map cells), so a cell's texture is a
// function of (column mod 4, row mod 4) and cache entries can be shared while
// the texture still runs continuously across cell borders.

import { hash2, unit } from '../../noise';

/** Source pixels per cell. */
export const CELL_W = 128;
export const CELL_H = 64;
/** Cells per texture period (both axes); a power of two. */
export const PERIOD_CELLS = 4;
export const PERIOD_X = CELL_W * PERIOD_CELLS;
export const PERIOD_Y = CELL_H * PERIOD_CELLS;

const SIZE = 256;
const TABLE = new Float32Array(SIZE * SIZE);
for (let i = 0; i < TABLE.length; i++) TABLE[i] = unit(hash2(i & 255, i >> 8, 0x6a09e667));

/** One noise layer: lattice spacing (a power of two px) and a table offset. */
export interface Layer {
  readonly ix: number;
  readonly iy: number;
  readonly mx: number;
  readonly my: number;
  readonly ox: number;
  readonly oy: number;
}

/** A layer with lattice spacing `sx` x `sy` px (powers of two dividing the period). */
export function layer(sx: number, sy: number, salt: number): Layer {
  return {
    ix: 1 / sx,
    iy: 1 / sy,
    mx: PERIOD_X / sx - 1,
    my: PERIOD_Y / sy - 1,
    ox: (salt * 37) & 255,
    oy: (salt * 91) & 255,
  };
}

/** Raw table value at integer lattice point (x, y) of `l` (periodic). */
export function cellValue(l: Layer, x: number, y: number): number {
  return TABLE[((((y & l.my) + l.oy) & 255) << 8) | (((x & l.mx) + l.ox) & 255)];
}

/** Smooth value noise in 0..1 at source-pixel point (x, y). */
export function vn(l: Layer, x: number, y: number): number {
  const fx = x * l.ix;
  const fy = y * l.iy;
  const x0 = Math.floor(fx);
  const y0 = Math.floor(fy);
  let tx = fx - x0;
  let ty = fy - y0;
  tx = tx * tx * (3 - 2 * tx);
  ty = ty * ty * (3 - 2 * ty);
  const mx = l.mx;
  const my = l.my;
  const ax = ((x0 & mx) + l.ox) & 255;
  const bx = (((x0 + 1) & mx) + l.ox) & 255;
  const ay = (((y0 & my) + l.oy) & 255) << 8;
  const by = ((((y0 + 1) & my) + l.oy) & 255) << 8;
  const a = TABLE[ay | ax];
  const b = TABLE[ay | bx];
  const c = TABLE[by | ax];
  const d = TABLE[by | bx];
  const top = a + (b - a) * tx;
  return top + (c + (d - c) * tx - top) * ty;
}

/** Hash in 0..1 of integer world grid point (x, y) with period masks. */
export function gridHash(x: number, y: number, mx: number, my: number, salt: number): number {
  return unit(hash2(x & mx, y & my, salt));
}

// Cobblestone Voronoi: 16 x 8 px lattice (stones look square on the 2:1 ground).
const COB = layer(16, 8, 7);
const COB_J = layer(16, 8, 19);

/** Scratch result of `cobble` (no allocation in the pixel loop). */
export const cob = { f1: 0, f2: 0, ox: 0, oy: 0, id: 0 };

// Feature points of a block of COB_N x COB_N cobble cells, so the pixel loop
// reads plain arrays; `cobble` moves the block when a point leaves it.
const COB_N = 12;
const cpx = new Float32Array(COB_N * COB_N);
const cpy = new Float32Array(COB_N * COB_N);
const cid = new Float32Array(COB_N * COB_N);
let cgx0 = 0;
let cgy0 = 0;
let cobReady = false;

/** Cache the cobble feature points around the block starting near (x, y). */
export function cobbleRegion(x: number, y: number): void {
  cgx0 = Math.floor(x * COB.ix) - 1;
  cgy0 = Math.floor(y * COB.iy) - 1;
  for (let j = 0; j < COB_N; j++) {
    for (let i = 0; i < COB_N; i++) {
      const cx = cgx0 + i;
      const cy = cgy0 + j;
      const jx = cellValue(COB, cx, cy);
      const jy = cellValue(COB_J, cx, cy);
      cpx[j * COB_N + i] = (cx + 0.15 + 0.7 * jx) * 16;
      cpy[j * COB_N + i] = (cy + 0.15 + 0.7 * jy) * 8;
      cid[j * COB_N + i] = jx;
    }
  }
  cobReady = true;
}

/** Nearest / second-nearest cobble distances at (x, y), ground metric (y x2). */
export function cobble(x: number, y: number): void {
  let bx = Math.floor(x * COB.ix) - cgx0;
  let by = Math.floor(y * COB.iy) - cgy0;
  if (!cobReady || bx < 1 || by < 1 || bx > COB_N - 2 || by > COB_N - 2) {
    cobbleRegion(x, y);
    bx = 1;
    by = 1;
  }
  let f1 = 1e9;
  let f2 = 1e9;
  let ox = 0;
  let oy = 0;
  let id = 0;
  for (let j = by - 1; j <= by + 1; j++) {
    for (let i = bx - 1; i <= bx + 1; i++) {
      const n = j * COB_N + i;
      const ddx = x - cpx[n];
      const dd = ddx * ddx;
      if (dd >= f2) continue;
      const ddy = (y - cpy[n]) * 2;
      const d = dd + ddy * ddy;
      if (d < f1) {
        f2 = f1;
        f1 = d;
        ox = ddx;
        oy = ddy;
        id = cid[n];
      } else if (d < f2) {
        f2 = d;
      }
    }
  }
  cob.f1 = Math.sqrt(f1);
  cob.f2 = Math.sqrt(f2);
  cob.ox = ox;
  cob.oy = oy;
  cob.id = id;
}
