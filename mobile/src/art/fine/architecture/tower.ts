// Pagodas (塔): tapering octagonal tiers with flared eaves and a ringed
// spire. Pavilions (亭): open hexagonal frame, pillars, railing, 攒尖 roof.

import { layout } from './body';
import { groundShadow, lattice, plinth, post, railing, stairs } from './parts';
import { drawSlope, eaveTip } from './roof';
import { pointedRoof } from './roofs';
import { clampN, cs, grad, INK, lerp, poly, ROOF, shape, STONE, TIMBER, tone, WALL, type Paint, type Pt, type Rgba } from './style';

/** Three visible faces of an octagonal body: lit left, front, dark right. */
function octBody(p: Paint, x0: number, x1: number, y0: number, y1: number, color: Rgba): void {
  const w = x1 - x0;
  const a = x0 + w * 0.22;
  const b = x1 - w * 0.22;
  shape(p, [[x0, y0 + w * 0.03], [a, y0], [a, y1], [x0, y1 - w * 0.03]], cs(color, 1.12));
  shape(p, [[a, y0], [b, y0], [b, y1], [a, y1]], grad(p.ctx, a, y0, b, y1, [[0, cs(color, 1)], [1, cs(color, 0.85)]]));
  shape(p, [[b, y0], [x1, y0 + w * 0.03], [x1, y1 - w * 0.03], [b, y1]], cs(color, 0.62));
}

/** An arched opening (dark niche lit at its lower right lip). */
function arch(p: Paint, cx: number, y0: number, y1: number, w: number): void {
  const { ctx } = p;
  const r = w / 2;
  ctx.beginPath();
  ctx.moveTo(cx - r, y1);
  ctx.lineTo(cx - r, y0 + r);
  ctx.arc(cx, y0 + r, r, Math.PI, 0);
  ctx.lineTo(cx + r, y1);
  ctx.closePath();
  ctx.fillStyle = grad(ctx, cx, y0, cx, y1, [[0, 'rgba(20,14,12,0.95)'], [1, 'rgba(60,40,30,0.9)']]);
  ctx.fill();
  ctx.strokeStyle = INK;
  ctx.lineWidth = p.lw;
  ctx.stroke();
}

/** A flared tier roof: two faces from the body above to the eave below. */
function tierRoof(p: Paint, cx: number, topW: number, topY: number, eaveW: number, eaveY: number, lift: number, color: Rgba): void {
  const t0: Pt = [cx - topW / 2, topY];
  const tm: Pt = [cx + topW * 0.1, topY];
  const t1: Pt = [cx + topW / 2, topY];
  const l: Pt = [cx - eaveW / 2, eaveY - lift];
  const m: Pt = [cx + eaveW * 0.06, eaveY + lift * 0.25];
  const r: Pt = [cx + eaveW / 2, eaveY - lift];
  drawSlope(p, { t0: tm, t1, l: m, r, sag: lift * 0.3, color, light: 0.72 });
  drawSlope(p, { t0, t1: tm, l, r: m, sag: lift * 0.3, color, light: 1.05 });
  if (lift > 1.2) {
    eaveTip(p, l, -1, lift, color);
    eaveTip(p, r, 1, lift, color);
  }
}

export function paintPagoda(p: Paint): void {
  const L = layout(p, 0);
  const s = p.sil;
  const cx = (s.x0 + s.x1) / 2;
  const W = (s.x1 - s.x0) * 0.98;
  const H = L.height;
  const tiers = clampN(Math.round(H / Math.max(1, W * 0.42)) | 1, 3, 13);
  const roofColor = tone(p, p.rng.next() < 0.6 ? ROOF.grey : ROOF.green, 0.2);
  const body = tone(p, p.rng.next() < 0.5 ? WALL.plaster : WALL.ochre, 0.12);
  const spireH = H * 0.14;
  const baseH = H * 0.05;
  groundShadow(p, cx - W * 0.4, cx + W * 0.4, L.ground, Math.max(2, H * 0.025));
  plinth(p, cx - W * 0.4, cx + W * 0.34, L.ground - baseH, L.ground, W * 0.06, tone(p, STONE, 0.1));
  // Tier heights shrink upward geometrically.
  const k = 0.88;
  let sum = 0;
  for (let i = 0; i < tiers; i++) sum += k ** i;
  const unit = (H - spireH - baseH) / sum;
  let y1 = L.ground - baseH;
  for (let i = 0; i < tiers; i++) {
    const th = unit * k ** i;
    const f = i / Math.max(1, tiers - 1);
    const bw = W * lerp(0.62, 0.36, f);
    const ew = W * lerp(0.98, 0.6, f);
    const eaveY = y1 - th * 0.72;
    octBody(p, cx - bw / 2, cx + bw / 2, y1 - th, y1, body);
    if (th > 10) arch(p, cx, y1 - th * 0.62, y1 - th * 0.08, Math.min(bw * 0.22, th * 0.35));
    if (p.fine && th > 22) {
      const ww = bw * 0.1;
      lattice(p, cx - bw * 0.43, y1 - th * 0.55, cx - bw * 0.43 + ww, y1 - th * 0.2, TIMBER.brown, 2);
      lattice(p, cx + bw * 0.33, y1 - th * 0.55, cx + bw * 0.33 + ww, y1 - th * 0.2, TIMBER.brown, 2);
    }
    tierRoof(p, cx, bw * 0.8, eaveY - th * 0.28, ew, eaveY, clampN(th * 0.13, 1, 14), roofColor);
    y1 = eaveY - th * 0.22;
  }
  spire(p, cx, y1, L.top, W);
}

function spire(p: Paint, cx: number, y1: number, top: number, W: number): void {
  const { ctx } = p;
  const h = y1 - top;
  const pw = clampN(W * 0.03, 1, 6);
  shape(p, [[cx - pw / 2, y1], [cx - pw / 2, top + h * 0.1], [cx + pw / 2, top + h * 0.1], [cx + pw / 2, y1]], cs(GOLDISH, 0.8));
  const rings = Math.max(2, Math.min(9, Math.round(h / 6)));
  ctx.beginPath();
  for (let i = 0; i < rings; i++) {
    const y = lerp(y1 - h * 0.12, top + h * 0.3, i / Math.max(1, rings - 1));
    const rw = W * lerp(0.08, 0.04, i / rings);
    ctx.moveTo(cx + rw, y);
    ctx.ellipse(cx, y, rw, rw * 0.32, 0, 0, Math.PI * 2);
  }
  ctx.fillStyle = grad(ctx, cx - W * 0.08, 0, cx + W * 0.08, 0, [[0, cs(GOLDISH, 1.3)], [1, cs(GOLDISH, 0.6)]]);
  ctx.fill();
  ctx.strokeStyle = INK;
  ctx.lineWidth = p.lw * 0.7;
  ctx.stroke();
  // Gourd finial.
  const r = clampN(W * 0.035, 1.2, 10);
  ctx.beginPath();
  ctx.arc(cx, top + h * 0.2, r, 0, Math.PI * 2);
  ctx.moveTo(cx + r * 0.6, top + r * 0.7);
  ctx.arc(cx, top + r * 0.7, r * 0.6, 0, Math.PI * 2);
  ctx.fillStyle = cs(GOLDISH, 1.15);
  ctx.fill();
  ctx.stroke();
}

const GOLDISH: Rgba = [0.8, 0.62, 0.26, 1];

export function paintPavilion(p: Paint): void {
  const { ctx, rng } = p;
  const L = layout(p, 0);
  const s = p.sil;
  const W = s.x1 - s.x0;
  const H = L.height;
  const hex = rng.next() < 0.6;
  const roofColor = tone(p, rng.next() < 0.5 ? ROOF.slate : ROOF.green, 0.2);
  const timber = tone(p, rng.next() < 0.7 ? TIMBER.red : TIMBER.brown, 0.08);
  const baseH = H * 0.08;
  const floorY = L.ground - baseH;
  const eaveY = L.top + H * 0.5;
  const x0 = s.x0 + W * 0.14;
  const x1 = s.x1 - W * 0.14;
  groundShadow(p, x0, x1, L.ground, Math.max(2, H * 0.04));
  plinth(p, x0 - W * 0.04, x1 - W * 0.02, floorY, L.ground, W * 0.06, tone(p, STONE, 0.1));
  // Shaded interior and back pillars.
  poly(ctx, [[x0, eaveY], [x1, eaveY], [x1, floorY], [x0, floorY]]);
  ctx.fillStyle = grad(ctx, 0, eaveY, 0, floorY, [[0, 'rgba(40,30,24,0.88)'], [1, 'rgba(118,100,80,0.6)']]);
  ctx.fill();
  const pw = clampN(W * 0.04, 1.5, 12);
  for (const t of hex ? [0.3, 0.7] : [0.5]) post(p, lerp(x0, x1, t), eaveY, floorY - baseH * 0.4, pw * 0.8, [timber[0] * 0.6, timber[1] * 0.6, timber[2] * 0.6, 1]);
  const front = hex ? [0, 0.22, 0.78, 1] : [0, 1];
  railing(p, x0, x1, floorY - (floorY - eaveY) * 0.28, floorY, timber, clampN(H * 0.04, 3, 10));
  for (const t of front) post(p, lerp(x0 + pw / 2, x1 - pw / 2, t), eaveY, floorY, pw, timber);
  stairs(p, lerp(x0, x1, 0.38), lerp(x0, x1, 0.62), floorY, L.ground, 3, tone(p, STONE, 0.06), 0.02);
  pointedRoof(p, [lerp(s.x0, s.x1, 0.48), L.top + H * 0.06], s.x0 + W * 0.02, s.x1 - W * 0.02, eaveY, clampN(H * 0.06, 1.2, 18), roofColor);
}
