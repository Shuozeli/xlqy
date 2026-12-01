// Hand weapons for upright monsters: axe, dao blade, sword, hammer, spear
// (halberd) and staff, drawn in creature space from the gripping hand.

import { alpha, mix, shade, type Rgba } from '../../color';
import type { Pt } from './kit';
import type { Look } from './biped';
import type { Sc } from './scene';

export type Weapon = 'axe' | 'blade' | 'sword' | 'hammer' | 'spear' | 'staff' | 'none';

const STEEL: Rgba = [0.8, 0.83, 0.88, 1];
const WOOD: Rgba = [0.46, 0.3, 0.17, 1];
const LEN: Record<Weapon, number> = { axe: 34, blade: 30, sword: 34, hammer: 32, spear: 56, staff: 50, none: 0 };

/** Draw `kind` gripped at H (creature-space hF, hl, hH) pointing at angle `a` (forward-up plane). */
export function weapon(sc: Sc, kind: Weapon, H: Pt, hF: number, hl: number, hH: number, a: number, look: Look): void {
  const { rig, pen, mo } = sc;
  const len = LEN[kind];
  const ca = Math.cos(a);
  const sa = Math.sin(a);
  const at = (k: number) => rig.p(hF + ca * len * k, hl, hH + sa * len * k);
  const tip = at(1);
  const butt = at(kind === 'spear' || kind === 'staff' ? -0.35 : -0.12);
  let dx = tip.x - H.x;
  let dy = tip.y - H.y;
  const m = Math.hypot(dx, dy) || 1;
  dx /= m;
  dy /= m;
  let nx = -dy;
  let ny = dx;
  const fw = rig.fwd();
  if (nx * fw[0] + ny * (Math.abs(fw[0]) < 0.3 ? 1 : fw[1]) < 0) {
    nx = -nx;
    ny = -ny;
  }
  const steel = mix(STEEL, look.trim, 0.12);
  // Motion trail during the down-swing.
  if (mo.pose === 'attack' && mo.ph > 0.38 && mo.ph < 0.68) {
    const back = rig.p(hF + Math.cos(a + 0.9) * len, hl, hH + Math.sin(a + 0.9) * len);
    pen.begin().poly([H.x, H.y, back.x, back.y, tip.x, tip.y], true).paint(alpha([1, 0.97, 0.9, 1], 0.28));
  }
  if (kind === 'blade' || kind === 'sword') {
    const w = kind === 'blade' ? 3.4 : 1.6;
    const base = at(0.12);
    pen.begin().poly([base.x + nx * w * 0.5, base.y + ny * w * 0.5, tip.x + nx * w * (kind === 'blade' ? 0.9 : 0), tip.y + ny * w * (kind === 'blade' ? 0.9 : 0), tip.x - dx * w, tip.y - dy * w, base.x - nx * w * 0.5, base.y - ny * w * 0.5]);
    pen.body(steel, { lit: 1.2, lwk: 0.6 });
    pen.begin().line([base.x, base.y, tip.x - dx * w * 1.2, tip.y - dy * w * 1.2]).ink(alpha([1, 1, 1, 1], 0.55), 0.5);
    pen.begin().tube(base.x - nx * 3.2, base.y - ny * 3.2, 0.9, base.x + nx * 3.2, base.y + ny * 3.2, 0.9);
    pen.body([0.9, 0.72, 0.3, 1], { lwk: 0.5 });
    pen.begin().tube(butt.x, butt.y, 1, base.x, base.y, 1).body(shade(look.trim, 0.6), { lwk: 0.5 });
    return;
  }
  pen.begin().tube(butt.x, butt.y, 1.3, tip.x, tip.y, 1.1);
  pen.body(kind === 'staff' ? WOOD : shade(WOOD, 0.85), { lwk: 0.6 });
  if (kind === 'axe') {
    const c = at(0.82);
    pen.begin().poly([c.x - dx * 6, c.y - dy * 6, c.x + nx * 11 - dx * 9, c.y + ny * 11 - dy * 9, c.x + nx * 13, c.y + ny * 13, c.x + nx * 11 + dx * 9, c.y + ny * 11 + dy * 9, c.x + dx * 6, c.y + dy * 6], true);
    pen.body(steel, { lit: 1.2, lwk: 0.7 });
    pen.begin().line([c.x + nx * 10.5 - dx * 7, c.y + ny * 10.5 - dy * 7, c.x + nx * 12.2, c.y + ny * 12.2, c.x + nx * 10.5 + dx * 7, c.y + ny * 10.5 + dy * 7], true).ink([1, 1, 1, 0.7], 0.7);
  } else if (kind === 'hammer') {
    const c = at(0.9);
    pen.begin().poly([c.x - dx * 6 - nx * 8, c.y - dy * 6 - ny * 8, c.x - dx * 6 + nx * 8, c.y - dy * 6 + ny * 8, c.x + dx * 6 + nx * 8, c.y + dy * 6 + ny * 8, c.x + dx * 6 - nx * 8, c.y + dy * 6 - ny * 8], true);
    pen.body(shade(steel, 0.75), { lit: 1, lwk: 0.8 });
    pen.begin().line([c.x - nx * 8, c.y - ny * 8, c.x + nx * 8, c.y + ny * 8]).ink(look.trim, 1.4);
  } else if (kind === 'spear') {
    const c = at(0.86);
    pen.begin().poly([c.x - nx * 2.4, c.y - ny * 2.4, tip.x + dx * 6, tip.y + dy * 6, c.x + nx * 2.4, c.y + ny * 2.4]);
    pen.body(steel, { lit: 1.2, lwk: 0.6 });
    pen.begin().poly([c.x, c.y, c.x + nx * 8 - dx * 5, c.y + ny * 8 - dy * 5, c.x + nx * 5 - dx * 9, c.y + ny * 5 - dy * 9], true);
    pen.body(steel, { lit: 1, lwk: 0.6 });
    pen.begin().circle(c.x - dx * 2, c.y - dy * 2, 1.8).paint([0.8, 0.15, 0.12, 1]);
  } else if (kind === 'staff') {
    pen.glow(tip.x, tip.y, 8, 8, alpha(mix(sc.pal.accent, [0.6, 0.9, 1, 1], 0.5), 0.7));
    pen.begin().circle(tip.x, tip.y, 3.4).body(mix(sc.pal.accent, [0.7, 0.95, 1, 1], 0.5), { lit: 1.4, lwk: 0.5 });
    pen.begin().circle(tip.x - 1, tip.y - 1.1, 1).paint([1, 1, 1, 0.9]);
  }
}
