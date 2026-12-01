// City walls (城墙 墙 围墙 迷室): crenellated parapet (垛口) along the mask's
// roof line, stone-brick courses parallel to it, weathering, and a dark base.
// Works per column, so walls running diagonally follow their silhouette.

import { hash2, unit } from '../../noise';
import { clampN, cs, grad, INK, WALL, tone, type Paint, type Rgba } from './style';
import { MASK_SIDE } from '../../material';

export type YFn = (x: number) => number;

/** The x span of each occupied run of mask columns. */
export function spans(p: Paint): Array<[number, number]> {
  const b = p.sil.box;
  const bw = b.x1 - b.x0;
  return p.sil.runs.map(([c0, c1]) => [b.x0 + (c0 / MASK_SIDE) * bw, b.x0 + ((c1 + 1) / MASK_SIDE) * bw]);
}

/** Fill the band between two lines over [x0, x1]. */
export function band(p: Paint, x0: number, x1: number, top: YFn, bottom: YFn, fill: string | CanvasGradient, outline = true): void {
  const { ctx } = p;
  const n = Math.max(2, Math.ceil((x1 - x0) / 6));
  ctx.beginPath();
  for (let i = 0; i <= n; i++) {
    const x = x0 + ((x1 - x0) * i) / n;
    if (i === 0) ctx.moveTo(x, top(x));
    else ctx.lineTo(x, top(x));
  }
  for (let i = n; i >= 0; i--) {
    const x = x0 + ((x1 - x0) * i) / n;
    ctx.lineTo(x, bottom(x));
  }
  ctx.closePath();
  ctx.fillStyle = fill;
  ctx.fill();
  if (outline) {
    ctx.strokeStyle = INK;
    ctx.lineWidth = p.lw;
    ctx.stroke();
  }
}

/** Brick courses parallel to `top`, staggered joints, a few odd bricks. */
export function bricks(p: Paint, x0: number, x1: number, top: YFn, bottom: YFn, color: Rgba, course: number): void {
  const { ctx } = p;
  let maxH = 0;
  for (let i = 0; i <= 8; i++) {
    const x = x0 + ((x1 - x0) * i) / 8;
    maxH = Math.max(maxH, bottom(x) - top(x));
  }
  const rows = Math.min(120, Math.floor(maxH / course));
  if (rows < 1 || !p.fine) return;
  const len = course * 2.4;
  const n = Math.max(2, Math.ceil((x1 - x0) / 8));
  ctx.beginPath();
  for (let k = 1; k <= rows; k++) {
    for (let i = 0; i <= n; i++) {
      const x = x0 + ((x1 - x0) * i) / n;
      const y = top(x) + k * course;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
  }
  let joints = 0;
  for (let k = 0; k < rows && joints < 2400; k++) {
    for (let x = x0 + (k % 2) * len * 0.5 + len * unit(hash2(k, 3, p.seed)) * 0.3; x < x1; x += len) {
      const y = top(x) + k * course;
      ctx.moveTo(x, y);
      ctx.lineTo(x, y + course);
      joints++;
    }
  }
  ctx.strokeStyle = cs(color, 0.55, 0.55);
  ctx.lineWidth = Math.max(0.6, course * 0.1);
  ctx.stroke();
  // Odd bricks: lighter and darker stones, and a lit lip on each course.
  const odd = Math.min(160, Math.floor((rows * (x1 - x0)) / len / 5));
  for (const [k, style] of [[1.2, 'rgba(255,250,236,0.16)'], [0.6, 'rgba(20,16,12,0.16)']] as const) {
    ctx.beginPath();
    for (let i = 0; i < odd; i++) {
      const row = Math.floor(unit(hash2(i, k * 10, p.seed)) * rows);
      const col = Math.floor(unit(hash2(i, k * 10 + 1, p.seed)) * ((x1 - x0) / len));
      const x = x0 + col * len + (row % 2) * len * 0.5;
      const y = top(x) + row * course;
      ctx.rect(x + 0.5, y + 0.5, len - 1, course - 1);
    }
    ctx.fillStyle = style;
    ctx.fill();
  }
}

/** Crenellations: merlons standing on the parapet along `top`. */
export function merlons(p: Paint, x0: number, x1: number, top: YFn, m: number, color: Rgba, walk: Rgba): void {
  const { ctx } = p;
  const period = Math.max(4, m * 1.7);
  // Walkway seen through the crenels.
  band(p, x0, x1, (x) => top(x) + m * 0.15, (x) => top(x) + m, cs(walk, 1.05), false);
  for (let x = x0 + period * 0.1; x < x1 - 1; x += period) {
    const xa = x;
    const xb = Math.min(x1, x + period * 0.62);
    const ya = top(xa);
    const yb = top(xb);
    ctx.beginPath();
    ctx.moveTo(xa, ya);
    ctx.lineTo(xb, yb);
    ctx.lineTo(xb, yb + m);
    ctx.lineTo(xa, ya + m);
    ctx.closePath();
    ctx.fillStyle = grad(ctx, xa, ya, xb, ya + m, [[0, cs(color, 1.2)], [1, cs(color, 0.9)]]);
    ctx.fill();
    ctx.strokeStyle = INK;
    ctx.lineWidth = p.lw;
    ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(xa + 0.5, ya + 0.8);
    ctx.lineTo(xb - 0.5, yb + 0.8);
    ctx.strokeStyle = cs(color, 1.6, 0.8);
    ctx.lineWidth = Math.max(0.8, m * 0.12);
    ctx.stroke();
  }
}

/** Dark contact shadow along the base line. */
export function baseShadow(p: Paint, x0: number, x1: number, bottom: YFn, h: number): void {
  const { ctx } = p;
  const n = Math.max(2, Math.ceil((x1 - x0) / 8));
  for (const [w, a] of [[h, 0.12], [h * 0.55, 0.16], [h * 0.22, 0.22]] as const) {
    ctx.beginPath();
    for (let i = 0; i <= n; i++) {
      const x = x0 + ((x1 - x0) * i) / n;
      if (i === 0) ctx.moveTo(x, bottom(x));
      else ctx.lineTo(x, bottom(x));
    }
    ctx.strokeStyle = `rgba(16,12,10,${a})`;
    ctx.lineWidth = w;
    ctx.stroke();
  }
}

export function paintWall(p: Paint, name: string): void {
  const s = p.sil;
  const city = /城墙/.test(name);
  const color = tone(p, city ? WALL.brick : p.rng.next() < 0.5 ? WALL.stone : WALL.plaster, 0.3);
  const walk = tone(p, [0.72, 0.68, 0.6, 1], 0.2);
  const meanH = s.y1 - s.y0;
  const m = clampN(meanH * 0.13, 2, 18);
  const course = clampN(meanH / 14, 4, 8);
  const top = (x: number) => s.top(x);
  const ground = (x: number) => s.ground(x);
  for (const [x0, x1] of spans(p)) {
    band(p, x0, x1, (x) => top(x) + m * 0.6, ground, grad(p.ctx, 0, s.y0, 0, s.y1, [[0, cs(color, 1.08)], [1, cs(color, 0.7)]]));
    // Light from the upper left across the face.
    band(p, x0, x1, (x) => top(x) + m * 0.6, ground, grad(p.ctx, x0, s.y0, x1, s.y1, [[0, 'rgba(255,244,220,0.18)'], [0.5, 'rgba(255,244,220,0)'], [1, 'rgba(12,10,20,0.2)']]), false);
    bricks(p, x0, x1, (x) => top(x) + m * 1.25, ground, color, course);
    // Parapet band with a lit walkway lip.
    band(p, x0, x1, (x) => top(x) + m * 0.75, (x) => top(x) + m * 1.25, cs(color, 0.95));
    band(p, x0, x1, (x) => top(x) + m * 0.75, (x) => top(x) + m * 0.9, cs(walk, 1.35, 0.9), false);
    merlons(p, x0, x1, (x) => top(x) + m * 0.02, m * 0.78, color, walk);
    if (p.fine) stains(p, x0, x1, ground, meanH);
    baseShadow(p, x0, x1, ground, clampN(meanH * 0.12, 2, 16));
  }
}

/** Soft moss and water stains near the base. */
function stains(p: Paint, x0: number, x1: number, ground: YFn, h: number): void {
  const { ctx, rng } = p;
  const n = Math.min(6, Math.floor((x1 - x0) / 60) + 1);
  for (let i = 0; i < n; i++) {
    const x = x0 + (x1 - x0) * rng.next();
    const r = h * rng.range(0.08, 0.16);
    const y = ground(x) - r - h * rng.range(0, 0.12);
    const g = ctx.createRadialGradient(x, y, 0, x, y, r);
    g.addColorStop(0, 'rgba(70,86,52,0.22)');
    g.addColorStop(1, 'rgba(70,86,52,0)');
    ctx.fillStyle = g;
    ctx.fillRect(x - r, y - r, r * 2, r * 2);
  }
}
