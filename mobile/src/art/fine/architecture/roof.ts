// Chinese roofs: concave tiled slopes with 筒瓦 tubes, upturned eave tips
// (飞檐), ridges with 鸱吻 end ornaments, thatch, and pointed (攒尖) roofs.

import { clampN, cs, grad, INK, lerp, type Paint, type Pt, type Rgba } from './style';

/** One roof plane: ridge edge t0→t1, eave l→r dipping by `sag` mid-span. */
export interface Slope {
  t0: Pt;
  t1: Pt;
  l: Pt;
  r: Pt;
  sag: number;
  color: Rgba;
  /** Brightness of this plane (side planes are darker). */
  light: number;
  thatch?: boolean;
}

export const edgeCtrl = (top: Pt, eave: Pt): Pt => [top[0] + (eave[0] - top[0]) * 0.3, top[1] + (eave[1] - top[1]) * 0.8];
const eaveCtrl = (s: Slope): Pt => [(s.l[0] + s.r[0]) / 2, (s.l[1] + s.r[1]) / 2 + 2 * s.sag];

function quad(a: Pt, c: Pt, b: Pt, t: number): Pt {
  const u = 1 - t;
  return [u * u * a[0] + 2 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2 * u * t * c[1] + t * t * b[1]];
}

/** Trace the closed outline of a slope. */
export function slopePath(ctx: CanvasRenderingContext2D, s: Slope): void {
  const c = eaveCtrl(s);
  const cr = edgeCtrl(s.t1, s.r);
  const cl = edgeCtrl(s.t0, s.l);
  ctx.beginPath();
  ctx.moveTo(s.t0[0], s.t0[1]);
  ctx.lineTo(s.t1[0], s.t1[1]);
  ctx.quadraticCurveTo(cr[0], cr[1], s.r[0], s.r[1]);
  ctx.quadraticCurveTo(c[0], c[1], s.l[0], s.l[1]);
  ctx.quadraticCurveTo(cl[0], cl[1], s.t0[0], s.t0[1]);
  ctx.closePath();
}

/** Tile spacing for a roof of this span (0: too small for tubes). */
export function tileStep(p: Paint, span: number, height: number): number {
  if (!p.fine || height < 12 || span < 28) return 0;
  return clampN(Math.min(span / 6, height / 3.2), 4.5, 7.5);
}

export function drawSlope(p: Paint, s: Slope): void {
  const { ctx } = p;
  const span = Math.abs(s.r[0] - s.l[0]);
  const height = Math.max(s.l[1], s.r[1]) - Math.min(s.t0[1], s.t1[1]);
  const base = s.color;
  const k = s.light;
  // Base: the dark under-tiles (板瓦).
  slopePath(ctx, s);
  ctx.fillStyle = grad(ctx, s.t0[0], s.t0[1], s.r[0], s.r[1] + s.sag, [[0, cs(base, 0.95 * k)], [1, cs(base, 0.62 * k)]]);
  ctx.fill();
  const step = tileStep(p, span, height);
  const c = eaveCtrl(s);
  ctx.save();
  slopePath(ctx, s);
  ctx.clip();
  if (s.thatch) {
    drawThatch(p, s, c, height);
  } else if (step > 0) {
    const n = Math.min(140, Math.round(span / step));
    const strokeTubes = (dx: number, width: number, style: string) => {
      ctx.beginPath();
      for (let i = 0; i <= n; i++) {
        const t = (i + 0.5) / (n + 1);
        const top: Pt = [lerp(s.t0[0], s.t1[0], t) + dx, lerp(s.t0[1], s.t1[1], t) - 1];
        const b = quad(s.l, c, s.r, t);
        const bot: Pt = [b[0] + dx, b[1] + 1];
        const m = edgeCtrl(top, bot);
        ctx.moveTo(top[0], top[1]);
        ctx.quadraticCurveTo(m[0], m[1], bot[0], bot[1]);
      }
      ctx.strokeStyle = style;
      ctx.lineWidth = width;
      ctx.stroke();
    };
    strokeTubes(step * 0.28, step * 0.2, cs(base, 0.42 * k, 0.8));
    strokeTubes(0, step * 0.5, cs(base, 1.04 * k));
    strokeTubes(-step * 0.13, step * 0.14, cs(base, 1.45 * k, 0.75));
    // Faint courses parallel to the eave.
    const rows = Math.min(40, Math.floor(height / (step * 1.1)));
    ctx.beginPath();
    for (let j = 1; j < rows; j++) {
      const f = j / rows;
      const a = quad(s.t0, edgeCtrl(s.t0, s.l), s.l, f);
      const b = quad(s.t1, edgeCtrl(s.t1, s.r), s.r, f);
      const mid: Pt = [lerp((s.t0[0] + s.t1[0]) / 2, c[0], f), lerp((s.t0[1] + s.t1[1]) / 2, c[1], f)];
      ctx.moveTo(a[0], a[1]);
      ctx.quadraticCurveTo(mid[0], mid[1], b[0], b[1]);
    }
    ctx.strokeStyle = cs(base, 0.4, 0.22);
    ctx.lineWidth = Math.max(0.6, step * 0.1);
    ctx.stroke();
  }
  // Light from the upper left.
  slopePath(ctx, s);
  ctx.fillStyle = grad(ctx, s.l[0], s.t0[1], s.r[0], s.r[1], [[0, 'rgba(255,246,226,0.22)'], [0.5, 'rgba(255,246,226,0)'], [1, 'rgba(10,8,20,0.22)']]);
  ctx.fill();
  ctx.restore();
  // Eave edge with tile ends (瓦当).
  const ew = Math.max(1.4, height * 0.06);
  ctx.beginPath();
  ctx.moveTo(s.l[0], s.l[1]);
  ctx.quadraticCurveTo(c[0], c[1], s.r[0], s.r[1]);
  ctx.strokeStyle = s.thatch ? cs(base, 0.55) : cs(base, 0.45 * k);
  ctx.lineWidth = ew;
  ctx.stroke();
  if (step > 0 && !s.thatch) {
    const n = Math.min(140, Math.round(span / step));
    ctx.beginPath();
    for (let i = 0; i <= n; i++) {
      const b = quad(s.l, c, s.r, (i + 0.5) / (n + 1));
      ctx.moveTo(b[0] + step * 0.22, b[1]);
      ctx.arc(b[0], b[1], step * 0.22, 0, Math.PI * 2);
    }
    ctx.fillStyle = cs(base, 1.2 * k);
    ctx.fill();
  }
  slopePath(ctx, s);
  ctx.strokeStyle = INK;
  ctx.lineWidth = p.lw;
  ctx.stroke();
}

function drawThatch(p: Paint, s: Slope, c: Pt, height: number): void {
  const { ctx, rng } = p;
  const span = Math.abs(s.r[0] - s.l[0]);
  const n = Math.min(260, Math.round((span * height) / (p.fine ? 30 : 90)));
  const len = clampN(height * 0.22, 3, 14);
  ctx.beginPath();
  for (let i = 0; i < n; i++) {
    const t = rng.next();
    const f = rng.next();
    const top: Pt = [lerp(s.t0[0], s.t1[0], t), lerp(s.t0[1], s.t1[1], t)];
    const b = quad(s.l, c, s.r, t);
    const x = lerp(top[0], b[0], f);
    const y = lerp(top[1], b[1], f);
    const dx = (b[0] - top[0]) / Math.max(1, b[1] - top[1]);
    ctx.moveTo(x, y);
    ctx.lineTo(x + dx * len + rng.range(-1, 1), y + len);
  }
  ctx.strokeStyle = cs(s.color, 1.3 * s.light, 0.55);
  ctx.lineWidth = Math.max(0.7, len * 0.12);
  ctx.stroke();
  ctx.strokeStyle = cs(s.color, 0.5 * s.light, 0.35);
  ctx.translate(1, 0.5);
  ctx.stroke();
  ctx.translate(-1, -0.5);
}

/** Ridge band from a to b with optional 鸱吻 ornaments at both ends. */
export function ridge(p: Paint, a: Pt, b: Pt, width: number, color: Rgba, ornament: boolean, gold = false): void {
  const { ctx } = p;
  ctx.lineCap = 'round';
  ctx.beginPath();
  ctx.moveTo(a[0], a[1]);
  ctx.lineTo(b[0], b[1]);
  ctx.strokeStyle = INK;
  ctx.lineWidth = width + p.lw * 2;
  ctx.stroke();
  ctx.strokeStyle = cs(color, 0.55);
  ctx.lineWidth = width;
  ctx.stroke();
  ctx.beginPath();
  ctx.moveTo(a[0], a[1] - width * 0.25);
  ctx.lineTo(b[0], b[1] - width * 0.25);
  ctx.strokeStyle = cs(color, 1.5, 0.7);
  ctx.lineWidth = Math.max(0.6, width * 0.22);
  ctx.stroke();
  ctx.lineCap = 'butt';
  if (!ornament || width < 2) return;
  const fill = gold ? cs([0.87, 0.7, 0.28, 1], 1) : cs(color, 0.6);
  for (const [x, y, dir] of [[a[0], a[1], 1], [b[0], b[1], -1]] as const) {
    const h = width * 2.6;
    ctx.beginPath();
    ctx.moveTo(x + dir * width * 1.2, y + width * 0.5);
    ctx.bezierCurveTo(x - dir * width * 0.2, y + width * 0.2, x - dir * width * 0.9, y - h * 0.6, x - dir * width * 0.1, y - h);
    ctx.quadraticCurveTo(x + dir * width * 0.9, y - h * 1.05, x + dir * width * 0.55, y - h * 0.62);
    ctx.quadraticCurveTo(x + dir * width * 0.15, y - h * 0.45, x + dir * width * 0.6, y - width * 0.4);
    ctx.closePath();
    ctx.fillStyle = fill;
    ctx.fill();
    ctx.strokeStyle = INK;
    ctx.lineWidth = p.lw;
    ctx.stroke();
  }
}

/** Curled 飞檐 tip at an eave corner, pointing `dir` (-1 left, 1 right). */
export function eaveTip(p: Paint, at: Pt, dir: number, size: number, color: Rgba): void {
  const { ctx } = p;
  ctx.beginPath();
  ctx.moveTo(at[0] - dir * size * 0.8, at[1] + size * 0.25);
  ctx.quadraticCurveTo(at[0] + dir * size * 0.5, at[1] + size * 0.1, at[0] + dir * size * 0.75, at[1] - size * 0.9);
  ctx.lineCap = 'round';
  ctx.strokeStyle = cs(color, 0.45);
  ctx.lineWidth = Math.max(1.2, size * 0.32);
  ctx.stroke();
  ctx.lineCap = 'butt';
}

