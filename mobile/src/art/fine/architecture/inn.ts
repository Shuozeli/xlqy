// Inns, taverns and shops (客栈 酒楼 店 铺 楼): two storeys, waist eave,
// balcony railing, a hanging blank signboard, a cloth banner and lanterns.

import { layout, storey } from './body';
import { groundShadow, lantern, plaque, plinth, railing } from './parts';
import { hipRoof } from './roofs';
import { clampN, cs, grad, INK, line, ROOF, shape, STONE, TIMBER, tone, WALL, type Paint, type Rgba } from './style';

export function paintInn(p: Paint): void {
  const { rng } = p;
  const L = layout(p, 0.13);
  const H = L.height;
  const plinthH = H * 0.06;
  const eaveY = L.top + H * 0.3;
  const mid = L.top + H * 0.6;
  const wallBot = L.ground - plinthH;
  const roofColor = tone(p, rng.next() < 0.6 ? ROOF.slate : ROOF.grey, 0.2);
  const timber = tone(p, rng.next() < 0.6 ? TIMBER.red : TIMBER.brown, 0.08);
  const wallColor = tone(p, rng.next() < 0.5 ? WALL.plaster : WALL.wood, 0.1);
  const bays = Math.max(2, Math.min(5, Math.round((L.fx1 - L.fx0) / Math.max(1, H * 0.38))));
  const fw = L.fx1 - L.fx0;
  groundShadow(p, L.fx0, L.fx1 + L.depth, L.ground, Math.max(2, H * 0.04));
  plinth(p, L.fx0 - fw * 0.02, L.fx1 + fw * 0.02, wallBot, L.ground, L.depth * 0.85, tone(p, STONE, 0.1));
  const base = { depth: L.depth * 0.8, wall: wallColor, timber, bays, doorColor: TIMBER.dark, studs: false, pattern: Math.floor(rng.next() * 4), band: [0.2, 0.42, 0.4, 1] as Rgba };
  storey(p, { ...base, x0: L.fx0, x1: L.fx1, y0: mid + H * 0.03, y1: wallBot, doorBay: Math.floor(bays / 2), glow: 1, steps: plinthH * 0.9 });
  const ux0 = L.fx0 + fw * 0.04;
  const ux1 = L.fx1 - fw * 0.02;
  storey(p, { ...base, x0: ux0, x1: ux1, y0: eaveY - H * 0.02, y1: mid, doorBay: -1, glow: rng.next() < 0.5 ? 1 : 0, steps: 0 });
  // Balcony railing across the upper storey, then the waist eave below it.
  railing(p, ux0 - fw * 0.02, ux1 + fw * 0.02, mid - H * 0.085, mid, timber, clampN(H * 0.035, 3, 9));
  hipRoof(p, { x0: L.fx0 - fw * 0.05, x1: L.fx1 + fw * 0.02, eaveY: mid + H * 0.07, ridgeY: mid - H * 0.005, inset: 0, depth: L.depth * 0.8, lift: clampN(H * 0.025, 1, 10), color: roofColor, ornament: false });
  hipRoof(p, { x0: L.rx0, x1: L.rx1, eaveY, ridgeY: L.top + H * 0.05, inset: (L.rx1 - L.rx0) * 0.1, depth: L.depth, lift: clampN(H * 0.04, 1, 18), color: roofColor });
  // Signboard hanging under the top eave.
  const sw = fw * 0.36;
  const cx = (L.fx0 + L.fx1) / 2;
  const sy = eaveY + H * 0.012;
  const sh = clampN(H * 0.075, 3, 46);
  if (p.fine) {
    line(p.ctx, cx - sw * 0.35, eaveY - H * 0.01, cx - sw * 0.35, sy, INK, p.lw);
    line(p.ctx, cx + sw * 0.35, eaveY - H * 0.01, cx + sw * 0.35, sy, INK, p.lw);
  }
  plaque(p, cx - sw / 2, sy, cx + sw / 2, sy + sh);
  banner(p, L.fx0 + fw * 0.14, mid + H * 0.07, H * 0.26, fw * 0.11);
  if (p.fine) {
    const r = clampN(H * 0.035, 2, 12);
    for (const t of [0.08, 0.92]) lantern(p, L.fx0 + fw * t, mid + H * 0.07 + r * 2, r);
    for (const t of [0.15, 0.85]) lantern(p, L.fx0 + fw * t, eaveY + r * 1.9, r);
  }
}

/** A cloth shop banner (幌子) hanging from an arm at the facade's left. */
function banner(p: Paint, x: number, y: number, h: number, w: number): void {
  const { ctx, rng } = p;
  const cloth: Rgba = rng.next() < 0.5 ? [0.9, 0.86, 0.76, 1] : rng.next() < 0.5 ? [0.32, 0.42, 0.62, 1] : [0.72, 0.18, 0.14, 1];
  const arm = w * 1.1;
  line(ctx, x, y, x - arm, y, cs(TIMBER.brown, 0.8), Math.max(1, w * 0.08));
  const wave = Math.sin(p.frame * 0.6 + p.seed) * w * 0.06;
  const x1 = x - arm * 0.1;
  const x0 = x1 - w;
  shape(p, [[x0, y], [x1, y], [x1 + wave, y + h], [x0 + (x1 - x0) * 0.5 + wave, y + h * 0.88], [x0 + wave, y + h]], grad(ctx, x0, y, x1, y + h, [[0, cs(cloth, 1.12)], [1, cs(cloth, 0.72)]]));
  if (h > 20) {
    const b = w * 0.12;
    shape(p, [[x0 + b, y + b], [x1 - b, y + b], [x1 - b + wave, y + h * 0.82], [x0 + b + wave, y + h * 0.82]], 'rgba(0,0,0,0)', cs(cloth, 0.55), Math.max(0.7, b * 0.35));
  }
}
