// Undead: skeleton warriors (bone limbs, ribcage, grinning skull with
// glowing sockets), zombies and hopping jiangshi (talisman hat, arms out),
// and floating ghosts (translucent wisp with a swirling tail).

import { alpha, mix, shade, type Rgba } from '../../color';
import { biped, type BipedHead, type Look } from './biped';
import { humanHead } from './heads';
import type { Pt } from './kit';
import { eyes, teeth } from './parts';
import type { Sc } from './scene';
import type { Weapon } from './weapons';

const BONE: Rgba = [0.9, 0.87, 0.78, 1];

function skull(sc: Sc, g: BipedHead, bone: Rgba): void {
  const { rig, pen, pal, mo } = sc;
  const { p, r } = g;
  const front = rig.vis(1, 0, 0);
  const fx = rig.fwd()[0];
  const jaw = mo.pose === 'attack' ? Math.max(mo.strike, 0) * 3 : Math.max(0, Math.sin(mo.t * 2)) * 1;
  pen.begin().ellipse(p.x + fx * r * 0.2, p.y + r * 0.75 + jaw, r * 0.55, r * 0.35).body(shade(bone, 0.9), { lwk: 0.6 });
  pen.begin().circle(p.x, p.y - r * 0.1, r);
  pen.body(bone);
  if (front > -0.2) {
    for (const side of [-1, 1]) {
      const e = rig.p(g.f + r * 0.8, side * r * 0.36, g.h);
      if (rig.vis(0.8, side * 0.5, 0) < 0) continue;
      pen.begin().ellipse(e.x, e.y, r * 0.27, r * 0.3).paint([0.1, 0.07, 0.07, 1]);
      if (!mo.dead) {
        pen.glow(e.x, e.y, r * 0.5, r * 0.5, alpha(pal.eye, 0.6));
        pen.begin().circle(e.x, e.y, r * 0.1).paint(mix(pal.eye, [1, 1, 1, 1], 0.5));
      }
    }
    const n = rig.p(g.f + r * 0.95, 0, g.h - r * 0.35);
    pen.begin().poly([n.x, n.y - r * 0.15, n.x - r * 0.12, n.y + r * 0.12, n.x + r * 0.12, n.y + r * 0.12]).paint([0.12, 0.08, 0.08, 1]);
    const m = rig.p(g.f + r * 0.85, 0, g.h - r * 0.62);
    teeth(pen, m.x - r * 0.4, m.y, m.x + r * 0.4, m.y, 4, r * 0.18);
  }
  pen.begin().line([p.x - r * 0.5, p.y - r * 0.6, p.x - r * 0.2, p.y - r * 0.3, p.x - r * 0.35, p.y]).ink(alpha(shade(bone, 0.5), 0.7), 0.6);
}

export function skeleton(sc: Sc): void {
  const armoured = /武士|将|王|魔|骨魔/.test(sc.name);
  const bone = /黑|暗/.test(sc.name) ? [0.5, 0.48, 0.5, 1] as Rgba : mix(BONE, sc.pal.base, 0.2);
  const ribs = (s: Sc, sh: Pt, wa: Pt, w: number) => {
    const { pen } = s;
    pen.begin();
    for (let i = 0; i < 5; i++) {
      const y = sh.y + 3 + i * ((wa.y - sh.y - 4) / 5);
      const k = 1 - i * 0.1;
      pen.line([sh.x - w * 0.85 * k, y + 2, (sh.x + wa.x) / 2, y - 1.5, sh.x + w * 0.85 * k, y + 2], true);
    }
    pen.line([sh.x, sh.y, wa.x, wa.y]);
    pen.ink(bone, 1.6);
  };
  const look: Look = { skin: bone, cloth: armoured ? [0.3, 0.3, 0.34, 1] : [0.16, 0.13, 0.13, 1], trim: armoured ? [0.62, 0.5, 0.3, 1] : shade(bone, 0.7), arm: bone, leg: bone, fx: armoured ? undefined : ribs };
  const w: Weapon = /刀/.test(sc.name) ? 'blade' : /锤/.test(sc.name) ? 'hammer' : /女/.test(sc.name) ? 'none' : 'sword';
  biped(sc, { hip: 40, legR: 2.6, torso: 28, chestW: 10, chestD: 7, waistW: 6, armL: 30, armR: 2, neck: 4, head: 9.5, armour: armoured, robe: armoured ? 26 : undefined, weapon: w, claw: w === 'none' }, look, (s, g) => skull(s, g, bone));
}

export function zombie(sc: Sc): void {
  const jiangshi = /僵/.test(sc.name);
  const skin = mix(sc.pal.base, [0.55, 0.65, 0.5, 1], 0.5);
  const { mo, rig } = sc;
  if (jiangshi && !mo.dead && mo.gait) rig.dh += Math.abs(Math.sin(mo.t)) * 9;
  const cloth: Rgba = jiangshi ? [0.2, 0.18, 0.32, 1] : [0.32, 0.28, 0.22, 1];
  const look: Look = { skin, cloth, trim: jiangshi ? [0.75, 0.55, 0.2, 1] : [0.2, 0.16, 0.12, 1], arm: jiangshi ? cloth : skin };
  if (jiangshi) sc.mo = { ...mo, gait: 0 };
  biped(sc, { hip: 40, legR: 4.4, torso: 29, chestW: 11, chestD: 8, waistW: 9, armL: 29, armR: 3.4, neck: 3, head: 9.5, hunch: jiangshi ? 0 : 0.25, robe: jiangshi ? 8 : 20, reach: true, claw: !jiangshi }, look, (s, g) => {
    humanHead(s, g, skin, { hair: [0.1, 0.1, 0.1, 1], style: jiangshi ? 'bald' : 'wild', glow: true, fangs: true });
    if (jiangshi) {
      const { pen } = s;
      const p = g.p;
      const top = p.y - g.r * 0.55;
      pen.begin().poly([p.x - g.r * 1.05, top, p.x - g.r * 0.85, top - g.r * 0.9, p.x + g.r * 0.85, top - g.r * 0.9, p.x + g.r * 1.05, top], true).body([0.14, 0.12, 0.16, 1]);
      pen.begin().circle(p.x, top - g.r * 1.05, g.r * 0.25).body([0.85, 0.2, 0.15, 1], { lwk: 0.5 });
      if (s.rig.vis(1, 0, 0) > 0) {
        const fx = s.rig.fwd()[0] * g.r * 0.6;
        pen.begin().poly([p.x + fx - g.r * 0.28, top - g.r * 0.2, p.x + fx + g.r * 0.28, top - g.r * 0.2, p.x + fx + g.r * 0.3, p.y + g.r * 0.6, p.x + fx - g.r * 0.26, p.y + g.r * 0.65]);
        pen.body([0.96, 0.85, 0.35, 1], { lwk: 0.4 });
        pen.begin().line([p.x + fx, top, p.x + fx - 1, p.y, p.x + fx + 1, p.y + g.r * 0.4]).ink([0.75, 0.1, 0.08, 1], 0.7);
      }
    }
  });
  sc.mo = mo;
}

export function ghost(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  const rig = sc.rig;
  const headless = /无头/.test(sc.name);
  const tall = /无常/.test(sc.name);
  const bh = mo.dead ? 10 : 46 + Math.sin(mo.t * 2) * 4;
  rig.df += Math.max(mo.strike, 0) * 14 - mo.recoil * 8;
  const body: Rgba = alpha(mix(pal.base, [0.9, 0.97, 1, 1], 0.35), 0.78);
  L.add(0, () => {
    pen.glow(rig.p(-8, 0, bh).x, rig.p(-8, 0, bh).y, 30, 38, alpha(mix(pal.base, [0.6, 0.9, 1, 1], 0.5), 0.3));
    const sway = Math.sin(mo.t) * 6;
    const P = (f: number, l: number, h: number) => rig.p(f, l, h);
    const W = 14;
    const sh = [P(2, -W * 0.85, bh + 12), P(2, W * 0.85, bh + 12)];
    const mid = [P(0, -W, bh - 2), P(0, W, bh - 2)];
    const low = [P(-6, -W * 0.7, bh - 16), P(-6, W * 0.7, bh - 16)];
    const tail = P(-24 - sway, sway, Math.max(bh - 38, 2));
    const pts: number[] = [sh[0].x, sh[0].y, sh[1].x, sh[1].y, mid[1].x, mid[1].y, low[1].x, low[1].y];
    pts.push((low[1].x + tail.x) / 2 + 2, (low[1].y + tail.y) / 2, tail.x, tail.y, (low[0].x + tail.x) / 2 - 2, (low[0].y + tail.y) / 2 + 2);
    pts.push(low[0].x, low[0].y, mid[0].x, mid[0].y);
    pen.begin().poly(pts, true);
    pen.body(body, { line: alpha(shade(pal.base, 0.5), 0.6), lit: 0.8 });
    pen.inside(() => {
      pen.begin();
      for (let i = 0; i < 4; i++) {
        const a = P(-4 - i * 4, (i - 1.5) * 7, bh + 6);
        pen.line([a.x, a.y, (a.x + tail.x) / 2 + Math.sin(mo.t + i) * 3, (a.y + tail.y) / 2, tail.x, tail.y], true);
      }
      pen.ink(alpha([1, 1, 1, 1], 0.35), 1.2);
    });
    for (const side of [-1, 1]) {
      const s0 = P(2, side * W * 0.8, bh + 9);
      const reach = Math.max(mo.strike, 0) * 12;
      const hand = P(10 + reach, side * (W + 2), bh + 2 + reach * 0.4 + Math.sin(mo.t * 2 + side) * 2);
      pen.begin().tube(s0.x, s0.y, 3.2, hand.x, hand.y, 1.6).body(alpha(body, 0.9), { line: alpha(shade(pal.base, 0.5), 0.5) });
    }
    if (!headless) {
      const hp = P(3, 0, bh + 22);
      pen.begin().circle(hp.x, hp.y, 10).body(alpha(mix(body, [1, 1, 1, 1], 0.2), 0.95), { line: alpha(shade(pal.base, 0.5), 0.6) });
      const hairB = P(-8, 0, bh + 10);
      pen.begin().tube(hp.x - rig.fwd()[0] * 3, hp.y - 3, 9.5, hairB.x, hairB.y, 6).paint(alpha([0.12, 0.12, 0.18, 1], rig.vis(1, 0, 0) < -0.3 ? 0.95 : 0.55));
      if (tall) {
        pen.begin().poly([hp.x - 8, hp.y - 6, hp.x + 8, hp.y - 6, hp.x + 3, hp.y - 26, hp.x - 3, hp.y - 26], true).body([0.95, 0.95, 0.92, 1]);
      }
      eyes(sc, 3, 0, bh + 22, 10, 2.6, { glow: true, spread: 0.38, up: 0 });
      if (rig.vis(1, 0, 0) > 0.2) {
        const m = P(12, 0, bh + 17);
        pen.begin().ellipse(m.x, m.y, 2.2, 1.6 + Math.max(mo.strike, 0) * 2).paint([0.1, 0.08, 0.15, 0.85]);
      }
      sc.crown = { x: hp.x, y: hp.y - (tall ? 26 : 10), r: 5, d: 0 };
    } else {
      const n = P(2, 0, bh + 14);
      pen.glow(n.x, n.y - 4, 7, 9, alpha(pal.eye, 0.8));
      sc.crown = { x: n.x, y: n.y - 6, r: 5, d: 0 };
    }
  });
}
