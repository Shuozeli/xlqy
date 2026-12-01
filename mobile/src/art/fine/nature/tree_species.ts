// Tree species with their own build: conifer tiers (松 柏 杉), willow
// strands (柳) and bare dead trees (枯).

import { css, hsv, mix, shade, type Rgba } from '../../color';
import { Rng } from '../../noise';
import type { FineInput } from '../types';
import {
  boxH, boxW, budget, clamp, fillCss, footOf, groundShadow, hinted, occ, scatter, strokeCss, topAt, TAU, type Ctx,
} from './shape';
import { canopyBottom, drawTrunk, sway } from './trees';

export const BARK: Rgba = [0.38, 0.27, 0.19, 1];

/** Left / right extent (0..1) of the silhouette's row at `v`. */
function rowSpan(mask: Uint8Array | undefined, v: number): [number, number] {
  let l = 1;
  let r = 0;
  for (let u = 0; u <= 1; u += 1 / 32) {
    if (occ(mask, u, v) > 0.5) {
      l = Math.min(l, u);
      r = Math.max(r, u);
    }
  }
  return r > l ? [l, r] : [0.45, 0.55];
}

export function base(input: FineInput) {
  const b = input.box;
  const foot = footOf(input.mask);
  return { b, w: boxW(b), h: boxH(b), bx: b.x0 + boxW(b) * foot.u, by: b.y0 + boxH(b) * foot.v - boxH(b) * 0.02, top: topAt(input.mask, foot.u) };
}

export function paintConifer(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0xc0f1);
  const { b, w, h, bx, by, top } = base(input);
  const cypress = /柏|杉/.test(input.name);
  const leaf = hinted(hsv(rng.range(0.3, 0.38), 0.55, cypress ? 0.42 : 0.38), input.color, 0.25);
  const bottom = Math.min(canopyBottom(input.mask), 0.92);
  groundShadow(ctx, bx + w * 0.06, by, w * 0.34, h * 0.05);
  const ty = b.y0 + h * top;
  drawTrunk(ctx, rng, bx, by, bx, ty + h * 0.15, clamp(w * 0.07, 2, 36), BARK);
  const tiers = clamp(Math.round(h / (cypress ? 12 : 16)), 4, cypress ? 22 : 14);
  const needleBudget = budget(b, 2.5, 30, 1600);
  const perTier = Math.ceil(needleBudget / tiers);
  for (let k = tiers - 1; k >= 0; k--) {
    const t = (k + 1) / tiers;
    const v = top + (bottom - top) * t;
    const [l, r] = rowSpan(input.mask, Math.min(v, 0.97));
    const y = b.y0 + v * h;
    const th = ((bottom - top) * h) / tiers;
    const s = sway(input, v, 0.5);
    const cx = bx + s * 0.6;
    const lx = b.x0 + l * w + s + (cypress ? w * 0.04 : 0);
    const rx = b.x0 + r * w + s - (cypress ? w * 0.04 : 0);
    const droop = th * (cypress ? 0.25 : 0.55);
    const lit = 1 - t * 0.35;
    const g = ctx.createLinearGradient(lx, y - th, rx, y + droop);
    g.addColorStop(0, css(mix(shade(leaf, 1.15 * lit), [1, 0.95, 0.6, 1], 0.15)));
    g.addColorStop(0.55, css(shade(leaf, 0.85 * lit)));
    g.addColorStop(1, css(shade(leaf, 0.45)));
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.moveTo(cx, y - th * (cypress ? 1.6 : 1.3));
    ctx.quadraticCurveTo(cx - (cx - lx) * 0.5, y - th * 0.4, lx, y + droop);
    const bumps = clamp(Math.round((rx - lx) / Math.max(4, th * 0.6)), 3, 14);
    for (let i = 1; i <= bumps; i++) {
      const x = lx + ((rx - lx) * i) / bumps;
      const yy = y + droop * (1 - Math.abs((i / bumps) * 2 - 1) * 0.3);
      ctx.quadraticCurveTo(x - (rx - lx) / bumps / 2, yy + th * 0.35, x, yy);
    }
    ctx.quadraticCurveTo(cx + (rx - cx) * 0.5, y - th * 0.4, cx, y - th * (cypress ? 1.6 : 1.3));
    ctx.fill();
    strokeCss(ctx, shade(leaf, 0.3), Math.max(0.5, th * 0.05));
    ctx.stroke();
    // Needles: dark strokes hanging from the tier, light ones on its lit side.
    strokeCss(ctx, shade(leaf, 0.35), Math.max(0.5, th * 0.04));
    ctx.beginPath();
    for (let i = 0; i < perTier / 2; i++) {
      const x = rng.range(lx, rx);
      const yy = y + droop * 0.7 + rng.range(-th * 0.5, th * 0.15);
      ctx.moveTo(x, yy);
      ctx.lineTo(x + rng.range(-0.3, 0.3) * th, yy + rng.range(0.25, 0.6) * th);
    }
    ctx.stroke();
    strokeCss(ctx, mix(leaf, [0.95, 1, 0.7, 1], 0.45), Math.max(0.5, th * 0.035));
    ctx.beginPath();
    for (let i = 0; i < perTier / 2; i++) {
      const x = rng.range(lx, cx + (rx - cx) * 0.2);
      const yy = y - rng.range(0, th * 0.9);
      ctx.moveTo(x, yy);
      ctx.lineTo(x - rng.range(0.15, 0.45) * th, yy + rng.range(0.1, 0.3) * th);
    }
    ctx.stroke();
  }
}

export function paintWillow(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0x3111);
  const { b, w, h, bx, by } = base(input);
  const leaf = hinted(hsv(rng.range(0.22, 0.28), 0.55, 0.6), input.color, 0.25);
  groundShadow(ctx, bx + w * 0.05, by, w * 0.36, h * 0.05);
  const ty = b.y0 + h * 0.3;
  drawTrunk(ctx, rng, bx, by, bx + w * 0.05, ty, clamp(w * 0.08, 2, 40), BARK);
  const crown = scatter(rng, input, budget(b, 0.15, 6, 80), 0.6, (_u, v) => v < 0.35);
  fillCss(ctx, shade(leaf, 0.5));
  ctx.beginPath();
  const cr = Math.max(2, w * 0.06);
  for (const [x, y] of crown) {
    ctx.moveTo(x + cr, y);
    ctx.arc(x, y, cr, 0, TAU);
  }
  ctx.fill();
  const strands = budget(b, 0.3, 10, 150);
  const starts = scatter(rng, input, strands, 0.5, (_u, v) => v < 0.4);
  const lw = Math.max(0.5, w * 0.004);
  const lr = Math.max(1, w * 0.012);
  for (let i = 0; i < starts.length; i++) {
    const [sx, sy] = starts[i];
    const u = (sx - b.x0) / w;
    const len = (b.y0 + h * 0.92 - sy) * rng.range(0.45, 1);
    const ex = sx + sway(input, 0, i * 0.37) * 2.5 + (u - 0.5) * w * 0.08;
    const ey = sy + len;
    const col = mix(shade(leaf, 0.6), mix(leaf, [1, 1, 0.7, 1], 0.3), clamp(1 - u + rng.range(-0.3, 0.3), 0, 1));
    strokeCss(ctx, shade(col, 0.6), lw);
    ctx.beginPath();
    ctx.moveTo(sx, sy);
    ctx.quadraticCurveTo(sx + (u - 0.5) * w * 0.12, sy + len * 0.4, ex, ey);
    ctx.stroke();
    fillCss(ctx, col);
    ctx.beginPath();
    const leaves = clamp(Math.round(len / (lr * 2.2)), 3, 40);
    for (let k = 1; k <= leaves; k++) {
      const t = k / leaves;
      const qx = (1 - t) * (1 - t) * sx + 2 * (1 - t) * t * (sx + (u - 0.5) * w * 0.12) + t * t * ex;
      const qy = (1 - t) * (1 - t) * sy + 2 * (1 - t) * t * (sy + len * 0.4) + t * t * ey;
      const side = k % 2 ? 1 : -1;
      ctx.moveTo(qx + side * lr * 0.6 + lr, qy);
      ctx.ellipse(qx + side * lr * 0.6, qy, lr, lr * 0.35, Math.PI / 2 + side * 0.6, 0, TAU);
    }
    ctx.fill();
  }
}

export function paintDeadTree(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0xdead);
  const { b, w, h, bx, by, top } = base(input);
  const wood = hinted([0.42, 0.36, 0.3, 1], input.color, 0.3);
  groundShadow(ctx, bx + w * 0.05, by, w * 0.3, h * 0.05);
  const depth = clamp(Math.round(Math.log2(h / 8)), 3, 7);
  ctx.lineCap = 'round';
  const grow = (x: number, y: number, a: number, len: number, wd: number, d: number) => {
    const ex = x + Math.cos(a) * len;
    const ey = y + Math.sin(a) * len;
    const mx = (x + ex) / 2 + rng.range(-0.15, 0.15) * len;
    const my = (y + ey) / 2;
    for (const [k, col, off] of [[1, shade(wood, 0.55), 0], [0.45, shade(wood, 1.35), -0.25]] as const) {
      strokeCss(ctx, col, Math.max(0.5, wd * k));
      ctx.beginPath();
      ctx.moveTo(x + wd * off, y);
      ctx.quadraticCurveTo(mx + wd * off, my, ex + wd * off * 0.6, ey);
      ctx.stroke();
    }
    if (d <= 0) return;
    const kids = rng.next() < 0.4 ? 3 : 2;
    for (let k = 0; k < kids; k++) {
      const na = a + rng.range(-0.75, 0.75) + (k - (kids - 1) / 2) * 0.35;
      const u = (ex - b.x0) / w;
      const bias = u < 0.1 ? 0.3 : u > 0.9 ? -0.3 : 0;
      grow(ex, ey, na + bias, len * rng.range(0.6, 0.8), wd * 0.62, d - 1);
    }
  };
  grow(bx, by, -Math.PI / 2 + rng.range(-0.1, 0.1), (by - (b.y0 + h * top)) * 0.36, clamp(w * 0.07, 2, 34), depth);
}
