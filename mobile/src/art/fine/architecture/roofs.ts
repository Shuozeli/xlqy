// Whole roofs built from slopes: hip-and-gable (seen from the south-east)
// and pointed 攒尖 roofs.

import { drawSlope, eaveTip, edgeCtrl, ridge } from './roof';
import { clampN, cs, INK, lerp, type Paint, type Pt, type Rgba } from './style';

export interface HipRoof {
  /** Eave tips of the front plane. */
  x0: number;
  x1: number;
  eaveY: number;
  ridgeY: number;
  /** Ridge inset from each front tip. */
  inset: number;
  /** Width of the visible side (east) plane. */
  depth: number;
  lift: number;
  color: Rgba;
  thatch?: boolean;
  ornament?: boolean;
  gold?: boolean;
}

/** A hip-and-gable roof seen from the south-east: front plane + right side. */
export function hipRoof(p: Paint, r: HipRoof): void {
  const tipY = r.eaveY - r.lift;
  const a: Pt = [r.x0 + r.inset, r.ridgeY];
  const b: Pt = [r.x1 - r.inset * 0.6, r.ridgeY];
  const l: Pt = [r.x0, tipY];
  const fr: Pt = [r.x1 - r.depth * 0.15, tipY];
  const side: Pt = [r.x1 + r.depth, tipY - r.depth * 0.45];
  const sag = r.thatch ? r.lift * 0.3 : r.lift;
  if (r.depth > 1) {
    drawSlope(p, { t0: b, t1: [b[0] + r.depth * 0.55, r.ridgeY - r.depth * 0.22], l: fr, r: side, sag: sag * 0.35, color: r.color, light: 0.72, thatch: r.thatch });
  }
  drawSlope(p, { t0: a, t1: b, l, r: fr, sag, color: r.color, light: 1, thatch: r.thatch });
  const rw = clampN((r.eaveY - r.ridgeY) * 0.13, 1.5, 9);
  ridge(p, a, [b[0] + r.depth * 0.55, r.ridgeY - r.depth * 0.22], rw, r.color, r.ornament !== false && !r.thatch, r.gold);
  if (!r.thatch && r.lift > 1.5) {
    eaveTip(p, l, -1, r.lift * 1.1, r.color);
    eaveTip(p, side, 1, r.lift * 1.1, r.color);
  }
}

/** A pointed 攒尖 roof: apex over a polygonal eave split into two lit faces. */
export function pointedRoof(p: Paint, apex: Pt, x0: number, x1: number, eaveY: number, lift: number, color: Rgba, gold = false): void {
  const l: Pt = [x0, eaveY - lift];
  const r: Pt = [x1, eaveY - lift];
  const m: Pt = [lerp(x0, x1, 0.45), eaveY + lift * 0.2];
  drawSlope(p, { t0: apex, t1: apex, l: m, r, sag: lift * 0.35, color, light: 0.75 });
  drawSlope(p, { t0: apex, t1: apex, l, r: m, sag: lift * 0.35, color, light: 1.05 });
  const { ctx } = p;
  const mc = edgeCtrl(apex, m);
  ctx.beginPath();
  ctx.moveTo(apex[0], apex[1]);
  ctx.quadraticCurveTo(mc[0], mc[1], m[0], m[1]);
  ctx.strokeStyle = cs(color, 0.5);
  ctx.lineWidth = clampN((eaveY - apex[1]) * 0.06, 1.2, 6);
  ctx.stroke();
  if (lift > 1.5) {
    eaveTip(p, l, -1, lift * 1.2, color);
    eaveTip(p, r, 1, lift * 1.2, color);
  }
  // Finial (宝顶).
  const fr = clampN((x1 - x0) * 0.045, 1.5, 10);
  ctx.beginPath();
  ctx.ellipse(apex[0], apex[1] - fr * 0.9, fr * 0.7, fr, 0, 0, Math.PI * 2);
  ctx.fillStyle = gold ? cs([0.87, 0.7, 0.28, 1], 1.05) : cs(color, 0.6);
  ctx.fill();
  ctx.strokeStyle = INK;
  ctx.lineWidth = p.lw;
  ctx.stroke();
}
