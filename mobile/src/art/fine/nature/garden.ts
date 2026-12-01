// Garden plants: potted flowers (盆花), sunflowers (向日葵), vegetable rows (菜地).

import { css, hsv, shade, type Rgba } from '../../color';
import { Rng } from '../../noise';
import type { FineInput } from '../types';
import {
  boxH, boxW, clamp, clipSilhouette, fillCss, groundShadow, hinted, silhouetteLoops, strokeCss, TAU, type Ctx, type Pt,
} from './shape';
import { paintMeadow, petalsAt } from './plants';

export function paintPotted(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0x9071);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const cx = b.x0 + w * 0.5;
  const pw = w * 0.36;
  const ph = h * 0.32;
  const top = b.y1 - ph - h * 0.04;
  groundShadow(ctx, cx + pw * 0.15, b.y1 - h * 0.04, pw * 1.1, h * 0.05, 0.3);
  paintMeadow(ctx, { ...input, box: { x0: b.x0 + w * 0.08, y0: b.y0, x1: b.x1 - w * 0.08, y1: top + ph * 0.1 }, mask: undefined, name: '花' }, true);
  const porcelain = rng.next() < 0.5;
  const glaze: Rgba = porcelain ? [0.86, 0.88, 0.9, 1] : [0.66, 0.36, 0.22, 1];
  const g = ctx.createLinearGradient(cx - pw, 0, cx + pw, 0);
  g.addColorStop(0, css(shade(glaze, 1.25)));
  g.addColorStop(0.45, css(glaze));
  g.addColorStop(1, css(shade(glaze, 0.45)));
  ctx.fillStyle = g;
  ctx.beginPath();
  ctx.moveTo(cx - pw, top);
  ctx.bezierCurveTo(cx - pw * 1.05, top + ph * 0.6, cx - pw * 0.7, top + ph, cx - pw * 0.55, top + ph);
  ctx.lineTo(cx + pw * 0.55, top + ph);
  ctx.bezierCurveTo(cx + pw * 0.7, top + ph, cx + pw * 1.05, top + ph * 0.6, cx + pw, top);
  ctx.closePath();
  ctx.fill();
  strokeCss(ctx, shade(glaze, 0.3), Math.max(0.6, pw * 0.03));
  ctx.stroke();
  if (porcelain) {
    strokeCss(ctx, [0.2, 0.32, 0.62, 0.85], Math.max(0.6, pw * 0.03));
    ctx.beginPath();
    for (let i = 0; i < 4; i++) {
      const x = cx - pw * 0.6 + i * pw * 0.4;
      ctx.moveTo(x, top + ph * 0.4);
      ctx.bezierCurveTo(x + pw * 0.1, top + ph * 0.2, x + pw * 0.25, top + ph * 0.6, x + pw * 0.35, top + ph * 0.4);
    }
    ctx.stroke();
  }
  fillCss(ctx, shade(glaze, 1.1));
  ctx.beginPath();
  ctx.ellipse(cx, top, pw * 1.02, Math.max(1, ph * 0.12), 0, 0, TAU);
  ctx.fill();
}

export function paintSunflower(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0x5a17);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const count = clamp(Math.round(w / Math.max(h * 0.5, 1)), 1, 6);
  groundShadow(ctx, b.x0 + w * 0.52, b.y1 - h * 0.04, w * 0.45, h * 0.05, 0.25);
  for (let i = 0; i < count; i++) {
    const x = b.x0 + w * ((i + 0.5) / count) + rng.range(-0.05, 0.05) * w;
    const r = Math.min(w / count, h) * rng.range(0.2, 0.28);
    const hy = b.y0 + r * 1.2 + rng.next() * h * 0.12;
    const s = Math.sin(input.frame * 0.6 + i) * r * 0.06;
    strokeCss(ctx, [0.3, 0.5, 0.2, 1], Math.max(1, r * 0.12));
    ctx.beginPath();
    ctx.moveTo(x, b.y1 - h * 0.04);
    ctx.quadraticCurveTo(x + r * 0.2, (hy + b.y1) / 2, x + s, hy);
    ctx.stroke();
    fillCss(ctx, [0.32, 0.56, 0.22, 1]);
    ctx.beginPath();
    for (const side of [-1, 1]) {
      const ly = hy + (b.y1 - hy) * (side < 0 ? 0.45 : 0.62);
      ctx.moveTo(x, ly);
      ctx.bezierCurveTo(x + side * r * 0.5, ly - r * 0.5, x + side * r * 1.3, ly - r * 0.2, x + side * r * 1.2, ly + r * 0.15);
      ctx.bezierCurveTo(x + side * r * 0.9, ly + r * 0.35, x + side * r * 0.3, ly + r * 0.2, x, ly);
    }
    ctx.fill();
    for (const [k, col] of [[1.05, '#d98d12'], [0.95, '#f6c73a']] as const) {
      ctx.fillStyle = col;
      ctx.beginPath();
      petalsAt(ctx, x + s, hy, r * 1.25 * k, 18, i * 0.3 + (k > 1 ? 0.17 : 0));
      ctx.fill();
    }
    const cg = ctx.createRadialGradient(x + s - r * 0.15, hy - r * 0.15, 0, x + s, hy, r * 0.5);
    cg.addColorStop(0, '#8a5a24');
    cg.addColorStop(1, '#3e2410');
    ctx.fillStyle = cg;
    ctx.beginPath();
    ctx.arc(x + s, hy, r * 0.5, 0, TAU);
    ctx.fill();
  }
}

export function paintField(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0xf1e1);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const loops = silhouetteLoops(input.mask, b);
  if (!loops.length) return;
  ctx.save();
  clipSilhouette(ctx, input, loops);
  const soil = ctx.createLinearGradient(b.x0, b.y0, b.x1, b.y1);
  soil.addColorStop(0, '#9a7650');
  soil.addColorStop(1, '#5c4128');
  ctx.fillStyle = soil;
  ctx.fillRect(b.x0, b.y0, w, h);
  const rows = clamp(Math.round((w + h) / 26), 3, 40);
  const step = (w + h) / rows;
  const leaf = hinted(hsv(rng.range(0.24, 0.32), 0.6, 0.6), input.color, 0.2);
  const plants: Pt[] = [];
  for (let i = 0; i <= rows; i++) {
    const d = -h + i * step; // row line: x - 2y = d (runs to the lower right)
    strokeCss(ctx, [0.18, 0.12, 0.07, 0.9], Math.max(1, step * 0.2));
    ctx.beginPath();
    ctx.moveTo(b.x0 + d, b.y0);
    ctx.lineTo(b.x0 + d + h * 2, b.y1);
    ctx.stroke();
    strokeCss(ctx, [0.76, 0.6, 0.42, 0.7], Math.max(0.6, step * 0.08));
    ctx.beginPath();
    ctx.moveTo(b.x0 + d + step * 0.35, b.y0);
    ctx.lineTo(b.x0 + d + step * 0.35 + h * 2, b.y1);
    ctx.stroke();
    for (let t = 0; t < 1; t += clamp(step / (Math.hypot(h * 2, h) || 1) * 0.9, 0.02, 0.5)) {
      plants.push([b.x0 + d + step * 0.55 + h * 2 * t + rng.range(-1, 1), b.y0 + h * t]);
    }
  }
  const pr = step * 0.32;
  fillCss(ctx, [0.16, 0.12, 0.06, 0.6]);
  ctx.beginPath();
  for (const [x, y] of plants.slice(0, 800)) {
    ctx.moveTo(x + pr * 1.3, y + pr * 0.35);
    ctx.ellipse(x + pr * 0.3, y + pr * 0.35, pr, pr * 0.5, 0, 0, TAU);
  }
  ctx.fill();
  for (const [k, tone] of [[1, 0.55], [0.8, 1], [0.4, 1.3]] as const) {
    fillCss(ctx, shade(leaf, tone));
    ctx.beginPath();
    for (const [x, y] of plants.slice(0, 800)) {
      ctx.moveTo(x - pr * (1 - k) * 0.3 + pr * k, y - pr * (1 - k) * 0.4);
      ctx.ellipse(x - pr * (1 - k) * 0.3, y - pr * (1 - k) * 0.4, pr * k, pr * k * 0.7, 0, 0, TAU);
    }
    ctx.fill();
  }
  ctx.restore();
}
