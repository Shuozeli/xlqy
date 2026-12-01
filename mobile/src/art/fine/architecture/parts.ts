// Shared building parts: stone plinth (台基), walls, timber posts and beams,
// lattice windows (窗棂), doors, stairs, lanterns, plaques and railings.

import { box, clampN, cs, dshade, grad, INK, INK_SOFT, line, lerp, shape, vshade, type Paint, type Rgba } from './style';

/** Soft contact shadow along the ground. */
export function groundShadow(p: Paint, x0: number, x1: number, y: number, h: number): void {
  const { ctx } = p;
  ctx.beginPath();
  ctx.ellipse((x0 + x1) / 2 + h * 0.3, y, (x1 - x0) / 2 + h * 0.4, h, 0, 0, Math.PI * 2);
  const g = ctx.createRadialGradient((x0 + x1) / 2, y, 0, (x0 + x1) / 2, y, (x1 - x0) / 2 + h);
  g.addColorStop(0, 'rgba(20,16,12,0.35)');
  g.addColorStop(1, 'rgba(20,16,12,0)');
  ctx.fillStyle = g;
  ctx.fill();
}

/** A stone base: front face, lit top edge and a darker right side. */
export function plinth(p: Paint, x0: number, x1: number, y0: number, y1: number, depth: number, color: Rgba): void {
  const { ctx } = p;
  if (depth > 0) shape(p, [[x1, y0], [x1 + depth, y0 - depth * 0.45], [x1 + depth, y1 - depth * 0.45], [x1, y1]], vshade(ctx, color, y0, y1, 0.72, 0.5));
  shape(p, [[x0, y0 - (y1 - y0) * 0.35], [x1, y0 - (y1 - y0) * 0.35], [x1 + depth, y0 - depth * 0.45 - (y1 - y0) * 0.35], [x1 + depth, y0 - depth * 0.45], [x1, y0], [x0, y0]], cs(color, 1.18), INK, 0);
  box(p, x0, y0, x1, y1, dshade(ctx, color, x0, y0, x1, y1, 1.08, 0.7));
  line(ctx, x0, y0 + p.lw, x1, y0 + p.lw, cs(color, 1.4, 0.8), Math.max(0.8, p.lw));
  if (!p.fine || y1 - y0 < 8) return;
  // Stone joints.
  const rows = Math.max(1, Math.round((y1 - y0) / 9));
  const course = (y1 - y0) / rows;
  ctx.beginPath();
  for (let j = 0; j < rows; j++) {
    const y = y0 + course * j;
    if (j > 0) {
      ctx.moveTo(x0, y);
      ctx.lineTo(x1, y);
    }
    const len = course * 3.2;
    for (let x = x0 + (j % 2) * len * 0.5 + len; x < x1 - 2; x += len) {
      ctx.moveTo(x, y);
      ctx.lineTo(x, y + course);
    }
  }
  ctx.strokeStyle = INK_SOFT;
  ctx.lineWidth = Math.max(0.6, p.lw * 0.6);
  ctx.stroke();
}

/** A flat wall face shaded from the upper left. */
export function wall(p: Paint, x0: number, y0: number, x1: number, y1: number, color: Rgba): void {
  box(p, x0, y0, x1, y1, dshade(p.ctx, color, x0, y0, x1, y1, 1.05, 0.72));
}

/** The receding right (east) wall: a darker parallelogram. */
export function sideWall(p: Paint, x: number, y0: number, y1: number, depth: number, color: Rgba): void {
  const rise = depth * 0.45;
  shape(p, [[x, y0], [x + depth, y0 - rise], [x + depth, y1 - rise], [x, y1]], grad(p.ctx, x, y0, x + depth, y1, [[0, cs(color, 0.7)], [1, cs(color, 0.52)]]));
}

/** Shadow cast by the eave onto the wall below it. */
export function eaveShadow(p: Paint, x0: number, x1: number, y: number, h: number): void {
  const { ctx } = p;
  ctx.fillStyle = grad(ctx, 0, y, 0, y + h, [[0, 'rgba(18,12,10,0.55)'], [1, 'rgba(18,12,10,0)']]);
  ctx.fillRect(x0, y, x1 - x0, h);
}

/** A round timber post, lit on its left. */
export function post(p: Paint, x: number, y0: number, y1: number, w: number, color: Rgba): void {
  const g = grad(p.ctx, x - w / 2, 0, x + w / 2, 0, [[0, cs(color, 1.25)], [0.35, cs(color, 1.05)], [1, cs(color, 0.6)]]);
  box(p, x - w / 2, y0, x + w / 2, y1, g);
}

/** A horizontal beam (额枋) with a painted band when large. */
export function beam(p: Paint, x0: number, x1: number, y: number, h: number, color: Rgba, band?: Rgba): void {
  box(p, x0, y, x1, y + h, vshade(p.ctx, color, y, y + h, 1.2, 0.7));
  if (band && h > 5) box(p, x0 + h, y + h * 0.3, x1 - h, y + h * 0.7, cs(band, 1), INK_SOFT, 0.5);
}

/** A lattice window; `pattern` 0 grid, 1 diagonal, 2 vertical bars, 3 step frame. */
export function lattice(p: Paint, x0: number, y0: number, x1: number, y1: number, frame: Rgba, pattern: number, glow = 0): void {
  const { ctx } = p;
  const w = x1 - x0;
  const h = y1 - y0;
  const fw = clampN(Math.min(w, h) * 0.1, 1, 4);
  box(p, x0, y0, x1, y1, cs(frame, 0.9));
  const ix0 = x0 + fw;
  const iy0 = y0 + fw;
  const ix1 = x1 - fw;
  const iy1 = y1 - fw;
  const paper = glow > 0 ? grad(ctx, ix0, iy0, ix1, iy1, [[0, 'rgba(255,226,150,1)'], [1, 'rgba(226,150,70,1)']]) : grad(ctx, ix0, iy0, ix1, iy1, [[0, 'rgba(240,226,190,1)'], [1, 'rgba(176,156,120,1)']]);
  box(p, ix0, iy0, ix1, iy1, paper, INK, 0);
  if (!p.fine || w < 10 || h < 10) {
    line(ctx, (x0 + x1) / 2, iy0, (x0 + x1) / 2, iy1, cs(frame, 0.8), Math.max(0.8, fw * 0.5));
    return;
  }
  const step = clampN(Math.min(w, h) / 5, 3, 7);
  ctx.save();
  ctx.beginPath();
  ctx.rect(ix0, iy0, ix1 - ix0, iy1 - iy0);
  ctx.clip();
  ctx.beginPath();
  if (pattern === 1) {
    for (let d = -h; d < w + h; d += step * 1.2) {
      ctx.moveTo(ix0 + d, iy0);
      ctx.lineTo(ix0 + d + h, iy1);
      ctx.moveTo(ix0 + d + h, iy0);
      ctx.lineTo(ix0 + d, iy1);
    }
  } else if (pattern === 2) {
    for (let x = ix0 + step * 0.6; x < ix1; x += step * 0.6) {
      ctx.moveTo(x, iy0);
      ctx.lineTo(x, iy1);
    }
    ctx.moveTo(ix0, (iy0 + iy1) / 2);
    ctx.lineTo(ix1, (iy0 + iy1) / 2);
  } else {
    for (let x = ix0 + step; x < ix1 - 1; x += step) {
      ctx.moveTo(x, iy0);
      ctx.lineTo(x, iy1);
    }
    for (let y = iy0 + step; y < iy1 - 1; y += step) {
      ctx.moveTo(ix0, y);
      ctx.lineTo(ix1, y);
    }
    if (pattern === 3) ctx.rect(ix0 + step * 0.5, iy0 + step * 0.5, ix1 - ix0 - step, iy1 - iy0 - step);
  }
  ctx.strokeStyle = cs(frame, 0.85);
  ctx.lineWidth = clampN(step * 0.2, 0.7, 1.6);
  ctx.stroke();
  ctx.restore();
  // Inner shadow from the top-left frame.
  line(ctx, ix0, iy0 + 0.5, ix1, iy0 + 0.5, 'rgba(30,20,10,0.35)', Math.max(0.8, fw * 0.6));
}

/** A double-leaf door; `studs` adds gold door nails. */
export function door(p: Paint, x0: number, y0: number, x1: number, y1: number, color: Rgba, studs: boolean): void {
  const { ctx } = p;
  const fw = clampN((x1 - x0) * 0.08, 1, 5);
  box(p, x0 - fw, y0 - fw, x1 + fw, y1, cs(color, 0.55));
  const mid = (x0 + x1) / 2;
  for (const [a, b] of [[x0, mid], [mid, x1]] as const) box(p, a, y0, b, y1, dshade(ctx, color, a, y0, b, y1, 1.1, 0.7), INK, p.lw * 0.8);
  if (studs && p.fine && x1 - x0 > 14) {
    const r = clampN((x1 - x0) * 0.025, 0.7, 2.2);
    ctx.beginPath();
    for (let j = 1; j <= 4; j++) {
      const y = lerp(y0, y1, j / 5);
      for (const x of [lerp(x0, mid, 0.33), lerp(x0, mid, 0.66), lerp(mid, x1, 0.33), lerp(mid, x1, 0.66)]) {
        ctx.moveTo(x + r, y);
        ctx.arc(x, y, r, 0, Math.PI * 2);
      }
    }
    ctx.fillStyle = 'rgba(232,190,90,0.95)';
    ctx.fill();
  } else if (p.fine) {
    line(ctx, x0 + 1, lerp(y0, y1, 0.45), x1 - 1, lerp(y0, y1, 0.45), cs(color, 0.6), Math.max(0.7, fw * 0.4));
  }
}

/** Stone stairs rising from y1 to y0, each tread lit on top. */
export function stairs(p: Paint, x0: number, x1: number, y0: number, y1: number, n: number, color: Rgba, inset = 0.06): void {
  const { ctx } = p;
  const count = Math.max(1, Math.min(n, Math.floor((y1 - y0) / 2.5)));
  const rise = (y1 - y0) / count;
  for (let i = 0; i < count; i++) {
    const t = i / count;
    const ya = y0 + rise * i;
    const shrink = (x1 - x0) * inset * (1 - t);
    const xa = x0 + shrink;
    const xb = x1 - shrink;
    box(p, xa, ya, xb, ya + rise, vshade(ctx, color, ya, ya + rise, 1.0, 0.68), INK_SOFT, Math.max(0.5, p.lw * 0.6));
    line(ctx, xa + 0.5, ya + 0.6, xb - 0.5, ya + 0.6, cs(color, 1.45, 0.9), Math.max(0.7, rise * 0.22));
  }
}

/** A red paper lantern with gold caps and tassel; sways with `frame`. */
export function lantern(p: Paint, x: number, y: number, r: number, color: Rgba = [0.78, 0.16, 0.1, 1]): void {
  const { ctx } = p;
  const sway = Math.sin((p.frame + p.seed % 7) * 0.7) * r * 0.08;
  const cx = x + sway;
  line(ctx, x, y - r * 1.6, cx, y - r * 0.9, INK, Math.max(0.6, r * 0.08));
  ctx.beginPath();
  ctx.ellipse(cx, y, r * 0.85, r, 0, 0, Math.PI * 2);
  const g = ctx.createRadialGradient(cx - r * 0.3, y - r * 0.35, r * 0.1, cx, y, r * 1.1);
  g.addColorStop(0, 'rgba(255,214,140,1)');
  g.addColorStop(0.45, cs(color, 1.05));
  g.addColorStop(1, cs(color, 0.55));
  ctx.fillStyle = g;
  ctx.fill();
  ctx.strokeStyle = INK;
  ctx.lineWidth = p.lw * 0.8;
  ctx.stroke();
  box(p, cx - r * 0.45, y - r * 1.05, cx + r * 0.45, y - r * 0.8, 'rgba(214,168,64,1)', INK, p.lw * 0.5);
  box(p, cx - r * 0.45, y + r * 0.8, cx + r * 0.45, y + r * 1.05, 'rgba(214,168,64,1)', INK, p.lw * 0.5);
  line(ctx, cx, y + r * 1.05, cx, y + r * 1.7, 'rgba(200,40,30,0.9)', Math.max(0.8, r * 0.2));
}

/** A blank lacquer plaque with a gold border (no text). */
export function plaque(p: Paint, x0: number, y0: number, x1: number, y1: number, ground: Rgba = [0.16, 0.12, 0.1, 1]): void {
  const { ctx } = p;
  const b = clampN(Math.min(x1 - x0, y1 - y0) * 0.14, 1, 5);
  box(p, x0, y0, x1, y1, grad(ctx, x0, y0, x1, y1, [[0, 'rgba(250,214,120,1)'], [1, 'rgba(168,118,40,1)']]));
  box(p, x0 + b, y0 + b, x1 - b, y1 - b, dshade(ctx, ground, x0, y0, x1, y1, 1.6, 0.8), 'rgba(120,80,20,0.8)', p.lw * 0.6);
}

/** A railing: top rail, bottom rail and balusters every `step` px. */
export function railing(p: Paint, x0: number, x1: number, y0: number, y1: number, color: Rgba, step: number): void {
  const { ctx } = p;
  const rh = Math.max(1, (y1 - y0) * 0.18);
  ctx.beginPath();
  const n = Math.max(2, Math.round((x1 - x0) / Math.max(3, step)));
  for (let i = 0; i <= n; i++) {
    const x = lerp(x0, x1, i / n);
    ctx.rect(x - rh * 0.4, y0, rh * 0.8, y1 - y0);
  }
  ctx.fillStyle = cs(color, 0.8);
  ctx.fill();
  box(p, x0, y0, x1, y0 + rh, vshade(ctx, color, y0, y0 + rh, 1.3, 0.85), INK, p.lw * 0.7);
  box(p, x0, y1 - rh, x1, y1, vshade(ctx, color, y1 - rh, y1, 1.0, 0.7), INK, p.lw * 0.7);
}
