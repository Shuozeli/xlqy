// Coarse grids for the ground base (see base.ts): the warp / smooth-field
// grid every STEP device px, and the per-surface detail layers on the node
// grid at source-pixel pitch, evaluated only where a surface has weight.

import { CELL_H, CELL_W, cobbleRegion } from './lattice';
import { SHARP as SHARP_REF, SHARP_N, SURFACES, WATER, type Hood, warp as warpRef, warpAt as warpAtF } from './blend';
import { coarse as coarseF, earth, fld as fldRef, grass, sand, stone, tint as tintRef, water as waterF } from './surface';

// Module-local aliases: loops must not go through import bindings (some
// module runners turn those into getter calls).
const SHARP = SHARP_REF;
const warp = warpRef;
const warpAt = warpAtF;
const coarse = coarseF;
const fld = fldRef;
const tint = tintRef;
const water = waterF;

export const STEP = 8;
/** Coarse channels: warp x, warp y, macro, mid, clump, rut warp. */
export const CH = 6;
/** Indexed by surface id: GRASS, EARTH, STONE, SAND (WATER takes a frame). */
const SHADERS = [grass, earth, stone, sand] as const;

/** Scratch blend result: four hood indices and their weights. */
const BI = new Int32Array(4);
const BW = new Float64Array(4);

/** Blend weights at cell-local (u, v) with warp (dx, dy) in cells. */
function blend(u: number, v: number, dx: number, dy: number): void {
  const gx = u + dx - 0.5;
  const gy = v + dy - 0.5;
  const cx = gx < 0 ? -1 : gx >= 1 ? 1 : 0;
  const cy = gy < 0 ? -1 : gy >= 1 ? 1 : 0;
  const ex = gx - cx;
  const ey = gy - cy;
  const sx = SHARP[ex >= 1 ? SHARP_N : (ex * SHARP_N) | 0];
  const sy = SHARP[ey >= 1 ? SHARP_N : (ey * SHARP_N) | 0];
  const c0 = (cy + 1) * 3 + cx + 1;
  const c2 = cy < 1 ? c0 + 3 : c0;
  BI[0] = c0;
  BI[1] = cx < 1 ? c0 + 1 : c0;
  BI[2] = c2;
  BI[3] = cx < 1 ? c2 + 1 : c2;
  BW[0] = (1 - sx) * (1 - sy);
  BW[1] = sx * (1 - sy);
  BW[2] = (1 - sx) * sy;
  BW[3] = sx * sy;
}

/** Bilinear sample of the coarse grid at device position (px, py) into `out`. */
function sampleCoarse(grid: Float32Array, gw: number, px: number, py: number, out: Float32Array): void {
  const fx = px / STEP;
  const fy = py / STEP;
  const ix = Math.min(fx | 0, gw - 2);
  const iy = fy | 0;
  const tx = fx - ix;
  const ty = fy - iy;
  const a = (iy * gw + ix) * CH;
  const b = a + gw * CH;
  for (let k = 0; k < CH; k++) {
    const top = grid[a + k] + (grid[a + CH + k] - grid[a + k]) * tx;
    out[k] = top + (grid[b + k] + (grid[b + CH + k] - grid[b + k]) * tx - top) * ty;
  }
}

const cs = new Float32Array(CH);

export interface Grids {
  grid: Float32Array;
  gw: number;
  gh: number;
  /** Per surface: k, tint r, g, b per node (null when absent). */
  layers: (Float32Array | null)[];
  Q: number;
  nw: number;
  nh: number;
}

export function buildGrids(hood: Hood, w: number, h: number, frame: number): Grids {
  const kx = CELL_W / w;
  const ky = CELL_H / h;
  // 1. Coarse grid: warp and shared smooth fields.
  const gw = Math.ceil(w / STEP) + 2;
  const gh = Math.ceil(h / STEP) + 2;
  const grid = new Float32Array(gw * gh * CH);
  for (let j = 0; j < gh; j++) {
    for (let i = 0; i < gw; i++) {
      const nx = hood.wx + i * STEP * kx;
      const ny = hood.wy + j * STEP * ky;
      const o = (j * gw + i) * CH;
      warpAt(nx, ny);
      grid[o] = warp.x;
      grid[o + 1] = warp.y;
      coarse(nx, ny, grid, o + 2);
    }
  }
  // 2. Surface detail on the node grid, only where a surface has weight.
  cobbleRegion(hood.wx, hood.wy);
  const Q = Math.max(1, Math.round(w / CELL_W));
  const nw = Math.ceil(w / Q) + 1;
  const nh = Math.ceil(h / Q) + 1;
  const surf = hood.surf;
  // Which surfaces carry weight, per coarse node, dilated by one node (the
  // weight bands are far wider than a coarse cell, so this is conservative).
  const coarseNeed = new Uint8Array(gw * gh);
  for (let j = 0; j < gh; j++) {
    for (let i = 0; i < gw; i++) {
      const o = (j * gw + i) * CH;
      blend((i * STEP * kx) / CELL_W, (j * STEP * ky) / CELL_H, grid[o], grid[o + 1]);
      coarseNeed[j * gw + i] = (BW[0] > 0 ? 1 << surf[BI[0]] : 0) | (BW[1] > 0 ? 1 << surf[BI[1]] : 0) | (BW[2] > 0 ? 1 << surf[BI[2]] : 0) | (BW[3] > 0 ? 1 << surf[BI[3]] : 0);
    }
  }
  const cellNeed = new Uint8Array(gw * gh);
  for (let j = 0; j < gh; j++) {
    for (let i = 0; i < gw; i++) {
      let bits = 0;
      for (let dj = -1; dj <= 2; dj++) {
        const jj = j + dj;
        if (jj < 0 || jj >= gh) continue;
        for (let di = -1; di <= 2; di++) {
          const ii = i + di;
          if (ii >= 0 && ii < gw) bits |= coarseNeed[jj * gw + ii];
        }
      }
      cellNeed[j * gw + i] = bits;
    }
  }
  const layers: (Float32Array | null)[] = [];
  for (let s = 0; s < SURFACES; s++) {
    const bit = 1 << s;
    let present = false;
    for (let i = 0; i < gw * gh; i++) if (cellNeed[i] & bit) present = true;
    if (!present) { layers.push(null); continue; }
    const L = new Float32Array(nw * nh * 4);
    for (let j = 0; j < nh; j++) {
      const cj = Math.min(((j * Q) / STEP) | 0, gh - 1) * gw;
      for (let i = 0; i < nw; i++) {
        if (!(cellNeed[cj + Math.min(((i * Q) / STEP) | 0, gw - 1)] & bit)) continue;
        sampleCoarse(grid, gw, i * Q, j * Q, cs);
        fld.mid = cs[3];
        fld.clump = cs[4];
        fld.rutWarp = cs[5];
        const x = hood.wx + i * Q * kx;
        const y = hood.wy + j * Q * ky;
        const k = s === WATER ? water(x, y, frame) : SHADERS[s](x, y);
        const o = (j * nw + i) * 4;
        L[o] = k * cs[2];
        L[o + 1] = tint.r;
        L[o + 2] = tint.g;
        L[o + 3] = tint.b;
      }
    }
    layers.push(L);
  }
  return { grid, gw, gh, layers, Q, nw, nh };
}
