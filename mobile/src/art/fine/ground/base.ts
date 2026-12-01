// The per-pixel base of a ground cell: blended neighbour colours times the
// blended surface detail, written straight into ImageData.
//
// Three resolutions keep it fast: the blend warp and smooth shared fields on
// a coarse grid (every STEP device px), the surface detail on a node grid at
// source-pixel pitch (Q device px; the finest detail is >= 1 source px), and
// the blend weights per device pixel so cell borders stay crisp. Grid nodes
// on a cell border are the same world points in both cells, which keeps
// everything continuous across seams.

import type { ImageDataLike } from '../../paint';
import { CELL_H, CELL_W } from './lattice';
import { GRASS, SHARP as SHARP_REF, SHARP_N, WATER, type Hood } from './blend';
import { CH, STEP, buildGrids } from './grids';

// Module-local alias: hot loops must not go through import bindings (some
// module runners turn those into getter calls).
const SHARP = SHARP_REF;

export function paintBase(image: ImageDataLike, hood: Hood, frame: number): void {
  const { width: w, height: h, data } = image;
  const kx = CELL_W / w;
  const ky = CELL_H / h;
  const { grid, gw, layers, Q, nw, nh } = buildGrids(hood, w, h, frame);
  const surf = hood.surf;
  // Per device pixel: warp, blend weights, colour and detail.
  const row = new Float32Array(gw * 2);
  const rgb = hood.rgb;
  let o = 0;
  for (let iy = 0; iy < h; iy++) {
    const py = iy + 0.5;
    const v = (py * ky) / CELL_H;
    const fy = py / STEP;
    const jy = fy | 0;
    const ty = fy - jy;
    for (let i = 0; i < gw; i++) {
      const a = (jy * gw + i) * CH;
      const b = a + gw * CH;
      row[i * 2] = grid[a] + (grid[b] - grid[a]) * ty;
      row[i * 2 + 1] = grid[a + 1] + (grid[b + 1] - grid[a + 1]) * ty;
    }
    const ny = py / Q;
    const nj = Math.min(ny | 0, nh - 2);
    const nty = ny - nj;
    for (let ix = 0; ix < w; ix++) {
      const px = ix + 0.5;
      const fx = px / STEP;
      const jx = fx | 0;
      const tx = fx - jx;
      const a = jx * 2;
      // Blend weights, inlined (same as `blend`).
      const gx = (px * kx) / CELL_W + row[a] + (row[a + 2] - row[a]) * tx - 0.5;
      const gy = v + row[a + 1] + (row[a + 3] - row[a + 1]) * tx - 0.5;
      const cx = gx < 0 ? -1 : gx >= 1 ? 1 : 0;
      const cy = gy < 0 ? -1 : gy >= 1 ? 1 : 0;
      const ex = gx - cx;
      const ey = gy - cy;
      const sx = SHARP[ex >= 1 ? SHARP_N : (ex * SHARP_N) | 0];
      const sy = SHARP[ey >= 1 ? SHARP_N : (ey * SHARP_N) | 0];
      const c0 = (cy + 1) * 3 + cx + 1;
      const c1 = cx < 1 ? c0 + 1 : c0;
      const c2 = cy < 1 ? c0 + 3 : c0;
      const c3 = cx < 1 ? c2 + 1 : c2;
      const w0 = (1 - sx) * (1 - sy);
      const w1 = sx * (1 - sy);
      const w2 = (1 - sx) * sy;
      const w3 = sx * sy;
      const i0 = c0 * 3;
      const i1 = c1 * 3;
      const i2 = c2 * 3;
      const i3 = c3 * 3;
      const br = rgb[i0] * w0 + rgb[i1] * w1 + rgb[i2] * w2 + rgb[i3] * w3;
      const bg = rgb[i0 + 1] * w0 + rgb[i1 + 1] * w1 + rgb[i2 + 1] * w2 + rgb[i3 + 1] * w3;
      const bb = rgb[i0 + 2] * w0 + rgb[i1 + 2] * w1 + rgb[i2 + 2] * w2 + rgb[i3 + 2] * w3;
      // Node-grid bilinear setup (shared by every surface layer).
      const nx = px / Q;
      const ni = Math.min(nx | 0, nw - 2);
      const ntx = nx - ni;
      const n00 = (nj * nw + ni) * 4;
      const n10 = n00 + 4;
      const n01 = n00 + nw * 4;
      const n11 = n01 + 4;
      const b00 = (1 - ntx) * (1 - nty);
      const b10 = ntx * (1 - nty);
      const b01 = (1 - ntx) * nty;
      const b11 = ntx * nty;
      const s0 = surf[c0];
      const s1 = surf[c1];
      const s2 = surf[c2];
      const s3 = surf[c3];
      let k = 0;
      let tr = 0;
      let tg = 0;
      let tb = 0;
      let g = 0;
      let wet = 0;
      if (s0 === s1 && s0 === s2 && s0 === s3) {
        const L = layers[s0] as Float32Array;
        k = L[n00] * b00 + L[n10] * b10 + L[n01] * b01 + L[n11] * b11;
        tr = L[n00 + 1] * b00 + L[n10 + 1] * b10 + L[n01 + 1] * b01 + L[n11 + 1] * b11;
        tg = L[n00 + 2] * b00 + L[n10 + 2] * b10 + L[n01 + 2] * b01 + L[n11 + 2] * b11;
        tb = L[n00 + 3] * b00 + L[n10 + 3] * b10 + L[n01 + 3] * b01 + L[n11 + 3] * b11;
      } else {
        for (let q = 0; q < 4; q++) {
          const s = q === 0 ? s0 : q === 1 ? s1 : q === 2 ? s2 : s3;
          if ((q > 0 && s === s0) || (q > 1 && s === s1) || (q > 2 && s === s2)) continue;
          const ws = (s0 === s ? w0 : 0) + (s1 === s ? w1 : 0) + (s2 === s ? w2 : 0) + (s3 === s ? w3 : 0);
          if (ws <= 0) continue;
          const L = layers[s] as Float32Array;
          k += ws * (L[n00] * b00 + L[n10] * b10 + L[n01] * b01 + L[n11] * b11);
          tr += ws * (L[n00 + 1] * b00 + L[n10 + 1] * b10 + L[n01 + 1] * b01 + L[n11 + 1] * b11);
          tg += ws * (L[n00 + 2] * b00 + L[n10 + 2] * b10 + L[n01 + 2] * b01 + L[n11 + 2] * b11);
          tb += ws * (L[n00 + 3] * b00 + L[n10 + 3] * b10 + L[n01 + 3] * b01 + L[n11 + 3] * b11);
          if (s === GRASS) g = ws;
          else if (s === WATER) wet = ws;
        }
      }
      // Soft shadow where grass overhangs another surface; wet rim by water.
      if (g > 0 && g < 1) k *= 1 - 0.32 * g * (1 - g);
      if (wet > 0 && wet < 1) k *= 1 - 0.8 * wet * (1 - wet);
      // Uint8ClampedArray clamps and rounds.
      data[o] = (br * k + tr) * 255;
      data[o + 1] = (bg * k + tg) * 255;
      data[o + 2] = (bb * k + tb) * 255;
      data[o + 3] = 255;
      o += 4;
    }
  }
}
