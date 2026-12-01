// Water creatures: floating fish (fins, scales, swishing tail), octopuses
// (mantle and curling suckered tentacles), crabs (wide carapace, stalk eyes,
// big claws) and shrimp soldiers (arched segmented tail, long feelers).

import { alpha, mix, shade, type Rgba } from '../../color';
import { bugLeg, gloss } from './bugs';
import { eyes, scales } from './parts';
import { lieFlat, lieSide, react, type Sc } from './scene';
import { chain } from './serpents';

export function fish(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieSide(sc, 12, 10);
  react(sc, 10);
  const rig = sc.rig;
  const bh = mo.dead ? 12 : 40 + Math.sin(mo.t * 2) * 3;
  const sw = Math.sin(mo.t * (mo.gait ? 3 : 1.5)) * 8;
  const fin = mix(pal.accent, pal.base, 0.4);
  const tail = rig.p(-26, sw * 0.4, bh);
  L.add(tail.d - 1, () => {
    const t1 = rig.p(-40, sw, bh + 12);
    const t2 = rig.p(-40, sw, bh - 12);
    const tm = rig.p(-35, sw * 0.8, bh);
    pen.begin().poly([tail.x, tail.y, t1.x, t1.y, tm.x, tm.y, t2.x, t2.y], true).body(alpha(fin, 0.92));
    pen.begin().line([tail.x, tail.y, t1.x, t1.y]).line([tail.x, tail.y, tm.x, tm.y]).line([tail.x, tail.y, t2.x, t2.y]).ink(shade(fin, 0.6), 0.6);
  });
  const c = rig.p(0, 0, bh);
  L.add(c.d, () => {
    const d0 = rig.p(6, 0, bh + 12);
    const d1 = rig.p(-14, 0, bh + 20);
    const d2 = rig.p(-20, 0, bh + 9);
    pen.begin().poly([d0.x, d0.y, d1.x, d1.y, d2.x, d2.y], true).body(fin);
    const a = rig.p(-20, sw * 0.2, bh);
    const b = rig.p(16, 0, bh);
    pen.begin().tube(a.x, a.y, 8, c.x, c.y, 14).tube(c.x, c.y, 14, b.x, b.y, 9);
    pen.body(pal.base);
    pen.inside(() => {
      pen.glow(c.x, c.y + 8, 22, 8, alpha(pal.belly, 0.9));
      scales(pen, c.x, c.y, 26, 14, 4, alpha(shade(pal.dark, 0.6), 0.5), 0.5);
      pen.begin().line([b.x - rig.vx * 8, b.y - 9, b.x - rig.vx * 10, b.y, b.x - rig.vx * 8, b.y + 9], true).ink(shade(pal.dark, 0.6), 0.9);
    });
    for (const side of [-1, 1]) {
      if (rig.vis(0, side, 0) < -0.1) continue;
      const p0 = rig.p(4, side * 12, bh - 4);
      const p1 = rig.p(-6, side * 18, bh - 10 + Math.sin(mo.t * 2) * 3);
      const p2 = rig.p(-2, side * 13, bh - 12);
      pen.begin().poly([p0.x, p0.y, p1.x, p1.y, p2.x, p2.y], true).body(alpha(fin, 0.9), { lwk: 0.6 });
    }
    eyes(sc, 12, 0, bh + 3, 9, 3.4, { spread: 0.95, sclera: true, up: 0.1 });
    const m = rig.p(19 + Math.max(mo.strike, 0) * 2, 0, bh - 2);
    if (rig.vis(1, 0, 0) > -0.3) pen.begin().ellipse(m.x, m.y, 2.4, 1.4 + Math.max(mo.strike, 0) * 2).paint([0.35, 0.1, 0.12, 1]);
    sc.crown = { x: c.x, y: c.y - 16, r: 6, d: c.d };
  });
}

export function octopus(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  react(sc, 6);
  const rig = sc.rig;
  const bh = mo.dead ? 12 : 44 + Math.sin(mo.t) * 2;
  for (let k = 0; k < 8; k++) {
    const a = (k / 8) * Math.PI * 2 + 0.2;
    const root = rig.p(Math.cos(a) * 8, Math.sin(a) * 8, bh - 14);
    L.add(root.d, () => {
      const pts: number[] = [];
      const rs: number[] = [];
      for (let i = 0; i <= 5; i++) {
        const t = i / 5;
        const curl = Math.sin(mo.t * 1.5 + k + t * 3) * 6 * t;
        const r = 8 + t * (mo.dead ? 30 : 16 + 10 * Math.max(0, Math.cos(a)) + Math.max(mo.strike, 0) * 14 * Math.max(0, Math.cos(a)));
        const p = rig.p(Math.cos(a) * r - Math.sin(a) * curl, Math.sin(a) * r + Math.cos(a) * curl, Math.max(1, (bh - 14) * (1 - t) + (t > 0.8 ? 3 * (t - 0.8) * 10 : 0)));
        pts.push(p.x, p.y);
        rs.push(4.2 * (1 - t * 0.8));
      }
      pen.begin();
      for (let i = 0; i < 5; i++) pen.tube(pts[i * 2], pts[i * 2 + 1], rs[i], pts[i * 2 + 2], pts[i * 2 + 3], rs[i + 1]);
      pen.body(shade(pal.base, rig.vis(Math.cos(a), Math.sin(a), 0) < 0 ? 0.8 : 1));
      pen.begin();
      for (let i = 1; i < 5; i++) pen.circle(pts[i * 2], pts[i * 2 + 1] + rs[i] * 0.4, rs[i] * 0.3);
      pen.paint(alpha(pal.belly, 0.9));
    });
  }
  const c = rig.p(-9, 0, bh + 8);
  L.add(5, () => {
    pen.begin().ellipse(c.x, c.y - 4, 17, 21);
    gloss(sc, c, 17, 21, pal.base);
    eyes(sc, 6, 0, bh - 4, 12, 3.6, { spread: 0.55, sclera: true, slit: true, up: 0 });
    sc.crown = { x: c.x, y: c.y - 25, r: 6, d: 5 };
  });
}

export function crab(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieFlat(sc);
  react(sc, 6);
  const rig = sc.rig;
  const shrimp = /虾/.test(sc.name);
  const shell: Rgba = pal.base;
  for (let k = 0; k < 4; k++) for (const side of [-1, 1]) {
    bugLeg(sc, 6 - k * 5, shrimp ? 5 : 16, 12, side, 0.3 - k * 0.25, shrimp ? 18 : 26, 20, (k % 2 ? Math.PI : 0) + (side > 0 ? Math.PI : 0), 2.2, shade(shell, 0.85));
  }
  const strike = Math.max(mo.strike, 0);
  for (const side of [-1, 1]) {
    const sh = rig.p(10, side * (shrimp ? 6 : 16), 16);
    L.add(sh.d + 0.5, () => {
      const el = rig.p(18 + strike * 6, side * (shrimp ? 12 : 24), 24 + strike * 6);
      const cl = rig.p(26 + strike * 10, side * (shrimp ? 10 : 20), 26 + strike * 4);
      const open = 0.35 + Math.sin(mo.t * 2) * 0.15 + strike * 0.4;
      const t1 = rig.p(36 + strike * 10, side * (shrimp ? 10 : 20), 30 + open * 6);
      const t2 = rig.p(35 + strike * 10, side * (shrimp ? 10 : 20), 24 - open * 4);
      pen.begin().tube(sh.x, sh.y, 2.8, el.x, el.y, 3).tube(el.x, el.y, 3, cl.x, cl.y, 4).body(shade(shell, 0.95));
      pen.begin().ellipse(cl.x, cl.y, 8, 6).tube(cl.x, cl.y, 4.5, t1.x, t1.y, 1).tube(cl.x, cl.y, 3.5, t2.x, t2.y, 0.8);
      gloss(sc, cl, 8, 6, shell);
    });
  }
  const c = rig.p(0, 0, 18);
  if (shrimp) {
    L.add(rig.p(-10, 0, 16).d, () => {
      const nodes: [number, number, number, number][] = [];
      for (let i = 0; i < 7; i++) nodes.push([10 - i * 7, Math.sin(mo.t + i * 0.6) * i * 0.6, 18 + Math.sin(i * 0.5) * 6 - i * 1.8, 9 - i * 0.9]);
      const P = chain(sc, nodes, shell, null, 0);
      const t = P[P.length - 1];
      pen.begin().poly([t.x, t.y, t.x - rig.vx * 10 - 6, t.y + 2, t.x - rig.vx * 12, t.y + 6, t.x - rig.vx * 10 + 6, t.y + 2], true).body(shade(shell, 0.9));
    });
  } else {
    L.add(c.d, () => {
      pen.begin().ellipse(c.x, c.y, 26 * Math.abs(rig.vy) + 16 * Math.abs(rig.vx) + 2, 13);
      gloss(sc, c, 26, 13, shell);
      pen.inside(() => {
        pen.begin().line([c.x - 14, c.y + 2, c.x, c.y - 4, c.x + 14, c.y + 2], true).ink(alpha(shade(shell, 0.5), 0.6), 0.9);
        pen.glow(c.x, c.y + 10, 20, 5, alpha(pal.belly, 0.7));
      });
    });
  }
  const hp = rig.p(shrimp ? 16 : 14, 0, shrimp ? 22 : 24);
  L.add(Math.max(hp.d, c.d) + 0.3, () => {
    for (const side of [-1, 1]) {
      const b = rig.p(shrimp ? 16 : 12, side * 5, shrimp ? 22 : 24);
      const t = rig.p(shrimp ? 18 : 14, side * 6, shrimp ? 28 : 34);
      pen.begin().line([b.x, b.y, t.x, t.y]).ink(shade(shell, 0.6), 1.4);
      pen.begin().circle(t.x, t.y, 2.6).body([0.1, 0.06, 0.06, 1], { lwk: 0.4 });
      pen.begin().circle(t.x - 0.8, t.y - 0.8, 0.8).paint([1, 1, 1, 0.9]);
    }
    if (shrimp) {
      pen.begin();
      for (const side of [-1, 1]) {
        const a = rig.p(18, side * 2, 22);
        const t = rig.p(30, side * 16, 50 + Math.sin(mo.t + side) * 3);
        pen.line([a.x, a.y, (a.x + t.x) / 2 + side * 3, (a.y + t.y) / 2 - 6, t.x, t.y], true);
      }
      pen.ink(shade(shell, 0.6), 0.8);
    }
    sc.crown = { x: hp.x, y: hp.y - 14, r: 6, d: hp.d };
  });
}
