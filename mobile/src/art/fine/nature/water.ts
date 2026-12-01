// Water bodies (河 湖 护城河 西湖 水池 海 …): clipped to the smoothed silhouette
// so tiles join; shallow shore gradient, sky sheen, animated ripples, foam and
// a wet bank along the silhouette edge, optional lotus pads. Waterfalls and
// fountains live in water_features.ts.

import { alpha, css, mix, shade, type Rgba } from '../../color';
import { Rng } from '../../noise';
import type { FineInput } from '../types';
import {
  boxH, boxW, budget, clamp, clipSilhouette, fillCss, hinted, occAt, silhouetteLoops, strokeCss, TAU, tracePath,
  type Ctx, type Loop,
} from './shape';
import { paintFountain, paintWaterfall } from './water_features';

export function paintWater(ctx: Ctx, input: FineInput): void {
  if (/瀑布/.test(input.name)) return paintWaterfall(ctx, input);
  if (/喷泉/.test(input.name)) return paintFountain(ctx, input);
  const loops = silhouetteLoops(input.mask, input.box);
  if (!loops.length) return;
  paintWaterBody(ctx, input, loops);
}

export interface WaterTones {
  deep: Rgba;
  shallow: Rgba;
  sky: Rgba;
}

export function waterTones(input: FineInput): WaterTones {
  const deep = hinted([0.13, 0.33, 0.43, 1], input.color, 0.45);
  return { deep, shallow: mix(deep, [0.5, 0.72, 0.68, 1], 0.5), sky: [0.86, 0.94, 0.98, 1] };
}

/** Shore width in px: a fraction of the piece, so small tiles stay balanced. */
const shoreOf = (input: FineInput) => clamp(Math.min(boxW(input.box), boxH(input.box)) * 0.12, 3, 34);

export function paintWaterBody(ctx: Ctx, input: FineInput, loops: Loop[]): void {
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const tones = waterTones(input);
  const e = shoreOf(input);
  // Wet bank: a damp dark rim just outside the water, inside the box.
  ctx.save();
  ctx.beginPath();
  ctx.rect(b.x0, b.y0, w, h);
  tracePath(ctx, loops);
  ctx.clip('evenodd');
  strokeCss(ctx, [0.24, 0.2, 0.14, 0.4], e * 0.7);
  ctx.beginPath();
  tracePath(ctx, loops);
  ctx.stroke();
  ctx.restore();

  ctx.save();
  clipSilhouette(ctx, input, loops);
  fillCss(ctx, tones.deep);
  ctx.fillRect(b.x0, b.y0, w, h);
  // Shallows: nested translucent strokes along the shore fade to deep water.
  for (let i = 0; i < 5; i++) {
    strokeCss(ctx, alpha(tones.shallow, 0.2), e * (5 - i) * 0.8);
    ctx.beginPath();
    tracePath(ctx, loops);
    ctx.stroke();
  }
  pools(ctx, input, tones);
  sheen(ctx, input, tones);
  ripples(ctx, input, tones);
  if (/荷/.test(input.name)) lotus(ctx, input);
  // Foam: a soft continuous line and broken, drifting crests.
  strokeCss(ctx, [1, 1, 1, 0.35], Math.max(1, e * 0.35));
  ctx.beginPath();
  tracePath(ctx, loops);
  ctx.stroke();
  ctx.setLineDash([e * 0.9, e * 0.6]);
  ctx.lineDashOffset = -input.frame * e * 0.35;
  strokeCss(ctx, [1, 1, 1, 0.7], Math.max(0.8, e * 0.14));
  ctx.beginPath();
  tracePath(ctx, loops);
  ctx.stroke();
  ctx.setLineDash([]);
  ctx.restore();
}

/** Soft deep pools (dark) and sandy shallows (light) breaking up the open water. */
function pools(ctx: Ctx, input: FineInput, tones: WaterTones): void {
  const rng = new Rng(input.seed ^ 0x9001);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const n = budget(b, 0.03, 2, 24);
  for (let i = 0; i < n; i++) {
    const x = b.x0 + rng.next() * w;
    const y = b.y0 + rng.next() * h;
    const r = Math.min(w, h) * rng.range(0.15, 0.4);
    const deep = (x - b.x0) / w + (y - b.y0) / h > rng.range(0.6, 1.4);
    const c = deep ? shade(tones.deep, 0.55) : mix(tones.shallow, tones.sky, 0.2);
    const g = ctx.createRadialGradient(x, y, 0, x, y, r);
    g.addColorStop(0, css(alpha(c, deep ? 0.55 : 0.3)));
    g.addColorStop(1, css(alpha(c, 0)));
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.ellipse(x, y, r, r * 0.6, 0, 0, TAU);
    ctx.fill();
  }
}

/** Sky reflection: long soft light streaks, brighter toward the upper left. */
function sheen(ctx: Ctx, input: FineInput, tones: WaterTones): void {
  const rng = new Rng(input.seed ^ 0x5ee7);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const n = budget(b, 0.1, 2, 60);
  for (let i = 0; i < n; i++) {
    const x = b.x0 + rng.next() * w + Math.sin(input.frame * 0.25 + i) * w * 0.01;
    const y = b.y0 + rng.next() * h;
    const rx = w * rng.range(0.08, 0.22);
    const ry = Math.max(1, h * rng.range(0.008, 0.025));
    const a = 0.06 + 0.3 * clamp(1 - (x - b.x0) / w * 0.6 - (y - b.y0) / h * 0.6, 0, 1);
    const g = ctx.createRadialGradient(x, y, 0, x, y, rx);
    g.addColorStop(0, css(alpha(tones.sky, a)));
    g.addColorStop(1, css(alpha(tones.sky, 0)));
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.ellipse(x, y, rx, ry, -0.12, 0, TAU);
    ctx.fill();
  }
}

/** Ripple crests (light) over troughs (dark), drifting and pulsing by frame. */
export function ripples(ctx: Ctx, input: FineInput, tones: WaterTones, perK = 0.7): void {
  const rng = new Rng(input.seed ^ 0x41b1);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const n = budget(b, perK, 6, 420);
  const len = clamp(Math.min(w, h) * 0.06, 3, 26);
  const dark = shade(tones.deep, 0.62);
  const trough = new ArcBatch();
  const light = new ArcBatch();
  for (let i = 0; i < n; i++) {
    const phase = input.frame * 0.7 + i * 1.7;
    const x = b.x0 + rng.next() * w + Math.sin(phase * 0.5) * len * 0.4;
    const y = b.y0 + rng.next() * h;
    if (occAt(input, x, y) < 0.5) continue;
    const l = len * rng.range(0.5, 1.2) * (0.7 + 0.3 * Math.sin(phase));
    trough.add(x, y + l * 0.14, l);
    light.add(x - l * 0.08, y, l * 0.8);
  }
  strokeCss(ctx, alpha(dark, 0.45), Math.max(0.6, len * 0.12));
  trough.draw(ctx);
  strokeCss(ctx, mix(tones.sky, tones.shallow, 0.25), Math.max(0.6, len * 0.09));
  light.draw(ctx);
}

/** Batched shallow ripple arcs. */
class ArcBatch {
  private readonly arcs: number[] = [];
  add(x: number, y: number, l: number): void {
    this.arcs.push(x, y, l);
  }
  draw(ctx: Ctx): void {
    ctx.beginPath();
    for (let i = 0; i < this.arcs.length; i += 3) {
      const x = this.arcs[i];
      const y = this.arcs[i + 1];
      const l = this.arcs[i + 2];
      ctx.moveTo(x - l, y);
      ctx.quadraticCurveTo(x - l * 0.5, y - l * 0.22, x, y);
      ctx.quadraticCurveTo(x + l * 0.5, y + l * 0.18, x + l, y);
    }
    ctx.stroke();
  }
}

function lotus(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0x10705);
  const b = input.box;
  const w = boxW(b);
  const n = budget(b, 0.05, 2, 40);
  const r0 = clamp(w * 0.05, 3, 30);
  for (let i = 0; i < n; i++) {
    const x = b.x0 + rng.next() * w;
    const y = b.y0 + rng.next() * boxH(b);
    if (occAt(input, x, y) < 0.7) continue;
    const r = r0 * rng.range(0.6, 1.2);
    const notch = rng.next() * TAU;
    const g = ctx.createRadialGradient(x - r * 0.3, y - r * 0.2, 0, x, y, r);
    g.addColorStop(0, '#7fb85a');
    g.addColorStop(1, '#2f6a35');
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.ellipse(x, y, r, r * 0.55, 0, notch + 0.35, notch + TAU - 0.05);
    ctx.closePath();
    ctx.fill();
    strokeCss(ctx, [0.12, 0.3, 0.15, 0.8], Math.max(0.5, r * 0.06));
    ctx.stroke();
    if (rng.next() < 0.35) {
      fillCss(ctx, [0.97, 0.62, 0.74, 1]);
      ctx.beginPath();
      for (let k = 0; k < 5; k++) {
        const a = -Math.PI / 2 + (k - 2) * 0.45;
        ctx.moveTo(x, y - r * 0.2);
        ctx.ellipse(x + Math.cos(a) * r * 0.25, y - r * 0.2 + Math.sin(a) * r * 0.3, r * 0.14, r * 0.32, a + Math.PI / 2, 0, TAU);
      }
      ctx.fill();
    }
  }
}
