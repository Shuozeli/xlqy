// Bats (membrane wings, big ears, fangs) and birds: raptors on the wing
// and ground birds (pheasants, cranes, ducks) strutting on legs.

import { alpha, mix, shade } from '../../color';
import { eyes, strokes, teeth } from './parts';
import { lieSide, react, swing, type Sc } from './scene';
import { flapOf, wing } from './wings';

function hoverOf(sc: Sc, h: number): number {
  const { mo } = sc;
  if (mo.dead) return 0;
  return h + Math.sin(mo.t * 2) * 3 - Math.max(mo.strike, 0) * 14;
}

export function bat(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  const H = hoverOf(sc, 58);
  if (mo.dead) {
    sc.rig.pitch = 1.3;
    sc.rig.pivot = 0;
  }
  react(sc, 12, 0.3);
  const rig = sc.rig;
  const bh = mo.dead ? 8 : H;
  const span = 40;
  for (const side of [-1, 1]) {
    const root = rig.p(-1, side * 4, bh + 3);
    L.add(root.d + (rig.vis(0, side, 0) > 0 ? 6 : -6), () => wing(sc, side, -1, 0, bh + 3, 'bat', span, mix(pal.base, pal.dark, 0.3)));
  }
  const c = rig.p(0, 0, bh);
  L.add(c.d, () => {
    const lo = rig.p(-2, 0, bh - 9);
    pen.begin().tube(c.x, c.y, 9, lo.x, lo.y, 6);
    for (const side of [-1, 1]) {
      const k = rig.p(-2, side * 3.5, bh - 14 - (mo.dead ? 0 : 2));
      pen.tube(lo.x, lo.y, 2, k.x, k.y, 1.2);
    }
    pen.body(pal.base);
    pen.inside(() => {
      pen.glow(c.x, c.y + 3, 7, 7, alpha(pal.belly, 0.5));
      strokes(pen, c.x, c.y, 8, 9, 0, 1, Math.round(9 * sc.det), 3, alpha(pal.dark, 0.6), 0.45, sc.seed);
    });
  });
  const hf = 4 + Math.max(mo.strike, 0) * 3;
  const hh = bh + 11;
  const hp = rig.p(hf, 0, hh);
  L.add(Math.max(hp.d, c.d) + 0.2, () => {
    for (const side of [-1, 1]) {
      const a = rig.p(hf - 1, side * 3, hh + 4);
      const b = rig.p(hf - 4, side * 6.5, hh + 2);
      const t = rig.p(hf - 3, side * 7.5, hh + 15);
      pen.begin().poly([a.x, a.y, t.x, t.y, b.x, b.y], true).body(shade(pal.base, 0.9));
      if (rig.vis(0.8, side * 0.2, 0) > 0) pen.begin().poly([(a.x + b.x) / 2, (a.y + b.y) / 2 + 0.5, t.x * 0.8 + (a.x + b.x) * 0.1, t.y * 0.8 + (a.y + b.y) * 0.1], true).ink(mix(pal.belly, [0.9, 0.5, 0.5, 1], 0.5), 1.6);
    }
    const sn = rig.p(hf + 6, 0, hh - 2);
    pen.begin().circle(hp.x, hp.y, 7).tube(hp.x, hp.y, 5, sn.x, sn.y, 2.8);
    pen.body(pal.base);
    eyes(sc, hf, 0, hh + 1, 7, 1.7, { glow: true, spread: 0.45 });
    if (rig.vis(1, 0, 0) > 0.1) teeth(pen, sn.x - 2.2, sn.y + 2, sn.x + 2.2, sn.y + 2, 2, 2.4);
    sc.crown = { x: hp.x, y: hp.y - 7, r: 4.5, d: hp.d };
  });
}

export function bird(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  const flier = /鹰|雕|隼|鹏|鸦|枭|翼|凤|鸟/.test(sc.name) && !/胖|呆/.test(sc.name);
  const crane = /鹤/.test(sc.name);
  if (mo.dead) lieSide(sc, 20, 7);
  react(sc, 10, 0.25);
  const rig = sc.rig;
  const leg = crane ? 40 : flier ? 14 : 22;
  const bh = mo.dead ? 20 : flier ? hoverOf(sc, 48) : leg + 12;
  const body = flier ? 10 : 13;
  // Legs (ground birds walk; fliers tuck talons).
  for (const side of [-1, 1]) {
    const top = rig.p(-1, side * 4, bh - body * 0.6);
    L.add(top.d - 0.5, () => {
      const [sw, lift] = swing(sc.mo, side > 0 ? 0 : Math.PI);
      const footH = flier ? bh - body - 8 : lift * 5;
      const foot = rig.p(sw * 8 + (flier ? -3 : 0), side * 4, Math.max(footH, 0.5));
      const knee = rig.p(sw * 4 - 4, side * 4, (bh - body * 0.6 + footH) / 2);
      pen.begin().line([top.x, top.y, knee.x, knee.y, foot.x, foot.y]).line([foot.x, foot.y, foot.x + rig.vx * 4, foot.y + 1, foot.x - rig.vx * 2, foot.y + 1]);
      pen.ink([0.85, 0.62, 0.22, 1], 1.4);
    });
  }
  // Tail fan.
  const tl = rig.p(-body * 1.4, 0, bh + 1);
  L.add(tl.d - 0.3, () => {
    const pts: number[] = [];
    const n = crane ? 3 : 5;
    for (let i = 0; i < n; i++) {
      const l = (i - (n - 1) / 2) * 4;
      const t = rig.p(-body * 1.2 - (crane ? 10 : 20), l * 1.6, bh + (flier ? 0 : 10) - Math.abs(l) * 0.5);
      pts.push(tl.x, tl.y, t.x, t.y);
    }
    pen.begin();
    for (let i = 0; i < pts.length; i += 4) pen.tube(pts[i], pts[i + 1], 2.4, pts[i + 2], pts[i + 3], 3.2);
    pen.body(crane ? [0.12, 0.1, 0.12, 1] : mix(pal.dark, pal.accent, /锦|凤|雉|鸡/.test(sc.name) ? 0.6 : 0.1));
  });
  // Wings (fliers spread; ground birds fold, spreading only to attack).
  const spread = flier || mo.pose === 'attack' || mo.pose === 'hurt';
  for (const side of [-1, 1]) {
    const root = rig.p(2, side * body * 0.5, bh + 3);
    L.add(root.d + (rig.vis(0, side, 0) > 0 ? body : -body), () => {
      if (spread && !mo.dead) wing(sc, side, 2, 0, bh + 3, 'feather', flier ? 42 : 28, shade(pal.base, 0.95));
      else {
        const a = rig.p(5, side * body * 0.8, bh + 3);
        const b = rig.p(-body * 1.3, side * body * 0.7, bh + 1 + flapOf(sc) * 2);
        pen.begin().tube(a.x, a.y, body * 0.55, b.x, b.y, body * 0.25).body(shade(pal.base, 0.88));
        strokes(pen, (a.x + b.x) / 2, (a.y + b.y) / 2, body * 0.6, body * 0.3, b.x - a.x, b.y - a.y, 5, body * 0.5, alpha(pal.dark, 0.7), 0.5, sc.seed + side);
      }
    });
  }
  // Body.
  const c = rig.p(0, 0, bh);
  L.add(c.d, () => {
    const ch = rig.p(body * 0.6, 0, bh + 2);
    const rr = rig.p(-body * 1.1, 0, bh + 1);
    pen.begin().tube(rr.x, rr.y, body * 0.6, ch.x, ch.y, body * 1.02);
    pen.body(pal.base);
    pen.inside(() => {
      pen.glow(ch.x, ch.y + body * 0.5, body * 0.9, body * 0.8, alpha(pal.belly, 0.85));
      strokes(pen, c.x, c.y - 2, body * 1.2, body * 0.7, -rig.vx, 0.3, Math.round(10 * sc.det), 3.5, alpha(pal.dark, 0.5), 0.5, sc.seed);
    });
  });
  // Neck, head, beak, crest.
  const hf = body * 0.9 + (crane ? 4 : 2) + Math.max(mo.strike, 0) * 6;
  const hh = bh + body + (crane ? 22 : 6) - Math.max(mo.strike, 0) * 5 + (mo.gait && !flier ? Math.sin(mo.t * 2) * 2 : 0);
  const hp = rig.p(hf, 0, hh);
  const hr = flier ? 6.5 : 7;
  L.add(Math.max(hp.d, c.d) + 0.3, () => {
    const nb = rig.p(body * 0.6, 0, bh + 4);
    pen.begin().tube(nb.x, nb.y, body * 0.6, hp.x, hp.y, hr * 0.8).circle(hp.x, hp.y, hr);
    pen.body(crane ? [0.95, 0.95, 0.93, 1] : mix(pal.base, pal.belly, 0.15));
    if (/鸡|雉|锦|凤|鹦鹉/.test(sc.name)) {
      const a = rig.p(hf, 0, hh + hr * 0.8);
      const t = rig.p(hf - 4, 0, hh + hr * 1.9);
      pen.begin().tube(a.x, a.y, 2.4, t.x, t.y, 1.2).circle(t.x, t.y, 2).body([0.86, 0.14, 0.12, 1], { lwk: 0.6 });
    }
    if (crane) pen.begin().circle(hp.x - rig.vx, hp.y - hr * 0.7, hr * 0.35).paint([0.85, 0.1, 0.1, 1]);
    const beakL = crane ? 13 : /鸭/.test(sc.name) ? 8 : 6;
    const bt = rig.p(hf + hr + beakL, 0, hh - (flier ? 3 : 1));
    const br = rig.p(hf + hr * 0.6, 0, hh);
    if (rig.vis(1, 0, 0) > -0.5) {
      pen.begin().tube(br.x, br.y, hr * 0.38, bt.x, bt.y, 0.5);
      pen.body([0.95, 0.72, 0.22, 1], { lwk: 0.6 });
    }
    eyes(sc, hf, 0, hh + 1, hr, hr * 0.26, { spread: 0.8, brow: flier });
    sc.crown = { x: hp.x, y: hp.y - hr, r: 4.5, d: hp.d };
  });
}
