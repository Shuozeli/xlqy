// Butterflies and moths: four patterned wings (gradient, dark border with
// pale dots, veins, eyespots) flapping around a segmented body with clubbed
// antennae; the colour scheme follows the name (red, blue, blood, flower).

import { alpha, mix, shade, type Rgba } from '../../color';
import type { Pt } from './kit';
import { eyes } from './parts';
import type { Sc } from './scene';

interface Scheme {
  inner: Rgba;
  outer: Rgba;
  border: Rgba;
  spot: Rgba;
  eye: Rgba;
}

function schemeOf(sc: Sc): Scheme {
  const n = sc.name;
  const { pal } = sc;
  if (/蓝/.test(n)) return { inner: [0.55, 0.85, 1, 1], outer: [0.12, 0.35, 0.85, 1], border: [0.05, 0.08, 0.2, 1], spot: [0.85, 0.95, 1, 1], eye: [0.2, 0.8, 0.95, 1] };
  if (/血|赤/.test(n)) return { inner: [1, 0.45, 0.3, 1], outer: [0.62, 0.04, 0.08, 1], border: [0.12, 0.02, 0.04, 1], spot: [1, 0.8, 0.6, 1], eye: [1, 0.8, 0.2, 1] };
  if (/红/.test(n)) return { inner: [1, 0.55, 0.35, 1], outer: [0.85, 0.14, 0.12, 1], border: [0.12, 0.05, 0.06, 1], spot: [1, 0.95, 0.85, 1], eye: [0.25, 0.25, 0.75, 1] };
  if (/花|彩|魔/.test(n)) return { inner: [1, 0.92, 0.45, 1], outer: [0.88, 0.32, 0.62, 1], border: [0.2, 0.08, 0.25, 1], spot: [0.6, 0.95, 0.9, 1], eye: [0.25, 0.55, 0.95, 1] };
  return { inner: mix(pal.base, [1, 0.95, 0.7, 1], 0.5), outer: pal.base, border: shade(pal.dark, 0.35), spot: [1, 0.97, 0.88, 1], eye: pal.accent };
}

export function butterfly(sc: Sc): void {
  const { rig, pen, mo, L } = sc;
  const sch = schemeOf(sc);
  const dead = mo.dead;
  const bh = dead ? 3 : 46 + Math.sin(mo.t * 2) * 4 - Math.max(mo.strike, 0) * 10;
  rig.df += Math.max(mo.strike, 0) * 10 - mo.recoil * 6;
  const a = dead ? 0.05 : mo.pose === 'hurt' ? 1.35 : Math.sin(mo.t * (mo.gait ? 3 : 2)) * 0.5 + 0.95;
  const span = 44;
  const wingPts = (side: number, fore: boolean): Pt[] => {
    const c = Math.cos(a);
    const s = Math.sin(a);
    const P = (ff: number, ll: number) => rig.p(ff, side * (1.5 + ll * c), bh + ll * s);
    return fore
      ? [P(1, 0), P(6, span * 0.35), P(9, span * 0.75), P(4, span * 1.0), P(-6, span * 0.95), P(-5, span * 0.45), P(-1, span * 0.1)]
      : [P(-1, 0), P(-4, span * 0.4), P(-12, span * 0.72), P(-20, span * 0.62), P(-22, span * 0.38), P(-10, span * 0.12)];
  };
  const drawWing = (side: number, fore: boolean) => {
    const pts = wingPts(side, fore);
    const flat = pts.flatMap((p) => [p.x, p.y]);
    pen.begin().poly(flat, true);
    pen.body(sch.outer, { line: sch.border, lit: 0.7 });
    pen.inside(() => {
      const root = pts[0];
      const mid = pts[fore ? 2 : 2];
      pen.glow(root.x, root.y, span * 0.7, span * 0.6, alpha(sch.inner, 0.9));
      pen.begin().poly(flat, true).ink(mix(sch.border, sch.outer, 0.15), 4);
      pen.begin();
      for (let i = 1; i < pts.length - 1; i++) pen.line([root.x, root.y, (root.x + pts[i].x) / 2, (root.y + pts[i].y) / 2 + 0.6, pts[i].x, pts[i].y], true);
      pen.ink(alpha(sch.border, 0.7), 0.55);
      pen.begin();
      for (let i = 1; i < pts.length; i++) {
        const p = pts[i];
        const q = pts[(i + 1) % pts.length];
        const x = p.x * 0.88 + root.x * 0.12;
        const y = p.y * 0.88 + root.y * 0.12;
        pen.circle(x, y, 1.4).circle((x + q.x * 0.88 + root.x * 0.12) / 2, (y + q.y * 0.88 + root.y * 0.12) / 2, 1);
      }
      pen.paint(sch.spot);
      const e = fore ? mid : pts[3];
      const ex = e.x * 0.6 + root.x * 0.4;
      const ey = e.y * 0.6 + root.y * 0.4;
      const r = fore ? 4 : 4.8;
      pen.begin().circle(ex, ey, r).paint(sch.border);
      pen.begin().circle(ex, ey, r * 0.72).paint(sch.eye);
      pen.begin().circle(ex - r * 0.2, ey - r * 0.2, r * 0.3).paint([1, 1, 1, 0.95]);
    });
  };
  for (const side of [-1, 1]) {
    const near = rig.vis(0, side, 0) > 0 || (Math.abs(rig.vy) > 0.9 && side > 0);
    const d = near ? 5 : -5;
    L.add(d - 0.1, () => drawWing(side, false));
    L.add(d, () => drawWing(side, true));
  }
  L.add(0, () => {
    const th = rig.p(0, 0, bh);
    const ab = rig.p(-17, 0, bh - 4);
    const hd = rig.p(5.5, 0, bh + 1);
    pen.begin().tube(th.x, th.y, 3.6, ab.x, ab.y, 1.6);
    pen.body(shade(sch.border, 1.6));
    pen.begin();
    for (let i = 1; i < 5; i++) {
      const p = rig.p(-i * 3.4, 0, bh - i * 0.8);
      pen.line([p.x - 2.4, p.y - 0.6, p.x + 2.4, p.y + 0.6]);
    }
    pen.ink(alpha(sch.spot, 0.6), 0.5);
    pen.begin().circle(th.x, th.y, 4.2).circle(hd.x, hd.y, 3.2).body(shade(sch.border, 1.8), { lit: 1 });
    pen.begin();
    for (const side of [-1, 1]) {
      const t = rig.p(12, side * 5, bh + 10 + Math.sin(mo.t * 2 + side) * 1);
      const m = rig.p(8, side * 3, bh + 7);
      pen.line([hd.x, hd.y, m.x, m.y, t.x, t.y], true);
    }
    pen.ink(shade(sch.border, 1.3), 0.6);
    for (const side of [-1, 1]) {
      const t = rig.p(12, side * 5, bh + 10 + Math.sin(mo.t * 2 + side) * 1);
      pen.begin().circle(t.x, t.y, 1.1).paint(sch.border);
    }
    eyes(sc, 5.5, 0, bh + 1.5, 3.2, 1.3, { spread: 0.9 });
    sc.crown = { x: hd.x, y: hd.y - 3, r: 3.5, d: hd.d };
  });
}
