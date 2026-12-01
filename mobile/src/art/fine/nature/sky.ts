// Translucent air: clouds (layered soft puffs), fog (long low banks), smoke
// (puffs rising and fading with the frame) and cast shadows (soft dark shape
// following the silhouette).

import { alpha, css, mix, type Rgba } from '../../color';
import { Rng } from '../../noise';
import type { FineInput } from '../types';
import { boxH, boxW, budget, clamp, hinted, occ, scatter, TAU, type Ctx } from './shape';

export function paintAir(ctx: Ctx, input: FineInput): void {
  if (/阴影/.test(input.name)) return paintShadow(ctx, input);
  if (/烟/.test(input.name)) return paintSmoke(ctx, input);
  if (/雾/.test(input.name)) return paintFog(ctx, input);
  paintCloud(ctx, input);
}

function puff(ctx: Ctx, x: number, y: number, r: number, inner: Rgba, a: number): void {
  const g = ctx.createRadialGradient(x - r * 0.25, y - r * 0.3, r * 0.05, x, y, r);
  g.addColorStop(0, css(alpha(inner, a)));
  g.addColorStop(0.6, css(alpha(inner, a * 0.7)));
  g.addColorStop(1, css(alpha(inner, 0)));
  ctx.fillStyle = g;
  ctx.beginPath();
  ctx.arc(x, y, r, 0, TAU);
  ctx.fill();
}

function paintCloud(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0xc10d);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const white = hinted([0.98, 0.98, 1, 1], input.color, 0.15);
  const belly = mix(white, [0.55, 0.62, 0.78, 1], 0.55);
  const n = budget(b, 0.12, 6, 90);
  const r = clamp(Math.min(Math.sqrt((w * h) / Math.max(n, 1)) * 0.95, w * 0.22, h * 0.3), 1.5, 160);
  const pts = scatter(rng, input, n, 0.45).map(([x, y]): [number, number] => [
    clamp(x, b.x0 + r * 1.1, b.x1 - r * 1.1),
    clamp(y, b.y0 + r * 1.1, b.y1 - r * 1.3),
  ]);
  const drift = Math.sin(input.frame * 0.15) * w * 0.01;
  // Shadowed belly first (offset down-right), then the lit body, then highlights.
  for (const [x, y] of pts) puff(ctx, x + r * 0.15 + drift, y + r * 0.25, r * rng.range(0.9, 1.2), belly, 0.5);
  for (const [x, y] of pts) puff(ctx, x + drift, y, r * rng.range(0.8, 1.1), white, 0.8);
  for (const [x, y] of pts.filter((p) => occ(input.mask, (p[0] - b.x0) / w, (p[1] - b.y0) / h - 0.12) > 0.4).slice(0, 30)) {
    puff(ctx, x - r * 0.2 + drift, y - r * 0.25, r * 0.5, [1, 1, 1, 1], 0.6);
  }
}

function paintFog(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0xf06);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const tint = hinted([0.9, 0.93, 0.95, 1], input.color, 0.25);
  const n = budget(b, 0.05, 4, 50);
  const pts = scatter(rng, input, n, 0.35);
  for (const [x, y] of pts) {
    const rx = w * rng.range(0.18, 0.4);
    const ry = Math.max(2, h * rng.range(0.1, 0.25));
    const cx = x + Math.sin(input.frame * 0.1 + x) * w * 0.02;
    const g = ctx.createRadialGradient(cx, y, 0, cx, y, rx);
    g.addColorStop(0, css(alpha(tint, 0.34)));
    g.addColorStop(1, css(alpha(tint, 0)));
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.ellipse(cx, y, rx, ry, 0, 0, TAU);
    ctx.fill();
  }
}

function paintSmoke(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0x5307);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const grey = hinted([0.6, 0.6, 0.62, 1], input.color, 0.3);
  const n = clamp(Math.round(h / Math.max(w * 0.25, 4)) + 4, 5, 28);
  const cx = b.x0 + w * 0.5;
  for (let i = 0; i < n; i++) {
    // Each puff cycles from the base to the top: t rises with the frame.
    const t = (i / n + input.frame * 0.06) % 1;
    const r = Math.min(w * (0.12 + t * 0.26), w * 0.36, h * 0.3);
    const y = clamp(b.y1 - h * (0.12 + t * 0.78), b.y0 + r, b.y1 - r);
    const x = clamp(cx + Math.sin(t * 5 + i) * w * 0.14 * t + rng.range(-0.05, 0.05) * w, b.x0 + r, b.x1 - r);
    puff(ctx, x, y, r, mix(grey, [0.9, 0.9, 0.92, 1], t), 0.5 * (1 - t) + 0.05);
  }
}

function paintShadow(ctx: Ctx, input: FineInput): void {
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const r = Math.max(w, h) / 16 * 1.15;
  // Soft shape: overlapping radial blobs at occupied cells.
  for (let row = 0; row < 16; row++) {
    for (let col = 0; col < 16; col++) {
      const c = occ(input.mask, (col + 0.5) / 16, (row + 0.5) / 16);
      if (c < 0.5) continue;
      const x = b.x0 + ((col + 0.5) * w) / 16;
      const y = b.y0 + ((row + 0.5) * h) / 16;
      const rx = (w / 16) * 1.2;
      const ry = (h / 16) * 1.2;
      const g = ctx.createRadialGradient(x, y, 0, x, y, Math.max(rx, ry, r * 0.3));
      g.addColorStop(0, 'rgba(10,12,18,0.16)');
      g.addColorStop(1, 'rgba(10,12,18,0)');
      ctx.fillStyle = g;
      ctx.beginPath();
      ctx.ellipse(x, y, rx, ry, 0, 0, TAU);
      ctx.fill();
    }
  }
}
