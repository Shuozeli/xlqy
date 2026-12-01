// Mask-derived geometry and small drawing helpers shared by the nature painters.
//
// `silhouetteLoops` runs marching squares over the smoothed 16x16 silhouette
// and returns closed outline loops in target pixels. Where the silhouette
// touches the box border the loop runs just past it, so clipping to the
// loops and the box lets neighbouring pieces (river tiles) join seamlessly.

import { coverage, MASK_SIDE } from '../../material';
import { css, mix, rgb8, type Rgb8, type Rgba } from '../../color';
import type { Rng } from '../../noise';
import type { FineBox, FineInput } from '../types';

export type Pt = [number, number];
export type Loop = Pt[];
export type Ctx = CanvasRenderingContext2D;

export const TAU = Math.PI * 2;
const RES = 32;
const LEVEL = 0.5;
const PAD = 0.3;

export const clamp = (v: number, lo: number, hi: number): number => (v < lo ? lo : v > hi ? hi : v);
export const boxW = (b: FineBox): number => Math.max(1, b.x1 - b.x0);
export const boxH = (b: FineBox): number => Math.max(1, b.y1 - b.y0);

const LO = 0.5 / MASK_SIDE;
const HI = 1 - LO;

/** Occupancy at box-relative (u, v), clamped to the border cells' values. */
export function occ(mask: Uint8Array | undefined, u: number, v: number): number {
  return coverage(mask, clamp(u, LO, HI), clamp(v, LO, HI));
}

/** Occupancy at a target pixel. */
export function occAt(input: FineInput, x: number, y: number): number {
  const b = input.box;
  const u = (x - b.x0) / boxW(b);
  const v = (y - b.y0) / boxH(b);
  if (u < 0 || v < 0 || u > 1 || v > 1) return 0;
  return occ(input.mask, u, v);
}

// Marching-squares segment table: per case, pairs of edges (0 top, 1 right,
// 2 bottom, 3 left). Saddles 5 / 10 resolved by the centre sample.
const CASES: number[][] = [
  [], [0, 3], [0, 1], [3, 1], [1, 2], [], [0, 2], [3, 2],
  [3, 2], [0, 2], [], [1, 2], [3, 1], [0, 1], [0, 3], [],
];

/** Closed outline loops of the silhouette (target pixels). */
export function silhouetteLoops(mask: Uint8Array | undefined, box: FineBox): Loop[] {
  const n = RES + 3;
  const w = boxW(box);
  const h = boxH(box);
  const val = new Float32Array(n * n);
  // The zero ring sits well outside the box so border-touching outlines (and
  // strokes along them) stay outside it.
  const uAt = (k: number) => (k === 0 ? -PAD : k === n - 1 ? 1 + PAD : (k - 1) / RES);
  const ring = (k: number) => k === 0 || k === n - 1;
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const edge = i === 0 || j === 0 || i === n - 1 || j === n - 1;
      val[j * n + i] = edge ? 0 : occ(mask, uAt(i), uAt(j));
    }
  }
  const point = new Map<number, Pt>();
  const links = new Map<number, number[]>();
  const edgePt = (i: number, j: number, e: number): number => {
    // Edge ids: horizontal (i,j)-(i+1,j) = 2*(j*n+i); vertical (i,j)-(i,j+1) = +1.
    const [ai, aj, bi, bj, id] =
      e === 0 ? [i, j, i + 1, j, 2 * (j * n + i)]
        : e === 2 ? [i, j + 1, i + 1, j + 1, 2 * ((j + 1) * n + i)]
          : e === 3 ? [i, j, i, j + 1, 2 * (j * n + i) + 1]
            : [i + 1, j, i + 1, j + 1, 2 * (j * n + i + 1) + 1];
    if (!point.has(id)) {
      const va = val[aj * n + ai];
      const vb = val[bj * n + bi];
      let t = clamp((LEVEL - va) / (vb - va || 1e-6), 0, 1);
      if (ring(ai) || ring(aj)) t = 0;
      else if (ring(bi) || ring(bj)) t = 1;
      const pu = uAt(ai + (bi - ai) * t);
      const pv = uAt(aj + (bj - aj) * t);
      point.set(id, [box.x0 + pu * w, box.y0 + pv * h]);
    }
    return id;
  };
  const link = (a: number, b: number) => {
    (links.get(a) ?? links.set(a, []).get(a)!).push(b);
    (links.get(b) ?? links.set(b, []).get(b)!).push(a);
  };
  for (let j = 0; j < n - 1; j++) {
    for (let i = 0; i < n - 1; i++) {
      const a = val[j * n + i] > LEVEL ? 1 : 0;
      const b = val[j * n + i + 1] > LEVEL ? 2 : 0;
      const c = val[(j + 1) * n + i + 1] > LEVEL ? 4 : 0;
      const d = val[(j + 1) * n + i] > LEVEL ? 8 : 0;
      const k = a | b | c | d;
      let segs = CASES[k];
      if (k === 5 || k === 10) {
        const centre = (val[j * n + i] + val[j * n + i + 1] + val[(j + 1) * n + i] + val[(j + 1) * n + i + 1]) / 4 > LEVEL;
        segs = (k === 5) === centre ? [0, 1, 2, 3] : [0, 3, 1, 2];
      }
      for (let s = 0; s < segs.length; s += 2) link(edgePt(i, j, segs[s]), edgePt(i, j, segs[s + 1]));
    }
  }
  const loops: Loop[] = [];
  const seen = new Set<number>();
  for (const start of links.keys()) {
    if (seen.has(start)) continue;
    const loop: Loop = [];
    let prev = -1;
    let cur = start;
    while (!seen.has(cur)) {
      seen.add(cur);
      loop.push(point.get(cur)!);
      const next = (links.get(cur) ?? []).find((o) => o !== prev && !seen.has(o));
      if (next === undefined) break;
      prev = cur;
      cur = next;
    }
    if (loop.length >= 3) loops.push(loop);
  }
  return loops;
}

/** Append the loops as smooth closed sub-paths (quadratic through midpoints). */
export function tracePath(ctx: Ctx, loops: Loop[], dx = 0, dy = 0): void {
  for (const loop of loops) {
    const m = loop.length;
    const last = loop[m - 1];
    ctx.moveTo((last[0] + loop[0][0]) / 2 + dx, (last[1] + loop[0][1]) / 2 + dy);
    for (let i = 0; i < m; i++) {
      const p = loop[i];
      const q = loop[(i + 1) % m];
      ctx.quadraticCurveTo(p[0] + dx, p[1] + dy, (p[0] + q[0]) / 2 + dx, (p[1] + q[1]) / 2 + dy);
    }
    ctx.closePath();
  }
}

/** Clip to the box and the silhouette (call inside save/restore). */
export function clipSilhouette(ctx: Ctx, input: FineInput, loops: Loop[]): void {
  const b = input.box;
  ctx.beginPath();
  ctx.rect(b.x0, b.y0, boxW(b), boxH(b));
  ctx.clip();
  ctx.beginPath();
  tracePath(ctx, loops);
  ctx.clip();
}

export function loopBounds(loop: Loop): FineBox {
  const r = { x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity };
  for (const [x, y] of loop) {
    r.x0 = Math.min(r.x0, x);
    r.y0 = Math.min(r.y0, y);
    r.x1 = Math.max(r.x1, x);
    r.y1 = Math.max(r.y1, y);
  }
  return r;
}

/** Shoelace area (absolute). */
export function loopArea(loop: Loop): number {
  let a = 0;
  for (let i = 0; i < loop.length; i++) {
    const p = loop[i];
    const q = loop[(i + 1) % loop.length];
    a += p[0] * q[1] - q[0] * p[1];
  }
  return Math.abs(a / 2);
}

/** Up to `n` random points inside the silhouette (occupancy > `min`). */
export function scatter(rng: Rng, input: FineInput, n: number, min = 0.55, region?: (u: number, v: number) => boolean): Pt[] {
  const b = input.box;
  const out: Pt[] = [];
  for (let tries = 0; tries < n * 4 && out.length < n; tries++) {
    const u = rng.next();
    const v = rng.next();
    if (region && !region(u, v)) continue;
    if (occ(input.mask, u, v) < min) continue;
    out.push([b.x0 + u * boxW(b), b.y0 + v * boxH(b)]);
  }
  return out;
}

/** A count scaled by box area: `perK` per 1000 px², within [lo, hi]. */
export function budget(box: FineBox, perK: number, lo: number, hi: number): number {
  return Math.round(clamp((boxW(box) * boxH(box) * perK) / 1000, lo, hi));
}

const lum = (c: Rgba) => 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];

/** Blend `base` toward the source's mean colour (hue hint, base luminance kept). */
export function hinted(base: Rgba, hint: Rgb8, t: number): Rgba {
  const hc = rgb8(hint);
  const k = lum(base) / Math.max(lum(hc), 0.04);
  const target: Rgba = [clamp(hc[0] * k, 0, 1), clamp(hc[1] * k, 0, 1), clamp(hc[2] * k, 0, 1), base[3]];
  return mix(base, target, t);
}

export function fillCss(ctx: Ctx, c: Rgba): void {
  ctx.fillStyle = css(c);
}

export function strokeCss(ctx: Ctx, c: Rgba, width: number): void {
  ctx.strokeStyle = css(c);
  ctx.lineWidth = width;
}

/** A soft dark ground-shadow ellipse. */
export function groundShadow(ctx: Ctx, x: number, y: number, rx: number, ry: number, a = 0.32): void {
  const g = ctx.createRadialGradient(x, y, 0, x, y, rx);
  g.addColorStop(0, `rgba(20,24,16,${a})`);
  g.addColorStop(0.7, `rgba(20,24,16,${a * 0.55})`);
  g.addColorStop(1, 'rgba(20,24,16,0)');
  ctx.fillStyle = g;
  ctx.beginPath();
  ctx.ellipse(x, y, rx, Math.max(1, ry), 0, 0, TAU);
  ctx.fill();
}

/** Mean x of the silhouette's lowest occupied rows and the bottom y (0..1). */
export function footOf(mask: Uint8Array | undefined): { u: number; v: number } {
  for (let row = MASK_SIDE - 1; row >= 0; row--) {
    let sum = 0;
    let cnt = 0;
    for (let col = 0; col < MASK_SIDE; col++) {
      if (occ(mask, (col + 0.5) / MASK_SIDE, (row + 0.5) / MASK_SIDE) > 0.5) {
        sum += col;
        cnt++;
      }
    }
    if (cnt) return { u: (sum / cnt + 0.5) / MASK_SIDE, v: (row + 1) / MASK_SIDE };
  }
  return { u: 0.5, v: 1 };
}

/** Top (0..1) of the silhouette in the column at `u`. */
export function topAt(mask: Uint8Array | undefined, u: number): number {
  for (let v = 0; v < 1; v += 1 / 32) if (occ(mask, u, v) > 0.5) return v;
  return 1;
}
