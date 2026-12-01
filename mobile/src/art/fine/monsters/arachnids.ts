// Spiders (eight high-kneed legs, eye cluster, patterned abdomen),
// scorpions (pincers, arched segmented stinger tail) and centipedes (a
// wave of leg-pairs along a long segmented body).

import { alpha, mix, shade, type Rgba } from '../../color';
import { bugLeg, gloss } from './bugs';
import type { Pt } from './kit';
import { eyes } from './parts';
import { lieFlat, react, type Sc } from './scene';

export function spider(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieFlat(sc, 0.4);
  react(sc, 7, 0.3);
  const rig = sc.rig;
  const body = pal.base;
  const fd = [1.2, 0.4, -0.4, -1.2];
  for (let k = 0; k < 4; k++) {
    for (const side of [-1, 1]) bugLeg(sc, 6 - k * 4, 6, 26, side, fd[k], 46, 50, (k % 2 ? Math.PI : 0) + (side > 0 ? Math.PI : 0), 2.4, shade(body, 0.8));
  }
  const ab = rig.p(-20, 0, 34);
  L.add(ab.d, () => {
    pen.begin().ellipse(ab.x, ab.y, 18 * (0.75 + 0.25 * Math.abs(rig.vx)), 16);
    gloss(sc, ab, 18, 16, body);
    if (rig.vis(-0.3, 0, 1) > -0.2) pen.inside(() => pattern(sc, ab));
  });
  const ce = rig.p(4, 0, 28);
  L.add(ce.d, () => {
    pen.begin().ellipse(ce.x, ce.y, 12, 10);
    gloss(sc, ce, 12, 10, shade(body, 0.9));
  });
  const hf = 15 + Math.max(mo.strike, 0) * 5;
  const hp = rig.p(hf, 0, 28);
  L.add(Math.max(hp.d, ce.d) + 0.2, () => {
    const vis = rig.vis(1, 0, 0);
    for (const side of [-1, 1]) {
      const a = rig.p(hf + 3, side * 3, 25);
      const t = rig.p(hf + 6 + Math.max(mo.strike, 0) * 3, side * 1.5, 17);
      pen.begin().tube(a.x, a.y, 2.6, t.x, t.y, 0.7).body(shade(body, 0.6), { lwk: 0.6 });
    }
    pen.begin().circle(hp.x, hp.y, 7).body(shade(body, 0.85));
    if (vis > -0.2) {
      eyes(sc, hf, 0, 31, 7, 1.8, { spread: 0.35, glow: true, up: 0.3 });
      eyes(sc, hf, 0, 33.5, 7, 1.0, { spread: 0.75, glow: true, up: 0.6 });
    }
    sc.crown = { x: ab.x, y: ab.y - 16, r: 6, d: ab.d };
  });
}

function pattern(sc: Sc, c: Pt): void {
  const { pen, pal, name } = sc;
  if (/寡妇|黑/.test(name)) {
    pen.begin().poly([c.x - 5, c.y - 6, c.x + 5, c.y - 6, c.x, c.y], true).poly([c.x - 5, c.y + 6, c.x, c.y, c.x + 5, c.y + 6], true);
    pen.paint([0.85, 0.08, 0.06, 1]);
    return;
  }
  const mark: Rgba = /花/.test(name) ? [0.95, 0.75, 0.2, 1] : mix(pal.belly, pal.accent, 0.4);
  pen.begin();
  for (let i = 0; i < 4; i++) pen.ellipse(c.x + (i % 2 ? 5 : -5), c.y - 8 + i * 4.5, 2.6 - i * 0.3, 1.8);
  pen.ellipse(c.x, c.y - 3, 1.6, 8);
  pen.paint(alpha(mark, 0.85));
}

export function scorpion(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieFlat(sc);
  react(sc, 5);
  const rig = sc.rig;
  const c0 = pal.base;
  for (let k = 0; k < 4; k++) {
    for (const side of [-1, 1]) bugLeg(sc, 2 - k * 5, 6, 13, side, -0.2 - k * 0.3, 22, 22, (k % 2 ? Math.PI : 0) + (side > 0 ? Math.PI : 0), 1.8, shade(c0, 0.8));
  }
  const body = rig.p(-4, 0, 14);
  L.add(body.d, () => {
    const a = rig.p(8, 0, 15);
    const b = rig.p(-16, 0, 14);
    pen.begin().tube(a.x, a.y, 10, b.x, b.y, 8);
    gloss(sc, body, 16, 9, c0);
    pen.begin();
    for (let i = 0; i < 5; i++) {
      const p = rig.p(4 - i * 5, 0, 15);
      pen.line([p.x - 3, p.y - 9, p.x + 3, p.y - 9]);
    }
    pen.ink(alpha(shade(c0, 0.45), 0.7), 0.8);
  });
  // Pincers.
  const reach = Math.max(mo.strike, 0) * 0.5;
  for (const side of [-1, 1]) {
    const sh = rig.p(10, side * 6, 14);
    L.add(sh.d + 0.4, () => {
      const el = rig.p(18, side * 14, 18);
      const cl = rig.p(30 + reach * 10, side * 10, 16);
      const open = 0.3 + Math.sin(mo.t * 2) * 0.15 + reach;
      const t1 = rig.p(42 + reach * 10, side * (10 - open * 5), 18 + open * 3);
      const t2 = rig.p(40 + reach * 10, side * (10 + open * 4), 13 - open * 3);
      pen.begin().tube(sh.x, sh.y, 2.6, el.x, el.y, 2.4).tube(el.x, el.y, 2.4, cl.x, cl.y, 3);
      pen.body(shade(c0, 0.9));
      pen.begin().ellipse(cl.x, cl.y, 6, 4.5).tube(cl.x, cl.y, 3.5, t1.x, t1.y, 0.7).tube(cl.x, cl.y, 2.5, t2.x, t2.y, 0.6);
      gloss(sc, cl, 6, 4.5, c0);
    });
  }
  // Tail: arched segments with a stinger.
  const st = Math.max(mo.strike, 0);
  const tb = rig.p(-20, 0, 15);
  L.add(tb.d + (rig.vy < 0 ? 2 : -0.5), () => {
    let f = -20;
    let h = 15;
    let a = 2.0 - st * 0.9;
    const P: Pt[] = [rig.p(f, 0, h)];
    for (let i = 0; i < 6; i++) {
      f += Math.cos(a) * 8.5;
      h += Math.sin(a) * 8.5;
      a -= 0.42 + st * 0.12;
      P.push(rig.p(f, 0, h));
    }
    for (let i = 0; i < P.length - 1; i++) {
      pen.begin().tube(P[i].x, P[i].y, 5 - i * 0.45, P[i + 1].x, P[i + 1].y, 4.6 - i * 0.45);
      gloss(sc, P[i], 5, 5, shade(c0, 1 - i * 0.03));
    }
    const e = P[P.length - 1];
    const tip = rig.p(f + Math.cos(a) * 7, 0, h + Math.sin(a) * 7);
    pen.begin().circle(e.x, e.y, 4.2).tube(e.x, e.y, 2.4, tip.x, tip.y, 0.4);
    pen.body(mix(c0, [0.95, 0.85, 0.4, 1], 0.4));
  });
  const hp = rig.p(12, 0, 16);
  L.add(Math.max(hp.d, body.d) + 0.2, () => {
    eyes(sc, 10, 0, 20, 6, 1.4, { spread: 0.4, glow: true, up: 0.6 });
    sc.crown = { x: hp.x, y: hp.y - 10, r: 5, d: hp.d };
  });
}

export function centipede(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieFlat(sc, 0.5, true);
  react(sc, 8);
  const rig = sc.rig;
  const n = 13;
  const seg: [number, number, number][] = [];
  for (let i = 0; i < n; i++) {
    const s = i / (n - 1);
    const wave = Math.sin(mo.t * (mo.gait ? 2 : 1) - s * 7) * 7 * s;
    const lift = i < 3 ? (3 - i) * 9 + Math.max(mo.strike, 0) * 8 : 0;
    seg.push([34 - s * 76, wave, 6 + lift]);
  }
  const legC = mix(pal.base, [0.95, 0.75, 0.25, 1], 0.5);
  for (let i = n - 1; i >= 0; i--) {
    const [f, l, h] = seg[i];
    const p = rig.p(f, l, h);
    L.add(rig.p(f, 0, h).d - i * 0.001, () => {
      if (i >= 2) {
        pen.begin();
        for (const side of [-1, 1]) {
          const k = Math.sin(mo.t * 3 + i * 1.3 + side) * 3;
          const ft = rig.p(f + k, l + side * 12, 0.5);
          const kn = rig.p(f + k * 0.5, l + side * 9, h + 3);
          pen.line([p.x, p.y, kn.x, kn.y, ft.x, ft.y]);
        }
        pen.ink(legC, 1.3);
      }
      const r = i === 0 ? 7 : 7.5 - i * 0.25;
      pen.begin().ellipse(p.x, p.y, r * 1.1, r);
      gloss(sc, p, r, r, i === 0 ? shade(pal.base, 0.8) : i % 2 ? pal.base : shade(pal.base, 0.88));
      if (i === 0) {
        eyes(sc, f, l, h + 2, 7, 1.5, { spread: 0.5, glow: true });
        for (const side of [-1, 1]) {
          const t = rig.p(f + 12, l + side * 6, h + 10 + Math.sin(mo.t * 2 + side) * 2);
          pen.begin().line([p.x, p.y - 3, t.x, t.y]).ink(legC, 1.1);
          const fang = rig.p(f + 7, l + side * 3, h - 5);
          pen.begin().tube(p.x, p.y + 3, 1.6, fang.x, fang.y, 0.5).body(legC, { lwk: 0.5 });
        }
        sc.crown = { x: p.x, y: p.y - 8, r: 5, d: p.d };
      }
    });
  }
}
