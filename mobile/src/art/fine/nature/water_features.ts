// Moving water features: waterfalls (falling streaks, lip highlight, mist)
// and fountains (stone basin, rippled pool, spout and parabolic spray).

import { alpha, css, mix, shade } from '../../color';
import { Rng } from '../../noise';
import type { FineInput } from '../types';
import {
  boxH, boxW, budget, clamp, clipSilhouette, fillCss, groundShadow, silhouetteLoops, strokeCss, TAU, tracePath, type Ctx,
} from './shape';
import { ripples, waterTones } from './water';

export function paintWaterfall(ctx: Ctx, input: FineInput): void {
  const loops = silhouetteLoops(input.mask, input.box);
  if (!loops.length) return;
  const rng = new Rng(input.seed ^ 0xfa77);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const tones = waterTones(input);
  ctx.save();
  clipSilhouette(ctx, input, loops);
  const g = ctx.createLinearGradient(b.x0, b.y0, b.x0, b.y1);
  g.addColorStop(0, css(tones.shallow));
  g.addColorStop(0.5, css(mix(tones.deep, tones.sky, 0.3)));
  g.addColorStop(1, css(mix(tones.sky, tones.shallow, 0.3)));
  ctx.fillStyle = g;
  ctx.fillRect(b.x0, b.y0, w, h);
  const side = ctx.createLinearGradient(b.x0, 0, b.x1, 0);
  side.addColorStop(0, 'rgba(255,255,255,0.18)');
  side.addColorStop(0.5, 'rgba(255,255,255,0)');
  side.addColorStop(1, 'rgba(0,20,30,0.45)');
  ctx.fillStyle = side;
  ctx.fillRect(b.x0, b.y0, w, h);
  // Shadowed bands between the white sheets.
  for (let i = 0; i < clamp(Math.round(w / 30), 2, 14); i++) {
    const x = b.x0 + rng.next() * w;
    strokeCss(ctx, alpha(shade(tones.deep, 0.45), 0.5), Math.max(1, w * rng.range(0.01, 0.03)));
    ctx.beginPath();
    ctx.moveTo(x, b.y0);
    ctx.quadraticCurveTo(x + w * 0.01, b.y0 + h * 0.5, x - w * 0.01, b.y0 + h * 0.8);
    ctx.stroke();
  }
  // Falling streaks: dashes sliding down with the frame.
  const n = budget(b, 0.5, 12, 320);
  const seg = clamp(h * 0.08, 4, 60);
  for (let i = 0; i < n; i++) {
    const x = b.x0 + rng.next() * w;
    const lit = 1 - (x - b.x0) / w;
    const a = 0.25 + 0.5 * rng.next() * (0.5 + lit * 0.5);
    strokeCss(ctx, alpha(mix(tones.sky, [1, 1, 1, 1], 0.5), a), Math.max(0.6, w * rng.range(0.003, 0.012)));
    ctx.setLineDash([seg * rng.range(0.6, 1.6), seg * rng.range(0.3, 0.9)]);
    ctx.lineDashOffset = -(input.frame * seg * 0.45 + rng.next() * seg * 2);
    ctx.beginPath();
    ctx.moveTo(x, b.y0 - seg);
    ctx.quadraticCurveTo(x + rng.range(-1, 1) * w * 0.01, b.y0 + h * 0.5, x + rng.range(-1, 1) * w * 0.02, b.y1 + seg);
    ctx.stroke();
  }
  ctx.setLineDash([]);
  // Lip highlight and mist where the fall lands.
  strokeCss(ctx, [1, 1, 1, 0.75], Math.max(1, h * 0.012));
  ctx.beginPath();
  ctx.moveTo(b.x0, b.y0 + h * 0.02);
  ctx.quadraticCurveTo(b.x0 + w / 2, b.y0 + h * 0.05, b.x1, b.y0 + h * 0.02);
  ctx.stroke();
  const puffs = budget(b, 0.04, 4, 40);
  for (let i = 0; i < puffs; i++) {
    const x = b.x0 + rng.next() * w;
    const y = b.y1 - h * rng.range(0.02, 0.14) - ((input.frame * 0.7 + i) % 6) * h * 0.006;
    const r = Math.max(3, Math.min(w, h) * rng.range(0.08, 0.2));
    const mg = ctx.createRadialGradient(x, y, 0, x, y, r);
    mg.addColorStop(0, 'rgba(255,255,255,0.55)');
    mg.addColorStop(1, 'rgba(255,255,255,0)');
    ctx.fillStyle = mg;
    ctx.beginPath();
    ctx.arc(x, y, r, 0, TAU);
    ctx.fill();
  }
  ctx.restore();
  strokeCss(ctx, alpha(shade(tones.deep, 0.5), 0.6), Math.max(0.6, w * 0.006));
  ctx.beginPath();
  tracePath(ctx, loops);
  ctx.stroke();
}

export function paintFountain(ctx: Ctx, input: FineInput): void {
  const rng = new Rng(input.seed ^ 0xf017);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const tones = waterTones(input);
  const cx = b.x0 + w * 0.5;
  const cy = b.y0 + h * 0.74;
  const rx = w * 0.45;
  const ry = Math.min(h * 0.2, rx * 0.45);
  const rim = Math.max(2, ry * 0.28);
  groundShadow(ctx, cx + rx * 0.08, cy + ry * 0.75, rx * 1.05, ry * 0.7, 0.3);
  // Stone basin: outer wall, then rim, then the pool inside it.
  const wall = ctx.createLinearGradient(cx - rx, 0, cx + rx, 0);
  wall.addColorStop(0, '#d8d2c4');
  wall.addColorStop(0.5, '#a9a293');
  wall.addColorStop(1, '#6c665c');
  ctx.fillStyle = wall;
  ctx.beginPath();
  ctx.ellipse(cx, cy + rim * 1.4, rx, ry, 0, 0, Math.PI);
  ctx.lineTo(cx - rx, cy);
  ctx.ellipse(cx, cy, rx, ry, 0, Math.PI, TAU);
  ctx.closePath();
  ctx.fill();
  fillCss(ctx, [0.84, 0.81, 0.74, 1]);
  ctx.beginPath();
  ctx.ellipse(cx, cy, rx, ry, 0, 0, TAU);
  ctx.fill();
  strokeCss(ctx, [0.3, 0.28, 0.25, 0.9], Math.max(0.6, rim * 0.18));
  ctx.stroke();
  const pool = ctx.createRadialGradient(cx - rx * 0.3, cy - ry * 0.3, 0, cx, cy, rx);
  pool.addColorStop(0, css(tones.shallow));
  pool.addColorStop(1, css(tones.deep));
  ctx.save();
  ctx.fillStyle = pool;
  ctx.beginPath();
  ctx.ellipse(cx, cy, rx - rim, ry - rim * 0.55, 0, 0, TAU);
  ctx.fill();
  ctx.clip();
  ripples(ctx, { ...input, box: { x0: cx - rx, y0: cy - ry, x1: cx + rx, y1: cy + ry }, mask: undefined }, tones, 0.8);
  ctx.restore();
  // Spout column and spray.
  const top = b.y0 + h * 0.12;
  const sw = Math.max(1.5, rx * 0.06);
  const col = ctx.createLinearGradient(cx - sw, 0, cx + sw, 0);
  col.addColorStop(0, 'rgba(255,255,255,0.9)');
  col.addColorStop(1, css(alpha(tones.shallow, 0.7)));
  ctx.fillStyle = col;
  ctx.beginPath();
  ctx.moveTo(cx - sw, cy);
  ctx.quadraticCurveTo(cx - sw * 0.4, (cy + top) / 2, cx - sw * 0.3, top);
  ctx.lineTo(cx + sw * 0.3, top);
  ctx.quadraticCurveTo(cx + sw * 0.4, (cy + top) / 2, cx + sw, cy);
  ctx.closePath();
  ctx.fill();
  const jets = clamp(Math.round(w / 25), 4, 14);
  const drops = budget(b, 0.6, 20, 500);
  const per = Math.ceil(drops / jets);
  const dr = Math.max(0.7, rx * 0.012);
  fillCss(ctx, [0.92, 0.97, 1, 0.85]);
  ctx.beginPath();
  for (let j = 0; j < jets; j++) {
    const dir = ((j + 0.5) / jets) * 2 - 1;
    const reach = rx * rng.range(0.55, 0.85) * dir;
    for (let k = 0; k < per; k++) {
      const t = (k / per + input.frame * 0.08 + j * 0.13) % 1;
      const x = cx + reach * t;
      const y = top + (cy - ry * 0.3 - top) * t * t - (cy - top) * 0.18 * Math.sin(Math.PI * t);
      ctx.moveTo(x + dr, y);
      ctx.arc(x, y, dr * (1.2 - t * 0.5), 0, TAU);
    }
  }
  ctx.fill();
  strokeCss(ctx, [1, 1, 1, 0.55], Math.max(0.6, dr * 0.9));
  ctx.beginPath();
  ctx.ellipse(cx, cy - ry * 0.25, rx * 0.2, ry * 0.25, 0, 0, TAU);
  ctx.stroke();
}
