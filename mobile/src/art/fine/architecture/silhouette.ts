// Mask-derived outline of an object: per column, the roof line (topmost
// occupied row) and ground line (lowest occupied row), smoothed, in target
// pixels, plus a clip path so pieces of one building join their neighbours.

import { columnSpans, MASK_SIDE } from '../../material';
import type { FineBox } from '../types';

export interface Silhouette {
  box: FineBox;
  /** Occupied extent in target px. */
  x0: number;
  x1: number;
  y0: number;
  y1: number;
  /** Occupied column runs `[first, last]` (inclusive column indices). */
  runs: ReadonlyArray<readonly [number, number]>;
  /** Smoothed roof line (top) at target x. */
  top(x: number): number;
  /** Smoothed ground line (bottom) at target x. */
  ground(x: number): number;
  /** Whether column `c` holds anything. */
  occupied(c: number): boolean;
  /** Column centre x in target px. */
  colX(c: number): number;
}

export function silhouetteOf(box: FineBox, mask: Uint8Array | undefined): Silhouette {
  const bw = Math.max(1, box.x1 - box.x0);
  const bh = Math.max(1, box.y1 - box.y0);
  const spans = columnSpans(mask);
  const on: boolean[] = [];
  for (let c = 0; c < MASK_SIDE; c++) on.push(spans[c * 2 + 1] > spans[c * 2]);
  if (!on.some(Boolean)) on.fill(true); // empty mask: treat as a full box
  const raw = (c: number, k: 0 | 1) => (on[c] ? spans[c * 2 + k] : k === 0 ? 1 : 0);
  // 3-tap smoothing over occupied neighbours only.
  const smooth = (k: 0 | 1) => {
    const out = new Float64Array(MASK_SIDE);
    for (let c = 0; c < MASK_SIDE; c++) {
      if (!on[c]) continue;
      let sum = raw(c, k) * 2;
      let n = 2;
      for (const d of [-1, 1]) {
        const q = c + d;
        if (q >= 0 && q < MASK_SIDE && on[q]) {
          sum += raw(q, k);
          n++;
        }
      }
      out[c] = sum / n;
    }
    return out;
  };
  const tops = smooth(0);
  const bottoms = smooth(1);
  const runs: [number, number][] = [];
  for (let c = 0; c < MASK_SIDE; c++) {
    if (!on[c]) continue;
    if (runs.length && runs[runs.length - 1][1] === c - 1) runs[runs.length - 1][1] = c;
    else runs.push([c, c]);
  }
  const first = runs[0][0];
  const last = runs[runs.length - 1][1];
  const colX = (c: number) => box.x0 + ((c + 0.5) / MASK_SIDE) * bw;
  const nearest = (c: number) => {
    for (let d = 0; d < MASK_SIDE; d++) {
      if (c - d >= 0 && on[c - d]) return c - d;
      if (c + d < MASK_SIDE && on[c + d]) return c + d;
    }
    return first;
  };
  const sample = (line: Float64Array) => (x: number) => {
    const f = ((x - box.x0) / bw) * MASK_SIDE - 0.5;
    const c0 = Math.max(0, Math.min(MASK_SIDE - 1, Math.floor(f)));
    const c1 = Math.min(MASK_SIDE - 1, c0 + 1);
    const t = Math.max(0, Math.min(1, f - c0));
    const a = line[nearest(c0)];
    const b = line[nearest(c1)];
    return box.y0 + (a + (b - a) * t) * bh;
  };
  let minTop = 1;
  let maxBottom = 0;
  for (let c = 0; c < MASK_SIDE; c++) {
    if (!on[c]) continue;
    minTop = Math.min(minTop, raw(c, 0));
    maxBottom = Math.max(maxBottom, raw(c, 1));
  }
  return {
    box,
    x0: box.x0 + (first / MASK_SIDE) * bw,
    x1: box.x0 + ((last + 1) / MASK_SIDE) * bw,
    y0: box.y0 + minTop * bh,
    y1: box.y0 + maxBottom * bh,
    runs,
    top: sample(tops),
    ground: sample(bottoms),
    occupied: (c) => on[c] === true,
    colX,
  };
}

/** Add the smoothed silhouette (one sub-path per column run) to the path. */
export function silhouettePath(ctx: CanvasRenderingContext2D, s: Silhouette, pad: number): void {
  const bw = Math.max(1, s.box.x1 - s.box.x0);
  ctx.beginPath();
  for (const [c0, c1] of s.runs) {
    const xl = s.box.x0 + (c0 / MASK_SIDE) * bw - pad;
    const xr = s.box.x0 + ((c1 + 1) / MASK_SIDE) * bw + pad;
    const xs: number[] = [xl];
    for (let c = c0; c <= c1; c++) xs.push(s.colX(c));
    xs.push(xr);
    ctx.moveTo(xl, s.top(xl) - pad);
    for (let i = 1; i < xs.length; i++) {
      const mx = (xs[i - 1] + xs[i]) / 2;
      ctx.quadraticCurveTo(xs[i - 1], s.top(xs[i - 1]) - pad, mx, s.top(mx) - pad);
    }
    ctx.lineTo(xr, s.top(xr) - pad);
    ctx.lineTo(xr, s.ground(xr) + pad);
    for (let i = xs.length - 2; i >= 0; i--) {
      const mx = (xs[i + 1] + xs[i]) / 2;
      ctx.quadraticCurveTo(xs[i + 1], s.ground(xs[i + 1]) + pad, mx, s.ground(mx) + pad);
    }
    ctx.lineTo(xl, s.ground(xl) + pad);
    ctx.closePath();
  }
}
