// Slimes and water spirits (squashing glossy blobs, snail shells), toads,
// turtles, floating fish, octopuses, crabs and shrimp soldiers.

import { alpha, mix, shade } from '../../color';
import { Rng } from '../../noise';
import { bugLeg, gloss } from './bugs';
import { eyes, scales } from './parts';
import { lieFlat, react, swing, type Sc } from './scene';

export { crab, fish, octopus } from './aquatic';

export function slime(sc: Sc): void {
  const { rig, pen, pal, mo, L } = sc;
  const hop = mo.gait ? Math.max(0, Math.sin(mo.t)) : 0;
  const sq = mo.dead ? 0.45 : 1 + (mo.gait ? Math.sin(mo.t * 2) * 0.12 : Math.sin(mo.t) * 0.05) - mo.recoil * 0.2 + Math.max(mo.strike, 0) * 0.25;
  const rx = 30 / Math.sqrt(sq);
  const ry = 27 * sq;
  const lift = hop * 14 + Math.max(mo.strike, 0) * 6;
  const snail = /螺/.test(sc.name);
  rig.df += Math.max(mo.strike, 0) * 10 - mo.recoil * 6;
  const c = rig.p(0, 0, ry * 0.9 + lift);
  const jelly = alpha(pal.base, 0.88);
  if (snail) {
    const sh = rig.p(-8, 0, ry * 1.3 + lift);
    L.add(rig.p(-8, 0, 0).d, () => {
      pen.begin().circle(sh.x, sh.y, 20).body(mix(pal.belly, [0.8, 0.6, 0.4, 1], 0.5));
      pen.begin();
      for (let k = 0; k < 3; k++) pen.circle(sh.x - 2 + k * 2, sh.y + k * 1.5, 16 - k * 5.5);
      pen.ink(shade(pal.dark, 0.6), 1.2);
    });
  }
  L.add(0, () => {
    const top = c.y - ry * 0.95;
    const bot = c.y + ry * 0.9;
    pen.begin().poly([c.x - rx, bot, c.x - rx * 1.02, c.y, c.x - rx * 0.7, top + ry * 0.25, c.x - rig.fwd()[0] * rx * 0.3, top - ry * 0.12 + rig.vy * ry * 0.06, c.x + rx * 0.7, top + ry * 0.25, c.x + rx * 1.02, c.y, c.x + rx, bot, c.x, bot + 3], true);
    pen.body(jelly, { lit: 1.2 });
    pen.inside(() => {
      pen.glow(c.x, bot - ry * 0.2, rx, ry * 0.5, alpha(shade(pal.base, 0.6), 0.6));
      const rng = new Rng(sc.seed);
      pen.begin();
      for (let i = 0; i < 6; i++) pen.circle(c.x + rng.range(-0.6, 0.6) * rx, c.y + rng.range(-0.2, 0.6) * ry, rng.range(1.2, 3.2));
      pen.ink(alpha(mix(pal.base, [1, 1, 1, 1], 0.6), 0.7), 0.7);
      pen.begin().ellipse(c.x - rx * 0.42, top + ry * 0.38, rx * 0.22, ry * 0.12, -0.5).paint([1, 1, 1, 0.8]);
      pen.begin().circle(c.x - rx * 0.15, top + ry * 0.22, ry * 0.06).paint([1, 1, 1, 0.85]);
    });
    eyes(sc, rx * 0.3, 0, ry * 1.05 + lift, rx * 0.75, 4.5, { sclera: true, spread: 0.45, up: 0, brow: sc.boss });
    if (rig.vis(1, 0, 0) > 0.15) {
      const m = rig.p(rx * 0.9, 0, ry * 0.7 + lift);
      pen.begin().line([m.x - 4, m.y - 1, m.x, m.y + 2 + Math.max(mo.strike, 0) * 3, m.x + 4, m.y - 1], true).ink(shade(pal.dark, 0.4), 1.2);
    }
    sc.crown = { x: c.x, y: top + 2, r: 7, d: 0 };
  });
}

export function toad(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieFlat(sc, 0.55);
  const r0 = sc.rig;
  if (!mo.dead && mo.gait) r0.dh += Math.max(0, Math.sin(mo.t)) * 12;
  react(sc, 8);
  const rig = sc.rig;
  const skin = pal.base;
  for (const side of [-1, 1]) {
    const th = rig.p(-10, side * 14, 14);
    L.add(th.d, () => {
      const [sw] = swing(mo, 0);
      const kn = rig.p(2 - sw * 4, side * 22, 10);
      const ft = rig.p(-12 - sw * 8, side * 20, 1.5);
      pen.begin().ellipse(th.x, th.y, 11, 9).tube(kn.x, kn.y, 5, ft.x, ft.y, 3.4).ellipse(ft.x - rig.vx * 3, ft.y, 6, 2.6);
      pen.body(shade(skin, rig.vis(0, side, 0) < 0 ? 0.78 : 0.92));
    });
    const fl = rig.p(10, side * 10, 14);
    L.add(fl.d + 0.1, () => {
      const ft = rig.p(15, side * 12, 1.5);
      pen.begin().tube(fl.x, fl.y, 3.4, ft.x, ft.y, 2.6).ellipse(ft.x + rig.vx * 2, ft.y, 4.5, 2).body(skin);
    });
  }
  const c = rig.p(0, 0, 20);
  L.add(c.d, () => {
    const b = rig.p(-10, 0, 20);
    const h = rig.p(12, 0, 22);
    const puff = 1 + Math.max(0, Math.sin(mo.t * 2)) * 0.15;
    pen.begin().tube(b.x, b.y, 17, h.x, h.y, 15);
    pen.body(skin);
    pen.inside(() => {
      pen.glow(h.x, h.y + 10 * puff, 14 * puff, 9 * puff, alpha(pal.belly, 0.9));
      const rng = new Rng(sc.seed ^ 0x70ad);
      pen.begin();
      for (let i = 0; i < Math.round(10 * sc.det); i++) pen.circle(c.x + rng.range(-24, 24), c.y + rng.range(-16, 6), rng.range(1, 2.6));
      pen.body(shade(skin, 0.75), { lwk: 0.3, lit: 0.5 });
    });
    for (const side of [-1, 1]) {
      const e = rig.p(14, side * 8, 34);
      pen.begin().circle(e.x, e.y, 6).body(shade(skin, 1.05));
    }
    eyes(sc, 14, 0, 34, 6, 4.2, { spread: 0.9, up: 0.6, slit: true });
    if (rig.vis(1, 0, 0) > -0.2) {
      const m0 = rig.p(26, -10, 19);
      const m1 = rig.p(26, 10, 19);
      const mm = rig.p(28, 0, 18);
      pen.begin().line([m0.x, m0.y, mm.x, mm.y + 1.5, m1.x, m1.y], true).ink(shade(skin, 0.35), 1.1);
      if (mo.strike > 0.3) {
        const t = rig.p(28 + mo.strike * 30, 0, 18);
        pen.begin().line([mm.x, mm.y, t.x, t.y]).ink([0.88, 0.35, 0.4, 1], 2.2);
        pen.begin().circle(t.x, t.y, 2.6).paint([0.88, 0.35, 0.4, 1]);
      }
    }
    sc.crown = { x: c.x, y: c.y - 20, r: 6, d: c.d };
  });
}

export function turtle(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieFlat(sc);
  react(sc, 4);
  const rig = sc.rig;
  const skin = mix(pal.base, [0.55, 0.6, 0.4, 1], 0.4);
  const shellC = mix(pal.base, [0.35, 0.3, 0.18, 1], 0.35);
  for (const [f, off] of [[12, 0], [-12, Math.PI]] as const) for (const side of [-1, 1]) {
    bugLeg(sc, f, 14, 10, side, f > 0 ? 0.6 : -0.6, 12, 8, off + (side > 0 ? Math.PI : 0), 4.2, skin);
  }
  const strike = Math.max(mo.strike, 0);
  const hp = rig.p(30 + strike * 8, 0, 18 + strike * 2);
  L.add(rig.p(24, 0, 0).d - 0.5, () => {
    const nk = rig.p(16, 0, 14);
    const tl = rig.p(-26, 0, 8);
    const tt = rig.p(-34, Math.sin(mo.t) * 2, 4);
    pen.begin().tube(tl.x, tl.y, 3, tt.x, tt.y, 0.8).tube(nk.x, nk.y, 5, hp.x, hp.y, 5).circle(hp.x, hp.y, 7);
    pen.body(skin);
    eyes(sc, 30 + strike * 8, 0, 20 + strike * 2, 7, 1.8, { spread: 0.6 });
  });
  const c = rig.p(0, 0, 16);
  L.add(c.d, () => {
    pen.begin().ellipse(c.x, c.y + 4, 24 * Math.abs(rig.vx) + 22 * Math.abs(rig.vy) + 3, 6).body(shade(shellC, 1.3), { lit: 0.4 });
    pen.begin().ellipse(c.x, c.y - 2, 22 * Math.abs(rig.vx) + 20 * Math.abs(rig.vy) + 3, 16);
    gloss(sc, c, 24, 16, shellC);
    pen.inside(() => scales(pen, c.x, c.y - 4, 26, 14, 9, shade(shellC, 0.45), 1.1));
    sc.crown = { x: c.x, y: c.y - 18, r: 6, d: c.d };
  });
}
