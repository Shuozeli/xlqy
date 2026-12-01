// Low plants: grass tufts, wild / big flowers, reeds and lotus; garden
// plants (potted flowers, sunflowers, vegetable rows) are in garden.ts.

import { hsv, mix, shade, type Rgba } from '../../color';
import { Rng } from '../../noise';
import type { FineInput } from '../types';
import { boxH, boxW, budget, clamp, fillCss, groundShadow, hinted, scatter, strokeCss, TAU, type Ctx } from './shape';
import { paintField, paintPotted, paintSunflower } from './garden';

export function paintPlant(ctx: Ctx, input: FineInput): void {
  const n = input.name;
  if (/盆/.test(n)) return paintPotted(ctx, input);
  if (/向日葵/.test(n)) return paintSunflower(ctx, input);
  if (/菜地|菜/.test(n)) return paintField(ctx, input);
  if (/芦苇/.test(n)) return paintReeds(ctx, input);
  if (/荷/.test(n)) return paintLotus(ctx, input);
  paintMeadow(ctx, input, /花/.test(n));
}

const grassOf = (input: FineInput, rng: Rng): Rgba => hinted(hsv(rng.range(0.22, 0.31), 0.6, 0.55), input.color, 0.3);

/** One tuft of tapered, curving blades from (x, y). */
export function tuft(ctx: Ctx, rng: Rng, x: number, y: number, size: number, blades: number, sway: number): void {
  for (let i = 0; i < blades; i++) {
    const a = ((i + 0.5) / blades - 0.5) * 1.6 + rng.range(-0.2, 0.2);
    const len = size * rng.range(0.55, 1);
    const tx = x + Math.sin(a) * len * 0.8 + sway;
    const ty = y - Math.cos(a) * len;
    const bw = Math.max(0.5, size * 0.07);
    ctx.moveTo(x - bw, y);
    ctx.quadraticCurveTo(x + (tx - x) * 0.3 - bw, y - len * 0.6, tx, ty);
    ctx.quadraticCurveTo(x + (tx - x) * 0.3 + bw, y - len * 0.55, x + bw, y);
  }
}

/** A flower head of `petals` rotated ellipses as sub-paths. */
export function petalsAt(ctx: Ctx, x: number, y: number, r: number, petals: number, turn: number): void {
  for (let k = 0; k < petals; k++) {
    const a = turn + (k * TAU) / petals;
    const px = x + Math.cos(a) * r * 0.55;
    const py = y + Math.sin(a) * r * 0.42;
    ctx.moveTo(px + r * 0.5, py);
    ctx.ellipse(px, py, r * 0.5, r * 0.26, a, 0, TAU);
  }
}

export function paintMeadow(ctx: Ctx, input: FineInput, flowers: boolean): void {
  const rng = new Rng(input.seed ^ 0x6a55);
  const b = input.box;
  const h = boxH(b);
  const grass = grassOf(input, rng);
  const n = budget(b, 0.5, 6, 400);
  const size = clamp(Math.min(h * 0.45, Math.sqrt((boxW(b) * h) / Math.max(n, 1)) * 1.6), 3, 70);
  // Bases low enough that blades (and flower heads) stay inside the box.
  const reach = Math.min(0.9, (size * (flowers ? 1.15 : 0.95)) / h);
  const pts = scatter(rng, input, n, 0.5, (_u, v) => v > reach).sort((p, q) => p[1] - q[1]);
  groundShadow(ctx, b.x0 + boxW(b) * 0.52, b.y1 - h * 0.08, boxW(b) * 0.45, h * 0.12, 0.2);
  for (const [x, y] of pts) {
    const lit = clamp(1.1 - ((x - b.x0) / boxW(b)) * 0.4 - ((y - b.y0) / h) * 0.2, 0.6, 1.15);
    const s = Math.sin(input.frame * 0.8 + x * 0.05) * size * 0.06;
    fillCss(ctx, shade(grass, 0.55 * lit));
    ctx.beginPath();
    tuft(ctx, rng, x + size * 0.06, y, size, 4, s);
    ctx.fill();
    fillCss(ctx, mix(shade(grass, lit), [1, 1, 0.6, 1], rng.range(0, 0.25)));
    ctx.beginPath();
    tuft(ctx, rng, x, y, size * 0.85, 5, s);
    ctx.fill();
  }
  if (!flowers) return;
  const big = /大花/.test(input.name);
  const hue0 = rng.next();
  const fr = clamp(size * (big ? 0.55 : 0.28), 1.5, 40);
  const heads = pts.filter((_, i) => i % (big ? 4 : 2) === 0);
  for (let group = 0; group < 3; group++) {
    let petal = hsv(hue0 + group * 0.12 + (group === 2 ? 0.45 : 0), group === 1 ? 0.35 : 0.65, 0.95);
    petal = hinted(petal, input.color, 0.15);
    const mine = heads.filter((_, i) => i % 3 === group);
    strokeCss(ctx, shade(grass, 0.6), Math.max(0.5, fr * 0.12));
    ctx.beginPath();
    for (const [x, y] of mine) {
      ctx.moveTo(x, y);
      ctx.quadraticCurveTo(x + fr * 0.2, y - size * 0.4, x + fr * 0.1, y - size * 0.75);
    }
    ctx.stroke();
    fillCss(ctx, shade(petal, 0.7));
    ctx.beginPath();
    for (const [x, y] of mine) petalsAt(ctx, x + fr * 0.18, y - size * 0.75 + fr * 0.1, fr, big ? 8 : 5, x);
    ctx.fill();
    fillCss(ctx, petal);
    ctx.beginPath();
    for (const [x, y] of mine) petalsAt(ctx, x + fr * 0.1, y - size * 0.75, fr * 0.9, big ? 8 : 5, x);
    ctx.fill();
  }
  fillCss(ctx, [0.98, 0.78, 0.22, 1]);
  ctx.beginPath();
  for (const [x, y] of heads) {
    ctx.moveTo(x + fr * 0.1 + fr * 0.22, y - size * 0.75);
    ctx.arc(x + fr * 0.1, y - size * 0.75, fr * 0.22, 0, TAU);
  }
  ctx.fill();
}

function paintReeds(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0x2eed);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const stem = hinted([0.55, 0.6, 0.35, 1], input.color, 0.3);
  const n = budget(b, 0.2, 5, 160);
  const bases = scatter(rng, input, n, 0.5, (_u, v) => v > 0.6).sort((p, q) => p[1] - q[1]);
  groundShadow(ctx, b.x0 + w * 0.5, b.y1 - h * 0.06, w * 0.45, h * 0.08, 0.22);
  for (const [x, y] of bases) {
    const len = (y - b.y0) * rng.range(0.7, 0.98);
    const s = Math.sin(input.frame * 0.7 + x * 0.04) * len * 0.05;
    const tx = x + rng.range(-0.1, 0.1) * len + s;
    const ty = y - len;
    strokeCss(ctx, shade(stem, rng.range(0.7, 1.1)), Math.max(0.5, w * 0.005));
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.quadraticCurveTo(x, y - len * 0.5, tx, ty);
    ctx.stroke();
    fillCss(ctx, shade(mix(stem, [0.3, 0.45, 0.2, 1], rng.range(0.2, 0.6)), rng.range(0.6, 1.15)));
    ctx.beginPath();
    tuft(ctx, rng, x, y, len * 0.35, 3, s * 0.5);
    ctx.fill();
    const pr = Math.max(1, len * 0.12);
    const g = ctx.createLinearGradient(tx - pr * 0.3, ty - pr, tx + pr * 0.3, ty + pr);
    g.addColorStop(0, '#e8d3a0');
    g.addColorStop(1, '#8c6a3c');
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.ellipse(tx, ty + pr * 0.6, pr * 0.22, pr, s * 0.02, 0, TAU);
    ctx.fill();
  }
}

function paintLotus(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0x1075);
  const b = input.box;
  const w = boxW(b);
  const pads = scatter(rng, input, budget(b, 0.08, 2, 60), 0.5).sort((p, q) => p[1] - q[1]);
  const r0 = clamp(w * 0.12, 3, 60);
  for (const [x, y] of pads) {
    const r = r0 * rng.range(0.6, 1.1);
    const g = ctx.createRadialGradient(x - r * 0.3, y - r * 0.2, 0, x, y, r);
    g.addColorStop(0, '#86c060');
    g.addColorStop(1, '#2c6232');
    ctx.fillStyle = g;
    ctx.beginPath();
    const notch = rng.next() * TAU;
    ctx.moveTo(x, y);
    ctx.ellipse(x, y, r, r * 0.55, 0, notch + 0.3, notch + TAU - 0.05);
    ctx.closePath();
    ctx.fill();
    strokeCss(ctx, [0.12, 0.3, 0.15, 0.85], Math.max(0.5, r * 0.05));
    ctx.stroke();
    if (rng.next() < 0.45) {
      for (const [k, col] of [[1, '#e9799a'], [0.7, '#f7b6c8'], [0.4, '#fde3ea']] as const) {
        ctx.fillStyle = col;
        ctx.beginPath();
        for (let p = 0; p < 5; p++) {
          const a = -Math.PI / 2 + (p - 2) * 0.5 * k;
          ctx.moveTo(x, y - r * 0.4);
          ctx.ellipse(x + Math.cos(a) * r * 0.3 * k, y - r * 0.45 + Math.sin(a) * r * 0.35 * k, r * 0.16, r * 0.38 * k, a + Math.PI / 2, 0, TAU);
        }
        ctx.fill();
      }
    }
  }
}
