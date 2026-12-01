// Ground cells and the organic blend between a cell and its neighbours.
//
// Every cell's colour sits at its centre; a point is shaded from the four
// cell centres around its *warped* position (fbm displacement in world
// space) with a sharpened bilinear weight, so the hand-over from one cell to
// the next happens along an irregular, noisy line near the cell border
// instead of along a straight tile edge. The same world point gives the same
// weights in whichever cell evaluates it, which keeps seams invisible.

import type { Rgb8 } from '../../color';
import { surfaceOf } from '../../terrain';
import { CELL_H, CELL_W, PERIOD_CELLS, layer, vn as vnF } from './lattice';

const vn = vnF;

export interface GroundSample {
  color: Rgb8;
  rough: number;
}

export interface GroundNeighbours {
  n: GroundSample | null;
  s: GroundSample | null;
  e: GroundSample | null;
  w: GroundSample | null;
  ne: GroundSample | null;
  nw: GroundSample | null;
  se: GroundSample | null;
  sw: GroundSample | null;
}

export interface GroundCell extends GroundSample {
  neighbours: GroundNeighbours;
  /** Cell column / row on the map (world-continuous texture). */
  seedX: number;
  seedY: number;
}

export const GRASS = 0;
export const EARTH = 1;
export const STONE = 2;
export const SAND = 3;
export const WATER = 4;
export const SURFACES = 5;

/** Colour quantum: cells within it look identical and share a cache entry. */
const STEP = 4;
const ROUGH_STEP = 20;

function quant(v: number): number {
  return Math.min(255, Math.round(v / STEP) * STEP);
}

function roughBucket(rough: number): number {
  return Math.floor(Math.max(0, Math.min(rough, 199)) / ROUGH_STEP);
}

/** Surface family of a (quantised) sample: `surfaceOf` plus sand. */
export function groundSurface(color: Rgb8, rough: number): number {
  const kind = surfaceOf(color, rough);
  if (kind === 'grass') return GRASS;
  if (kind === 'water') return WATER;
  if (kind === 'stone') return STONE;
  const [r, g, b] = color;
  if (r > 150 && g > 125 && b < r - 30 && rough < 40) return SAND;
  return EARTH;
}

const ORDER = ['nw', 'n', 'ne', 'w', '', 'e', 'sw', 's', 'se'] as const;

/** The 3x3 neighbourhood (index (dy+1)*3+(dx+1)), quantised, floats 0..1. */
export interface Hood {
  rgb: Float32Array;
  surf: Uint8Array;
  rough: Float32Array;
  /** World texture origin of the cell in source px (periodic phase). */
  wx: number;
  wy: number;
}

export function prepare(cell: GroundCell): Hood {
  const rgb = new Float32Array(27);
  const surf = new Uint8Array(9);
  const rough = new Float32Array(9);
  for (let i = 0; i < 9; i++) {
    const key = ORDER[i];
    const s = key === '' ? cell : (cell.neighbours[key] ?? cell);
    const q: Rgb8 = [quant(s.color[0]), quant(s.color[1]), quant(s.color[2])];
    const rb = roughBucket(s.rough) * ROUGH_STEP + ROUGH_STEP / 2;
    rgb[i * 3] = q[0] / 255;
    rgb[i * 3 + 1] = q[1] / 255;
    rgb[i * 3 + 2] = q[2] / 255;
    surf[i] = groundSurface(q, rb);
    rough[i] = rb;
  }
  const m = PERIOD_CELLS - 1;
  return { rgb, surf, rough, wx: (cell.seedX & m) * CELL_W, wy: (cell.seedY & m) * CELL_H };
}

function sampleKey(s: GroundSample | null): string {
  if (!s) return 'x';
  return `${quant(s.color[0])},${quant(s.color[1])},${quant(s.color[2])},${roughBucket(s.rough)}`;
}

/** Equal for cells that paint identically (frame is the caller's business). */
export function groundCacheKey(cell: GroundCell): string {
  const n = cell.neighbours;
  const m = PERIOD_CELLS - 1;
  return [
    sampleKey(cell),
    sampleKey(n.nw), sampleKey(n.n), sampleKey(n.ne), sampleKey(n.w),
    sampleKey(n.e), sampleKey(n.sw), sampleKey(n.s), sampleKey(n.se),
    `${cell.seedX & m}.${cell.seedY & m}`,
  ].join('|');
}

// Warp: displacement of the blend lookup, in cells (|warp| < 0.5 always).
const WARP_A = layer(64, 32, 1);
const WARP_B = layer(32, 16, 2);
const WARP_C = layer(16, 8, 3);
const WARP_D = layer(64, 32, 4);
const WARP_E = layer(32, 16, 5);
const WARP_F = layer(8, 4, 6);
const AMP_X = 0.34;
const AMP_Y = 0.34;

/** Scratch warp result (cells). */
export const warp = { x: 0, y: 0 };

/** Warp at world source-pixel point (x, y). */
export function warpAt(x: number, y: number): void {
  const nx = vn(WARP_A, x, y) * 0.55 + vn(WARP_B, x, y) * 0.3 + vn(WARP_C, x, y) * 0.15;
  const ny = vn(WARP_D, x, y) * 0.55 + vn(WARP_E, x, y) * 0.3 + vn(WARP_F, x, y) * 0.15;
  warp.x = (nx - 0.5) * 2 * AMP_X;
  warp.y = (ny - 0.5) * 2 * AMP_Y;
}

/** Half width of the blend band (fraction of the centre-to-centre span). */
const BAND = 0.2;

function sharpen(f: number): number {
  const t = (f - 0.5 + BAND) / (2 * BAND);
  if (t <= 0) return 0;
  if (t >= 1) return 1;
  return t * t * (3 - 2 * t);
}

/** `sharpen` tabulated over 0..1 (SHARP_N + 1 entries) for the pixel loop. */
export const SHARP_N = 1024;
export const SHARP = new Float32Array(SHARP_N + 1);
for (let i = 0; i <= SHARP_N; i++) SHARP[i] = sharpen(i / SHARP_N);

/** Scratch result of `weights`: four hood indices and their weights. */
export const wt = { i0: 4, i1: 4, i2: 4, i3: 4, w0: 1, w1: 0, w2: 0, w3: 0 };

/** Blend weights at cell-local (u, v) (0..1, may overshoot) with warp (cells). */
export function weights(u: number, v: number, dx: number, dy: number): void {
  const gx = u + dx - 0.5;
  const gy = v + dy - 0.5;
  const cx = gx < 0 ? -1 : gx >= 1 ? 1 : 0;
  const cy = gy < 0 ? -1 : gy >= 1 ? 1 : 0;
  const cx1 = cx < 1 ? cx + 1 : 1;
  const cy1 = cy < 1 ? cy + 1 : 1;
  const sx = sharpen(gx - cx);
  const sy = sharpen(gy - cy);
  const r0 = (cy + 1) * 3;
  const r1 = (cy1 + 1) * 3;
  wt.i0 = r0 + cx + 1;
  wt.i1 = r0 + cx1 + 1;
  wt.i2 = r1 + cx + 1;
  wt.i3 = r1 + cx1 + 1;
  wt.w0 = (1 - sx) * (1 - sy);
  wt.w1 = sx * (1 - sy);
  wt.w2 = (1 - sx) * sy;
  wt.w3 = sx * sy;
}

/** Weights at a point with its exact warp (strokes, sampled sparsely). */
export function weightsAt(hood: Hood, u: number, v: number): void {
  warpAt(hood.wx + u * CELL_W, hood.wy + v * CELL_H);
  weights(u, v, warp.x, warp.y);
}

/** The hood index with the largest current weight. */
export function dominant(): number {
  let best = wt.i0;
  let bw = wt.w0;
  if (wt.w1 > bw) { best = wt.i1; bw = wt.w1; }
  if (wt.w2 > bw) { best = wt.i2; bw = wt.w2; }
  if (wt.w3 > bw) best = wt.i3;
  return best;
}

/** Total current weight of surface `kind`. */
export function surfaceWeight(hood: Hood, kind: number): number {
  const s = hood.surf;
  return (s[wt.i0] === kind ? wt.w0 : 0) + (s[wt.i1] === kind ? wt.w1 : 0) +
    (s[wt.i2] === kind ? wt.w2 : 0) + (s[wt.i3] === kind ? wt.w3 : 0);
}
