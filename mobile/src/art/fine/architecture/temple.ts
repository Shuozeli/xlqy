// Halls (寺庙 门派 主体建筑 南天门 老君 黄鹤楼): a tall stone terrace with wide
// stairs, big red columns, ochre walls and a double (or triple) eave roof with
// golden ridge ornaments.

import { layout, storey } from './body';
import { groundShadow, plinth, plaque, railing, stairs } from './parts';
import { hipRoof } from './roofs';
import { clampN, lerp, ROOF, STONE, TIMBER, tone, WALL, type Paint, type Rgba } from './style';

function roofColorOf(p: Paint): Rgba {
  const [r, g, b] = p.hint;
  const pick = p.rng.next();
  if (r > b + 0.12 && g > b + 0.05) return pick < 0.7 ? ROOF.gold : ROOF.green;
  return pick < 0.4 ? ROOF.gold : pick < 0.6 ? ROOF.green : ROOF.slate;
}

export function paintTemple(p: Paint, name: string): void {
  const { rng } = p;
  const L = layout(p, 0.12);
  const H = L.height;
  const tall = H > (L.rx1 - L.rx0) * 1.05 || /黄鹤|楼/.test(name);
  const tiers = tall ? 3 : 2;
  const roofColor = tone(p, roofColorOf(p), 0.12);
  const gold = roofColor[0] > roofColor[2] + 0.2;
  const wallColor = tone(p, rng.next() < 0.55 ? WALL.ochre : WALL.yellow, 0.1);
  const column = tone(p, TIMBER.red, 0.05);
  const terraceH = H * (tall ? 0.09 : 0.14);
  const fw = L.fx1 - L.fx0;
  const terraceTop = L.ground - terraceH;
  groundShadow(p, L.fx0, L.fx1 + L.depth, L.ground, Math.max(2, H * 0.04));
  plinth(p, L.fx0 - fw * 0.04, L.fx1 + fw * 0.03, terraceTop, L.ground, L.depth * 0.9, tone(p, STONE, 0.08));
  if (p.fine && terraceH > 8) railing(p, L.fx0 - fw * 0.04, L.fx1 + fw * 0.03, terraceTop - terraceH * 0.3, terraceTop, [0.86, 0.84, 0.78, 1], clampN(terraceH * 0.45, 4, 14));
  // Tiers from the bottom up: each a storey band under its own eave.
  const roofTop = L.top + H * 0.05;
  const span = terraceTop - roofTop;
  const unit = span / (tiers + 0.55);
  const bays = Math.max(3, Math.min(7, Math.round(fw / Math.max(1, unit * 0.7)) | 1));
  let y1 = terraceTop - terraceH * 0.3;
  for (let t = 0; t < tiers; t++) {
    const shrink = fw * 0.09 * t;
    const x0 = L.fx0 + shrink;
    const x1 = L.fx1 - shrink * 0.7;
    const eaveY = t === tiers - 1 ? roofTop + unit * 0.75 : y1 - unit * (t === 0 ? 0.68 : 0.62);
    const y0 = eaveY - unit * 0.05;
    storey(p, {
      x0,
      x1,
      y0,
      y1,
      depth: L.depth * (0.8 - t * 0.1),
      wall: wallColor,
      timber: column,
      bays: Math.max(3, bays - t * 2),
      doorBay: t === 0 ? Math.floor(Math.max(3, bays) / 2) : -1,
      doorColor: column,
      studs: true,
      pattern: 1,
      glow: 0,
      band: [0.16, 0.42, 0.46, 1],
      steps: 0,
    });
    const rx0 = lerp(L.rx0, x0, 0.4) - fw * 0.03;
    const rx1 = lerp(L.rx1, x1, 0.4) + fw * 0.02;
    const top = t === tiers - 1;
    hipRoof(p, {
      x0: rx0,
      x1: rx1,
      eaveY,
      ridgeY: top ? roofTop : eaveY - unit * 0.32,
      inset: top ? (rx1 - rx0) * 0.16 : 0,
      depth: L.depth * (0.85 - t * 0.1),
      lift: clampN(unit * 0.12, 1.5, 22),
      color: roofColor,
      ornament: top,
      gold: true,
    });
    if (top && p.fine) {
      const pw = (x1 - x0) * 0.22;
      const cx = (x0 + x1) / 2;
      plaque(p, cx - pw / 2, eaveY + unit * 0.02, cx + pw / 2, eaveY + unit * 0.14, gold ? [0.14, 0.2, 0.36, 1] : [0.16, 0.12, 0.1, 1]);
    }
    y1 = eaveY - unit * 0.26;
  }
  // Wide front stairs up the terrace.
  const cx = (L.fx0 + L.fx1) / 2;
  const sw = fw * 0.36;
  stairs(p, cx - sw / 2, cx + sw / 2, terraceTop - terraceH * 0.3, L.ground, Math.max(3, Math.round(terraceH / 4)), tone(p, STONE, 0.06), 0.05);
}
