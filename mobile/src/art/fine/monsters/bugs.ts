// Insects: ants (mandibles, elbowed antennae), beetles (glossy domed
// elytra, horns), bees (striped hovering abdomen, glassy wings) and
// mantises (upright, folded raptorial forelegs); plus the jointed-leg and
// glossy-shell helpers the arachnids share.

import { alpha, mix, shade, type Rgba } from '../../color';
import type { Pt } from './kit';
import { eyes } from './parts';
import { lieFlat, lieSide, react, swing, type Sc } from './scene';
import { flapOf } from './wings';

export { centipede, scorpion, spider } from './arachnids';

/** A jointed leg from (f, l, h) on `side`: up-out to a high knee, down to the foot. */
export function bugLeg(sc: Sc, f: number, l: number, h: number, side: number, fdir: number, len: number, knee: number, off: number, w: number, color: Rgba): void {
  const { rig, pen, mo, L } = sc;
  const root = rig.p(f, side * l, h);
  L.add(root.d + side * rig.ry * 0.01, () => {
    const [sw, lift] = swing(mo, off);
    const k = rig.p(f + fdir * len * 0.25 + sw * 3, side * (l + len * 0.55), knee + lift * 3);
    const ft = rig.p(f + fdir * len * 0.55 + sw * 7, side * (l + len * 0.95), lift * 5 + 0.5);
    const far = rig.vis(0, side, 0) < -0.1;
    pen.begin().tube(root.x, root.y, w, k.x, k.y, w * 0.8).tube(k.x, k.y, w * 0.8, ft.x, ft.y, w * 0.4);
    pen.body(far ? shade(color, 0.75) : color, { lit: 0.8, lwk: 0.7 });
  });
}

/** Fill the current path as a glossy chitin shell with a specular streak. */
export function gloss(sc: Sc, c: Pt, rx: number, ry: number, color: Rgba): void {
  const { pen } = sc;
  pen.body(color, { lit: 1.3 });
  pen.inside(() => {
    pen.glow(c.x - rx * 0.35, c.y - ry * 0.4, rx * 0.5, ry * 0.35, [1, 1, 1, 0.55]);
    pen.begin().ellipse(c.x - rx * 0.3, c.y - ry * 0.45, rx * 0.22, ry * 0.08, -0.4).paint([1, 1, 1, 0.75]);
  });
}

/** Feelers from the head: two-segment antennae (elbowed for ants). */
export function antennae(sc: Sc, f: number, h: number, len: number, color: Rgba, elbow: boolean): void {
  const { rig, pen, mo } = sc;
  pen.begin();
  for (const side of [-1, 1]) {
    const w = Math.sin(mo.t * 2 + side) * 2;
    const a = rig.p(f, side * 2, h);
    const m = rig.p(f + len * 0.3, side * len * 0.25, h + len * (elbow ? 0.6 : 0.4));
    const t = rig.p(f + len * (elbow ? 0.8 : 0.6), side * len * 0.4, h + len * (elbow ? 0.45 : 0.85) + w);
    pen.line([a.x, a.y, m.x, m.y, t.x, t.y], !elbow);
  }
  pen.ink(color, 1.1);
}

export function ant(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieFlat(sc, 0.5);
  react(sc, 7);
  const rig = sc.rig;
  const shell = mix(pal.base, [0.1, 0.06, 0.05, 1], 0.2);
  for (const [f, off, fd] of [[5, 0, 1], [0, Math.PI, 0.2], [-5, 0, -1]] as const) {
    for (const side of [-1, 1]) bugLeg(sc, f, 4, 22, side, fd, 30, 34, off + (side > 0 ? Math.PI : 0), 1.8, shade(shell, 0.9));
  }
  const ab = rig.p(-20, 0, 28);
  L.add(ab.d, () => {
    pen.begin().ellipse(ab.x, ab.y, 16 * (0.6 + 0.4 * Math.abs(rig.vx)) + 4, 13);
    gloss(sc, ab, 16, 13, shell);
    pen.begin();
    for (let i = 1; i < 4; i++) pen.line([ab.x - 14 + i * 2, ab.y - 10 + i * 5, ab.x + 12 - i * 2, ab.y - 10 + i * 5], true);
    pen.ink(alpha(shade(shell, 0.5), 0.7), 0.8);
  });
  const th = rig.p(0, 0, 26);
  L.add(th.d, () => {
    const nk = rig.p(-9, 0, 26);
    const fr = rig.p(7, 0, 30);
    pen.begin().tube(nk.x, nk.y, 3, th.x, th.y, 6).tube(th.x, th.y, 6, fr.x, fr.y, 5);
    gloss(sc, th, 7, 6, shade(shell, 1.1));
  });
  const open = Math.max(mo.strike, 0);
  const hf = 15 + open * 4;
  const hp = rig.p(hf, 0, 34 - open * 4);
  L.add(Math.max(hp.d, th.d) + 0.2, () => {
    pen.begin().ellipse(hp.x, hp.y, 10, 9);
    gloss(sc, hp, 10, 9, shell);
    for (const side of [-1, 1]) {
      const a = rig.p(hf + 8, side * 3, 29 - open * 4);
      const t = rig.p(hf + 14, side * (2 + open * 6) * -1, 27 - open * 4);
      pen.begin().tube(a.x, a.y, 2.2, t.x, t.y, 0.6).body(shade(shell, 0.8), { lwk: 0.6 });
    }
    eyes(sc, hf, 0, 37 - open * 4, 9, 2.4, { spread: 0.9 });
    antennae(sc, hf + 5, 41, 26, shade(shell, 0.7), true);
    sc.crown = { x: hp.x, y: hp.y - 10, r: 5, d: hp.d };
  });
}

export function beetle(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieFlat(sc);
  react(sc, 6);
  const rig = sc.rig;
  const shell = /金/.test(sc.name) ? [0.75, 0.6, 0.2, 1] as Rgba : pal.base;
  for (const [f, off, fd] of [[8, 0, 1], [0, Math.PI, 0.2], [-8, 0, -1]] as const) {
    for (const side of [-1, 1]) bugLeg(sc, f, 10, 18, side, fd, 26, 28, off + (side > 0 ? Math.PI : 0), 2.2, shade(shell, 0.45));
  }
  const c = rig.p(-4, 0, 26);
  L.add(c.d, () => {
    const back = rig.p(-14, 0, 24);
    const fr = rig.p(8, 0, 28);
    pen.begin().tube(back.x, back.y, 19, fr.x, fr.y, 17);
    gloss(sc, c, 22, 18, shell);
    const n0 = rig.p(10, 0, 44);
    const n1 = rig.p(-28, 0, 30);
    if (rig.vis(0, 0, 1) > 0) pen.begin().line([n0.x, n0.y, (n0.x + n1.x) / 2, (n0.y + n1.y) / 2 - 3, n1.x, n1.y], true).ink(shade(shell, 0.4), 1);
  });
  const hp = rig.p(20, 0, 26);
  L.add(Math.max(hp.d, c.d) + 0.2, () => {
    const pr = rig.p(12, 0, 30);
    pen.begin().ellipse(pr.x, pr.y, 11, 8).body(shade(shell, 0.8), { lit: 1.2 });
    pen.begin().circle(hp.x, hp.y, 7).body(shade(shell, 0.55));
    const horned = /独角|角|仙/.test(sc.name) || sc.boss;
    if (horned) {
      const a = rig.p(24, 0, 28);
      const m = rig.p(32 + Math.max(mo.strike, 0) * 4, 0, 38);
      const t = rig.p(30, 0, 52);
      pen.begin().tube(a.x, a.y, 3.2, m.x, m.y, 2.2).tube(m.x, m.y, 2.2, t.x, t.y, 0.8);
      gloss(sc, m, 4, 8, shade(shell, 0.6));
    }
    eyes(sc, 20, 0, 28, 7, 1.8, { spread: 0.9 });
    antennae(sc, 25, 26, 16, shade(shell, 0.4), false);
    sc.crown = { x: pr.x, y: pr.y - 9, r: 5, d: hp.d };
  });
}

export function bee(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  const bh = mo.dead ? 10 : 50 + Math.sin(mo.t * 2) * 3;
  if (mo.dead) lieSide(sc, 10, 10);
  react(sc, 12);
  const rig = sc.rig;
  const fuzz = mix(pal.base, [0.95, 0.75, 0.15, 1], 0.4);
  const black: Rgba = [0.12, 0.09, 0.08, 1];
  for (const side of [-1, 1]) {
    const flap = flapOf(sc, 5);
    const wr = rig.p(-1, side * 4, bh + 6);
    L.add(wr.d + (rig.vis(0, side, 0) > 0 ? 8 : -8), () => {
      for (const [len, back] of [[26, 0], [18, -6]]) {
        const t = rig.p(-6 + back, side * (4 + len * Math.cos(flap)), bh + 6 + len * Math.sin(flap));
        const m = rig.p(4 + back, side * (4 + len * 0.6 * Math.cos(flap)), bh + 9 + len * 0.6 * Math.sin(flap));
        const r2 = rig.p(-8 + back, side * (4 + len * 0.5 * Math.cos(flap)), bh + 4 + len * 0.5 * Math.sin(flap));
        pen.begin().poly([wr.x, wr.y, m.x, m.y, t.x, t.y, r2.x, r2.y], true);
        pen.body([0.85, 0.93, 1, 0.45], { line: [0.3, 0.35, 0.45, 0.7], lwk: 0.5 });
        pen.begin().line([wr.x, wr.y, t.x, t.y]).line([m.x, m.y, r2.x, r2.y]).ink([0.3, 0.35, 0.45, 0.55], 0.5);
      }
    });
    for (const k of [0, 1, 2]) {
      const top = rig.p(2 - k * 3, side * 3, bh - 5);
      L.add(top.d - 1, () => {
        const ft = rig.p(4 - k * 5, side * 7, bh - 17 + k * 2);
        pen.begin().line([top.x, top.y, (top.x + ft.x) / 2 + side, (top.y + ft.y) / 2, ft.x, ft.y]).ink(black, 1.3);
      });
    }
  }
  const sting = Math.max(mo.strike, 0);
  const ab = rig.p(-14, 0, bh - 4 - sting * 6);
  L.add(ab.d, () => {
    const st = rig.p(-27 + sting * 6, 0, bh - 10 - sting * 12);
    pen.begin().poly([ab.x - 2.5, ab.y + 2, st.x, st.y, ab.x + 2.5, ab.y + 3]).body(black);
    pen.begin().ellipse(ab.x, ab.y, 12 * (0.65 + 0.35 * Math.abs(rig.vx)), 10);
    pen.body(fuzz);
    pen.inside(() => {
      pen.begin();
      for (let i = -1; i <= 2; i++) pen.line([ab.x + i * 5 * rig.vx - 2, ab.y - 12, ab.x + i * 5 * rig.vx + 2, ab.y + 12]);
      pen.ink(black, Math.abs(rig.vx) > 0.3 ? 2.8 : 0.1);
      if (Math.abs(rig.vx) <= 0.3) {
        pen.begin().circle(ab.x, ab.y, 6).circle(ab.x, ab.y, 2.5);
        pen.ink(black, 2.4);
      }
    });
  });
  const th = rig.p(0, 0, bh);
  L.add(th.d, () => {
    pen.begin().circle(th.x, th.y, 8).body(mix(fuzz, black, 0.45));
    pen.inside(() => pen.glow(th.x - 2, th.y - 2, 6, 6, alpha(fuzz, 0.8)));
  });
  const hp = rig.p(9, 0, bh + 2);
  L.add(Math.max(hp.d, th.d) + 0.2, () => {
    pen.begin().circle(hp.x, hp.y, 6.5).body(black);
    eyes(sc, 9, 0, bh + 3, 6.5, 2.6, { spread: 1.0, glow: sc.boss });
    antennae(sc, 13, bh + 6, 14, black, true);
    sc.crown = { x: hp.x, y: hp.y - 7, r: 4.5, d: hp.d };
  });
}

export function mantis(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieSide(sc, 22, 8);
  react(sc, 6);
  const rig = sc.rig;
  const g = pal.base;
  for (const [f, off, fd] of [[-2, 0, 0.3], [-8, Math.PI, -1]] as const) {
    for (const side of [-1, 1]) bugLeg(sc, f, 3, 26, side, fd, 34, 36, off + (side > 0 ? Math.PI : 0), 1.6, shade(g, 0.85));
  }
  const ab = rig.p(-20, 0, 26);
  L.add(ab.d, () => {
    const t = rig.p(-34, 0, 30);
    const b0 = rig.p(-4, 0, 27);
    pen.begin().tube(b0.x, b0.y, 5, ab.x, ab.y, 8).tube(ab.x, ab.y, 8, t.x, t.y, 3);
    pen.body(g);
    pen.inside(() => {
      pen.begin();
      for (let i = 0; i < 5; i++) {
        const p = rig.p(-8 - i * 5, 0, 27 + i * 0.5);
        pen.line([p.x, p.y - 8, p.x, p.y + 8]);
      }
      pen.ink(alpha(shade(g, 0.6), 0.6), 0.6);
    });
  });
  const neck = rig.p(4, 0, 54);
  const th = rig.p(0, 0, 28);
  L.add(th.d + 0.1, () => {
    pen.begin().tube(th.x, th.y, 4.5, neck.x, neck.y, 3);
    pen.body(shade(g, 1.05));
  });
  const strike = Math.max(mo.strike, 0);
  for (const side of [-1, 1]) {
    const sh = rig.p(4, side * 3, 50);
    L.add(sh.d + 0.3, () => {
      const el = rig.p(14 + strike * 14, side * 5, 56 + strike * 6);
      const wr = rig.p(8 + strike * 26, side * 5, 42 + strike * 10);
      const cl = rig.p(16 + strike * 30, side * 5, 52 - strike * 6);
      pen.begin().tube(sh.x, sh.y, 2.6, el.x, el.y, 3.4).tube(el.x, el.y, 2.6, wr.x, wr.y, 2).tube(wr.x, wr.y, 1.8, cl.x, cl.y, 0.6);
      pen.body(mix(g, [1, 1, 0.6, 1], 0.12), { lwk: 0.7 });
    });
  }
  const hp = rig.p(7, 0, 60);
  L.add(Math.max(hp.d, neck.d) + 0.4, () => {
    const lft = rig.p(7, -6, 62);
    const rgt = rig.p(7, 6, 62);
    const chin = rig.p(11, 0, 54);
    pen.begin().poly([lft.x, lft.y - 2, rgt.x, rgt.y - 2, chin.x, chin.y], true).body(g);
    for (const p of [lft, rgt]) pen.begin().circle(p.x, p.y - 1.5, 3.2).body(mix(g, [0.9, 0.95, 0.5, 1], 0.3), { lit: 1.2, lwk: 0.6 });
    for (const p of [lft, rgt]) pen.begin().circle(p.x - 0.8, p.y - 2.5, 0.9).paint([1, 1, 1, 0.9]);
    antennae(sc, 9, 63, 22, shade(g, 0.6), false);
    sc.crown = { x: hp.x, y: hp.y - 6, r: 4.5, d: hp.d };
  });
}
