// Bamboo clumps (竹: segmented stalks, slim leaf fans) and fallen logs (倒树).

import { css, hsv, mix, shade } from '../../color';
import { Rng } from '../../noise';
import type { FineInput } from '../types';
import { boxH, boxW, budget, clamp, fillCss, groundShadow, hinted, strokeCss, topAt, TAU, type Ctx } from './shape';
import { sway } from './trees';
import { BARK, base } from './tree_species';

export function paintBamboo(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0xba3b);
  const { b, w, h, by } = base(input);
  const green = hinted(hsv(rng.range(0.24, 0.32), 0.55, 0.62), input.color, 0.25);
  groundShadow(ctx, b.x0 + w * 0.55, by, w * 0.42, h * 0.05);
  const stalks = clamp(Math.round(w / 12), 3, 16);
  const sw = clamp(w * 0.028, 1.5, 10);
  const leafBudget = budget(b, 1.2, 20, 700);
  const leaves: [number, number, number, number][] = [];
  for (let i = 0; i < stalks; i++) {
    const u = 0.12 + (0.76 * (i + rng.range(0.2, 0.8))) / stalks;
    const top = b.y0 + h * Math.max(topAt(input.mask, u), 0.02);
    const x0 = b.x0 + u * w;
    const lean = (u - 0.5) * w * 0.18 + sway(input, 0, i) * 2;
    const tone = clamp(1.15 - ((u * 0.6 + i / stalks * 0.4)) * 0.6, 0.6, 1.2);
    const nodes = clamp(Math.round((by - top) / (sw * 5)), 3, 30);
    for (let k = 0; k < nodes; k++) {
      const t0 = k / nodes;
      const t1 = (k + 1) / nodes;
      const xa = x0 + lean * t0 * t0;
      const xb = x0 + lean * t1 * t1;
      const ya = by - (by - top) * t0;
      const yb = by - (by - top) * t1;
      const ww = sw * (1 - t0 * 0.45);
      const g = ctx.createLinearGradient(xa - ww, 0, xa + ww, 0);
      g.addColorStop(0, css(shade(green, tone * 1.3)));
      g.addColorStop(0.5, css(shade(green, tone)));
      g.addColorStop(1, css(shade(green, tone * 0.5)));
      ctx.fillStyle = g;
      ctx.beginPath();
      ctx.moveTo(xa - ww / 2, ya);
      ctx.lineTo(xb - ww / 2, yb);
      ctx.lineTo(xb + ww / 2, yb);
      ctx.lineTo(xa + ww / 2, ya);
      ctx.closePath();
      ctx.fill();
      strokeCss(ctx, shade(green, 0.35), Math.max(0.6, ww * 0.18));
      ctx.beginPath();
      ctx.moveTo(xb - ww * 0.6, yb);
      ctx.lineTo(xb + ww * 0.6, yb);
      ctx.stroke();
      if (t0 > 0.35) leaves.push([xb, yb, tone, i]);
    }
  }
  const per = Math.max(1, Math.round(leafBudget / Math.max(leaves.length, 1)));
  const ll = clamp(w * 0.07, 4, 46);
  for (const [x, y, tone, i] of leaves) {
    fillCss(ctx, mix(shade(green, tone * 0.85), [0.9, 1, 0.6, 1], rng.range(0, 0.2)));
    ctx.beginPath();
    for (let k = 0; k < Math.min(per, 5); k++) {
      const a = (i % 2 ? Math.PI * 0.15 : Math.PI * 0.85) + rng.range(-0.6, 0.6) + sway(input, 0, i) * 0.02;
      const len = ll * rng.range(0.6, 1.1);
      const ex = x + Math.cos(a) * len;
      const ey = y + Math.sin(a) * len * 0.6 + len * 0.15;
      const nx = -Math.sin(a) * len * 0.12;
      const ny = Math.cos(a) * len * 0.12;
      ctx.moveTo(x, y);
      ctx.quadraticCurveTo((x + ex) / 2 + nx, (y + ey) / 2 + ny, ex, ey);
      ctx.quadraticCurveTo((x + ex) / 2 - nx, (y + ey) / 2 - ny, x, y);
    }
    ctx.fill();
  }
}

export function paintFallenTree(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0xfa11);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const bark = hinted(BARK, input.color, 0.25);
  const cy = b.y0 + h * 0.62;
  const r = clamp(h * 0.16, 2, 60);
  const xa = b.x0 + w * 0.1;
  const xb = b.x0 + w * 0.88;
  groundShadow(ctx, (xa + xb) / 2 + w * 0.03, cy + r, (xb - xa) * 0.55, r * 0.6);
  const g = ctx.createLinearGradient(0, cy - r, 0, cy + r);
  g.addColorStop(0, css(shade(bark, 1.4)));
  g.addColorStop(0.4, css(bark));
  g.addColorStop(1, css(shade(bark, 0.4)));
  ctx.fillStyle = g;
  ctx.beginPath();
  ctx.moveTo(xa, cy - r);
  ctx.lineTo(xb, cy - r * 0.8);
  ctx.ellipse(xb, cy + r * 0.1, r * 0.35, r * 0.9, 0, -Math.PI / 2, Math.PI / 2);
  ctx.lineTo(xa, cy + r);
  ctx.closePath();
  ctx.fill();
  strokeCss(ctx, shade(bark, 0.4), Math.max(0.6, r * 0.06));
  ctx.stroke();
  ctx.beginPath();
  for (let i = 0; i < clamp(Math.round(w / 10), 3, 40); i++) {
    const x = rng.range(xa, xb);
    const y = cy + rng.range(-0.7, 0.7) * r;
    ctx.moveTo(x, y);
    ctx.lineTo(x + rng.range(0.1, 0.25) * w, y + rng.range(-0.1, 0.1) * r);
  }
  ctx.stroke();
  const endG = ctx.createRadialGradient(xa, cy, 0, xa, cy, r);
  endG.addColorStop(0, '#d9b98a');
  endG.addColorStop(1, '#8a6a46');
  ctx.fillStyle = endG;
  ctx.beginPath();
  ctx.ellipse(xa, cy, r * 0.4, r, 0, 0, TAU);
  ctx.fill();
  strokeCss(ctx, [0.45, 0.32, 0.2, 0.8], Math.max(0.5, r * 0.04));
  for (let k = 1; k < 4; k++) {
    ctx.beginPath();
    ctx.ellipse(xa, cy, (r * 0.4 * k) / 4, (r * k) / 4, 0, 0, TAU);
    ctx.stroke();
  }
  fillCss(ctx, hsv(0.27, 0.5, 0.45));
  ctx.beginPath();
  for (let i = 0; i < clamp(Math.round(w / 14), 3, 30); i++) {
    const x = rng.range(xa, xb);
    const y = cy - r * rng.range(0.6, 1.05);
    ctx.moveTo(x + r * 0.3, y);
    ctx.ellipse(x, y, r * rng.range(0.15, 0.35), r * 0.12, 0, 0, TAU);
  }
  ctx.fill();
}
