// Trees: species dispatch, the shared trunk/branch drawing and the broadleaf
// canopy (generic, blossom, maple, fruit) built from overlapping leaf clusters.

import { css, hsv, mix, shade, type Rgba } from '../../color';
import { Rng } from '../../noise';
import type { FineInput } from '../types';
import {
  boxH, boxW, budget, clamp, fillCss, footOf, groundShadow, hinted, occ, scatter, strokeCss, TAU,
  type Ctx, type Pt,
} from './shape';
import { paintBamboo, paintFallenTree } from './bamboo';
import { paintConifer, paintDeadTree, paintWillow } from './tree_species';

export type Broadleaf = 'generic' | 'blossom' | 'maple' | 'fruit';

export function paintTree(ctx: Ctx, input: FineInput): void {
  const n = input.name;
  if (/竹/.test(n)) return paintBamboo(ctx, input);
  if (/枯/.test(n)) return paintDeadTree(ctx, input);
  if (/倒树/.test(n)) return paintFallenTree(ctx, input);
  if (/柳/.test(n)) return paintWillow(ctx, input);
  if (/松|柏|杉/.test(n)) return paintConifer(ctx, input);
  if (/桃|樱|梅/.test(n)) return paintBroadleaf(ctx, input, 'blossom');
  if (/枫|红叶/.test(n)) return paintBroadleaf(ctx, input, 'maple');
  if (/果/.test(n)) return paintBroadleaf(ctx, input, 'fruit');
  return paintBroadleaf(ctx, input, 'generic');
}

/** Where the canopy ends (0..1): lowest row still at least 35% of the widest. */
export function canopyBottom(mask: Uint8Array | undefined): number {
  const widths: number[] = [];
  for (let r = 0; r < 16; r++) {
    let c = 0;
    for (let k = 0; k < 16; k++) if (occ(mask, (k + 0.5) / 16, (r + 0.5) / 16) > 0.5) c++;
    widths.push(c);
  }
  const max = Math.max(...widths, 1);
  for (let r = 15; r >= 0; r--) if (widths[r] >= max * 0.35) return Math.max(0.35, (r + 1) / 16);
  return 0.8;
}

/** Horizontal sway offset for a point at relative height `v` (0 top). */
export function sway(input: FineInput, v: number, phase: number): number {
  return Math.sin(input.frame * 0.9 + phase) * boxW(input.box) * 0.008 * (1 - v);
}

/** A tapered trunk from (bx, by) up to (tx, ty) with bark shading and lines. */
export function drawTrunk(ctx: Ctx, rng: Rng, bx: number, by: number, tx: number, ty: number, width: number, bark: Rgba): void {
  const half = width / 2;
  const top = half * 0.45;
  const g = ctx.createLinearGradient(bx - half, 0, bx + half, 0);
  g.addColorStop(0, css(shade(bark, 1.25)));
  g.addColorStop(0.45, css(bark));
  g.addColorStop(1, css(shade(bark, 0.45)));
  ctx.fillStyle = g;
  ctx.beginPath();
  ctx.moveTo(bx - half * 1.6, by);
  ctx.bezierCurveTo(bx - half, by - width * 0.4, bx - half * 0.9, (by + ty) / 2, tx - top, ty);
  ctx.lineTo(tx + top, ty);
  ctx.bezierCurveTo(bx + half * 0.9, (by + ty) / 2, bx + half, by - width * 0.4, bx + half * 1.7, by);
  ctx.quadraticCurveTo(bx, by + width * 0.15, bx - half * 1.6, by);
  ctx.fill();
  strokeCss(ctx, shade(bark, 0.35), Math.max(0.6, width * 0.05));
  ctx.stroke();
  const lines = clamp(Math.round(width / 3), 2, 9);
  strokeCss(ctx, shade(bark, 0.55), Math.max(0.5, width * 0.04));
  for (let i = 0; i < lines; i++) {
    const f = (i + 0.5) / lines - 0.5;
    const y0 = by - rng.range(0, 0.2) * (by - ty);
    const y1 = ty + rng.range(0, 0.3) * (by - ty);
    ctx.beginPath();
    ctx.moveTo(bx + f * width * 0.9, y0);
    ctx.quadraticCurveTo(bx + f * width * 0.7 + rng.range(-1, 1) * half * 0.3, (y0 + y1) / 2, tx + f * top * 1.6, y1);
    ctx.stroke();
  }
}

/** Tapered branches from the trunk top toward `ends`. */
export function drawBranches(ctx: Ctx, tx: number, ty: number, ends: Pt[], width: number, bark: Rgba): void {
  ctx.lineCap = 'round';
  for (const [ex, ey] of ends) {
    for (const [w, c] of [[width, shade(bark, 0.6)], [width * 0.55, shade(bark, 1.1)]] as const) {
      strokeCss(ctx, c, Math.max(0.6, w));
      ctx.beginPath();
      ctx.moveTo(tx, ty);
      ctx.quadraticCurveTo((tx + ex) / 2, Math.min(ty, ey) - Math.abs(ex - tx) * 0.15, ex, ey);
      ctx.stroke();
    }
  }
}

interface Palette {
  leaf: Rgba;
  dark: Rgba;
  light: Rgba;
  bark: Rgba;
}

function palette(rng: Rng, input: FineInput, kind: Broadleaf): Palette {
  const hue = kind === 'maple' ? rng.range(0.0, 0.07) : rng.range(0.24, 0.33);
  const sat = kind === 'maple' ? 0.78 : 0.58;
  let leaf = hsv(hue, sat, kind === 'maple' ? 0.72 : 0.52);
  leaf = hinted(leaf, input.color, kind === 'maple' ? 0.15 : 0.3);
  return {
    leaf,
    dark: shade(mix(leaf, [0.05, 0.12, 0.14, 1], 0.35), 0.5),
    light: mix(leaf, [1, 0.95, 0.62, 1], 0.42),
    bark: [0.36, 0.25, 0.17, 1],
  };
}

/** A blob of three overlapping arcs (one leaf cluster) as sub-paths. */
function blob(ctx: Ctx, x: number, y: number, r: number, a: number): void {
  for (let k = 0; k < 3; k++) {
    const ang = a + (k * TAU) / 3;
    const cx = x + Math.cos(ang) * r * 0.38;
    const cy = y + Math.sin(ang) * r * 0.3;
    ctx.moveTo(cx + r * 0.68, cy);
    ctx.arc(cx, cy, r * 0.68, 0, TAU);
  }
}

export function paintBroadleaf(ctx: Ctx, input: FineInput, kind: Broadleaf): void {
  const rng = new Rng(input.seed ^ 0x7ee5);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const pal = palette(rng, input, kind);
  const bottom = canopyBottom(input.mask);
  const foot = footOf(input.mask);
  const bx = b.x0 + foot.u * w;
  const by = b.y0 + foot.v * h - h * 0.02;
  const n = budget(b, 1.25, 14, 600);
  const r = Math.min(Math.sqrt((w * h * bottom * 0.75) / Math.max(n, 1)) * 1.05, w * 0.2, h * 0.2);
  // Pull clusters in so their blobs (and sway) stay inside the silhouette box.
  const kx = clamp(1 - (r * 1.3) / (w / 2), 0.4, 1);
  const ky = clamp(1 - (r * 1.3) / (h / 2), 0.4, 1);
  const mx = b.x0 + w / 2;
  const my = b.y0 + h / 2;
  const pts = scatter(rng, input, n, 0.6, (_u, v) => v < bottom).map(([x, y]): Pt => [mx + (x - mx) * kx, my + (y - my) * ky]);
  groundShadow(ctx, bx + w * 0.05, by, w * 0.38, h * 0.06);
  const cx = b.x0 + w * 0.5;
  const cy = b.y0 + h * bottom * 0.5;
  const tx = bx + (cx - bx) * 0.3;
  const ty = b.y0 + h * bottom * 0.62;
  // Back mass: the darkest leaves close the gaps.
  fillCss(ctx, pal.dark);
  ctx.beginPath();
  for (const [x, y] of pts) blob(ctx, x + sway(input, (y - b.y0) / h, 0.3), y + r * 0.15, r * 1.1, 0);
  ctx.fill();
  drawTrunk(ctx, rng, bx, by, tx, ty, clamp(w * 0.075, 2, 46), pal.bark);
  const ends = pts.filter((_, i) => i % Math.max(1, Math.floor(pts.length / 6)) === 0).slice(0, 7);
  drawBranches(ctx, tx, ty, ends, clamp(w * 0.022, 1, 14), pal.bark);
  // Front clusters, back (top) to front (bottom).
  const order = pts.map((p, i) => ({ p, i, d: rng.next() })).sort((a, c) => a.p[1] - c.p[1]);
  for (const { p, d } of order) {
    const x = p[0] + sway(input, (p[1] - b.y0) / h, 0.3 + d);
    const y = p[1];
    const lit = clamp(0.55 - ((x - cx) / w) * 0.9 - ((y - cy) / h) * 0.9 + (d - 0.5) * 0.35, 0, 1);
    const rr = r * (0.75 + d * 0.4);
    const body = mix(pal.dark, pal.leaf, 0.35 + lit * 0.65);
    fillCss(ctx, shade(body, 0.62));
    ctx.beginPath();
    blob(ctx, x + rr * 0.12, y + rr * 0.16, rr, d * TAU);
    ctx.fill();
    fillCss(ctx, body);
    ctx.beginPath();
    blob(ctx, x, y, rr * 0.92, d * TAU);
    // Small leaf tips around the rim.
    const tips = rr > 6 ? 4 : 2;
    for (let k = 0; k < tips; k++) {
      const ang = d * 9 + (k * TAU) / tips;
      const lx = x + Math.cos(ang) * rr * 0.95;
      const ly = y + Math.sin(ang) * rr * 0.8;
      ctx.moveTo(lx + rr * 0.3, ly);
      ctx.ellipse(lx, ly, rr * 0.3, rr * 0.14, ang, 0, TAU);
    }
    ctx.fill();
    if (lit > 0.35) {
      fillCss(ctx, mix(body, pal.light, 0.3 + lit * 0.5));
      ctx.beginPath();
      ctx.arc(x - rr * 0.25, y - rr * 0.28, rr * 0.42, 0, TAU);
      ctx.fill();
    }
    strokeCss(ctx, mix(pal.light, body, 0.4), Math.max(0.5, rr * 0.07));
    ctx.beginPath();
    ctx.arc(x, y, rr * 0.82, Math.PI * 1.05, Math.PI * 1.6);
    ctx.stroke();
    strokeCss(ctx, shade(pal.dark, 0.7), Math.max(0.5, rr * 0.06));
    ctx.beginPath();
    ctx.arc(x + rr * 0.05, y + rr * 0.05, rr * 0.9, Math.PI * 0.05, Math.PI * 0.6);
    ctx.stroke();
  }
  if (kind === 'blossom') blossoms(ctx, rng, input, pts, r);
  if (kind === 'fruit') fruits(ctx, rng, input, pts, r);
}

function blossoms(ctx: Ctx, rng: Rng, input: FineInput, pts: Pt[], r: number): void {
  const h = boxH(input.box);
  const pinks: Rgba[] = [[0.98, 0.72, 0.8, 1], [0.95, 0.55, 0.68, 1], [1, 0.9, 0.93, 1]];
  const pr = Math.max(0.8, r * 0.16);
  const b = input.box;
  for (const [gi, col] of pinks.entries()) {
    const g = ctx.createLinearGradient(b.x0, b.y0, b.x1, b.y1);
    g.addColorStop(0, css(mix(col, [1, 1, 1, 1], 0.35)));
    g.addColorStop(1, css(shade(col, 0.72)));
    ctx.fillStyle = g;
    ctx.beginPath();
    for (let i = gi; i < pts.length; i += 2) {
      const [px, py] = pts[i];
      for (let f = 0; f < 2; f++) {
        const x = px + rng.range(-r, r) * 0.7 + sway(input, (py - input.box.y0) / h, 0.3);
        const y = py + rng.range(-r, r) * 0.6;
        for (let k = 0; k < 5; k++) {
          const a = (k * TAU) / 5 + i;
          ctx.moveTo(x + Math.cos(a) * pr + pr * 0.7, y + Math.sin(a) * pr);
          ctx.arc(x + Math.cos(a) * pr, y + Math.sin(a) * pr, pr * 0.7, 0, TAU);
        }
      }
    }
    ctx.fill();
  }
  fillCss(ctx, [0.98, 0.84, 0.3, 1]);
  ctx.beginPath();
  for (let i = 0; i < pts.length; i += 3) {
    ctx.moveTo(pts[i][0] + pr * 0.45, pts[i][1]);
    ctx.arc(pts[i][0], pts[i][1], pr * 0.45, 0, TAU);
  }
  ctx.fill();
}

function fruits(ctx: Ctx, rng: Rng, input: FineInput, pts: Pt[], r: number): void {
  const fr = Math.max(1, r * 0.22);
  const hue = rng.range(0.0, 0.1);
  fillCss(ctx, hsv(hue, 0.85, 0.85));
  ctx.beginPath();
  const picks = pts.filter((_, i) => i % 3 === 0);
  for (const [x, y] of picks) {
    const fx = x + sway(input, (y - input.box.y0) / boxH(input.box), 0.3) + r * 0.2;
    ctx.moveTo(fx + fr, y + r * 0.3);
    ctx.arc(fx, y + r * 0.3, fr, 0, TAU);
  }
  ctx.fill();
  fillCss(ctx, [1, 0.95, 0.8, 0.8]);
  ctx.beginPath();
  for (const [x, y] of picks) {
    const fx = x + sway(input, (y - input.box.y0) / boxH(input.box), 0.3) + r * 0.2 - fr * 0.35;
    ctx.moveTo(fx + fr * 0.3, y + r * 0.3 - fr * 0.35);
    ctx.arc(fx, y + r * 0.3 - fr * 0.35, fr * 0.3, 0, TAU);
  }
  ctx.fill();
}
