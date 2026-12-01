// Stone stairs (台阶), platforms (台 月台 比武场) and paved ground (砖地 路 广场),
// all following the silhouette per column.

import { hash2, unit } from '../../noise';
import { clampN, cs, grad, lerp, STONE, tone, type Paint } from './style';
import { band, baseShadow, spans, type YFn } from './wall';

export function paintSteps(p: Paint): void {
  const s = p.sil;
  const H = s.y1 - s.y0;
  const color = tone(p, STONE, 0.3);
  const n = Math.max(2, Math.min(40, Math.round(H / clampN(H / 6, 5, 11))));
  for (const [x0, x1] of spans(p)) {
    const at = (k: number): YFn => (x) => lerp(s.top(x), s.ground(x), k / n);
    for (let k = 0; k < n; k++) {
      const mid = (x: number) => lerp(at(k)(x), at(k + 1)(x), 0.42);
      band(p, x0, x1, at(k), mid, grad(p.ctx, x0, 0, x1, 0, [[0, cs(color, 1.28)], [1, cs(color, 1.02)]]), false);
      band(p, x0, x1, mid, at(k + 1), grad(p.ctx, x0, 0, x1, 0, [[0, cs(color, 0.86)], [1, cs(color, 0.64)]]), false);
      // Lit nose of each tread.
      band(p, x0, x1, at(k), (x) => at(k)(x) + Math.max(0.8, (at(k + 1)(x) - at(k)(x)) * 0.08), cs(color, 1.55, 0.9), false);
    }
    // Shadow line under each tread nose.
    const { ctx } = p;
    ctx.beginPath();
    for (let k = 0; k < n; k++) {
      const yk = (x: number) => lerp(at(k)(x), at(k + 1)(x), 0.42);
      ctx.moveTo(x0, yk(x0));
      for (let x = x0 + 8; x < x1 + 8; x += 8) ctx.lineTo(Math.min(x, x1), yk(Math.min(x, x1)));
    }
    ctx.strokeStyle = 'rgba(30,22,16,0.85)';
    ctx.lineWidth = Math.max(1, p.lw);
    ctx.stroke();
    // Side cheek walls.
    const cheek = Math.min((x1 - x0) * 0.08, H * 0.25);
    if (cheek > 2) {
      band(p, x0, x0 + cheek, (x) => s.top(x), (x) => s.ground(x), cs(color, 1.05));
      band(p, x1 - cheek, x1, (x) => s.top(x), (x) => s.ground(x), cs(color, 0.66));
    }
    baseShadow(p, x0, x1, (x) => s.ground(x), clampN(H * 0.06, 1.5, 10));
  }
}

/** Slab joints over a band: offset courses, a few lighter/darker slabs. */
function slabs(p: Paint, x0: number, x1: number, top: YFn, bottom: YFn, size: number): void {
  if (!p.fine) return;
  const { ctx } = p;
  let maxH = 0;
  for (let i = 0; i <= 8; i++) maxH = Math.max(maxH, bottom(lerp(x0, x1, i / 8)) - top(lerp(x0, x1, i / 8)));
  const rowH = size * 0.6;
  const rows = Math.min(80, Math.ceil(maxH / rowH));
  ctx.beginPath();
  for (let k = 1; k < rows; k++) {
    for (let x = x0, first = true; x <= x1 + 7; x += 8, first = false) {
      const y = Math.min(top(x) + k * rowH, bottom(x));
      if (first) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
  }
  let count = 0;
  for (let k = 0; k < rows && count < 2000; k++) {
    for (let x = x0 + (k % 2) * size * 0.5 + size * 0.5; x < x1; x += size) {
      const y = top(x) + k * rowH;
      if (y >= bottom(x)) continue;
      ctx.moveTo(x, y);
      ctx.lineTo(x - rowH * 0.25, Math.min(y + rowH, bottom(x)));
      count++;
    }
  }
  ctx.strokeStyle = 'rgba(40,34,28,0.9)';
  ctx.lineWidth = Math.max(1, size * 0.05);
  ctx.stroke();
  const odd = Math.min(120, Math.floor(count / 4));
  for (const [k, style] of [[3, 'rgba(255,250,236,0.14)'], [4, 'rgba(20,16,12,0.12)']] as const) {
    ctx.beginPath();
    for (let i = 0; i < odd; i++) {
      const row = Math.floor(unit(hash2(i, k, p.seed)) * rows);
      const x = x0 + Math.floor(unit(hash2(i, k + 7, p.seed)) * ((x1 - x0) / size)) * size + (row % 2) * size * 0.5;
      const y = top(x) + row * rowH;
      if (y + rowH <= bottom(x)) ctx.rect(x + 0.6, y + 0.6, size - 1.2, rowH - 1.2);
    }
    ctx.fillStyle = style;
    ctx.fill();
  }
}

export function paintPlatform(p: Paint): void {
  const s = p.sil;
  const H = s.y1 - s.y0;
  const color = tone(p, STONE, 0.3);
  const front = clampN(H * 0.22, 2, 60);
  for (const [x0, x1] of spans(p)) {
    const edge = (x: number) => Math.max(s.top(x), s.ground(x) - front);
    band(p, x0, x1, (x) => s.top(x), edge, grad(p.ctx, x0, s.y0, x1, s.y1, [[0, cs(color, 1.22)], [1, cs(color, 0.98)]]));
    slabs(p, x0, x1, (x) => s.top(x), edge, clampN(H / 5, 8, 34));
    band(p, x0, x1, edge, (x) => s.ground(x), grad(p.ctx, 0, s.y1 - front, 0, s.y1, [[0, cs(color, 0.82)], [1, cs(color, 0.58)]]));
    band(p, x0, x1, edge, (x) => edge(x) + Math.max(1, front * 0.1), cs(color, 1.45, 0.9), false);
    baseShadow(p, x0, x1, (x) => s.ground(x), clampN(H * 0.06, 1.5, 12));
  }
}

export function paintPaving(p: Paint): void {
  const s = p.sil;
  const H = s.y1 - s.y0;
  const color = tone(p, STONE, 0.45);
  for (const [x0, x1] of spans(p)) {
    band(p, x0, x1, (x) => s.top(x), (x) => s.ground(x), grad(p.ctx, x0, s.y0, x1, s.y1, [[0, cs(color, 1.12)], [1, cs(color, 0.86)]]), false);
    slabs(p, x0, x1, (x) => s.top(x), (x) => s.ground(x), clampN(Math.min(H, x1 - x0) / 4, 10, 30));
  }
}
