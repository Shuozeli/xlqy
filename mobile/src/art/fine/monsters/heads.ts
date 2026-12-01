// Heads for upright monsters: human/demon faces with hair styles and horns,
// and animal heads (ox, goat, horse, boar, wolf, bear, elephant, deer, cat,
// turtle) on guards, reusing the quadruped muzzle and ears.

import { alpha, mix, shade, type Rgba } from '../../color';
import { horns } from './beasts';
import type { BipedHead } from './biped';
import { eyes, horn, teeth } from './parts';
import { ear, muzzle, type HeadGeo, type Quad } from './quadruped';
import type { Sc } from './scene';

export interface Face {
  hair: Rgba;
  style: 'bun' | 'long' | 'topknot' | 'wild' | 'bald' | 'band';
  horns?: boolean;
  fangs?: boolean;
  beard?: boolean;
  glow?: boolean;
  /** Fox / cat ears on top. */
  ears?: boolean;
}

export function humanHead(sc: Sc, g: BipedHead, skin: Rgba, o: Face): void {
  const { rig, pen, pal, mo } = sc;
  const { p, r } = g;
  const front = rig.vis(1, 0, 0);
  const fx = rig.fwd()[0];
  if (o.ears) for (const side of [-1, 1]) {
    const a = rig.p(g.f - r * 0.1, side * r * 0.45, g.h + r * 0.75);
    const b = rig.p(g.f - r * 0.5, side * r * 0.65, g.h + r * 0.45);
    const t = rig.p(g.f - r * 0.4, side * r * 0.75, g.h + r * 1.6);
    pen.begin().poly([a.x, a.y, t.x, t.y, b.x, b.y]).body(o.hair);
  }
  pen.begin().ellipse(p.x, p.y, r * 0.92, r);
  pen.body(skin);
  if (front > -0.25) {
    for (const side of [-1, 1]) {
      if (rig.vis(0, side, 0) < -0.2) continue;
      const e = rig.p(g.f - r * 0.05, side * r * 0.92, g.h - r * 0.05);
      pen.begin().ellipse(e.x, e.y, r * 0.16, r * 0.26).body(shade(skin, 0.92), { lwk: 0.5 });
    }
  }
  // Hair cap: covers the back half; the whole head from behind.
  pen.begin();
  if (front < -0.35) pen.ellipse(p.x, p.y - r * 0.08, r * 0.96, r * 1.02);
  else pen.ellipse(p.x - fx * r * 0.28, p.y - r * 0.42, r * (0.98 - Math.abs(fx) * 0.1), r * 0.66, -fx * 0.25);
  if (o.style === 'bun') pen.circle(p.x - fx * r * 0.35, p.y - r * 1.0, r * 0.42);
  if (o.style === 'topknot') pen.tube(p.x - fx * r * 0.2, p.y - r * 0.9, r * 0.3, p.x - fx * r * 0.45, p.y - r * 1.45, r * 0.18);
  if (o.style === 'wild') {
    const pts: number[] = [];
    for (let i = 0; i <= 8; i++) {
      const a = Math.PI * (1.0 + i / 8);
      const rr = r * (i % 2 ? 1.05 : 1.4);
      pts.push(p.x + Math.cos(a) * rr - fx * r * 0.2, p.y - r * 0.2 + Math.sin(a) * rr);
    }
    pen.poly(pts);
  }
  if (o.style !== 'bald') pen.body(o.hair);
  else pen.ctx.beginPath();
  if (o.style === 'band') {
    pen.begin().tube(p.x - r * 0.95, p.y - r * 0.45, r * 0.16, p.x + r * 0.95, p.y - r * 0.45, r * 0.16).body(pal.accent);
  }
  if (front > -0.1) {
    eyes(sc, g.f, 0, g.h + r * 0.05, r, r * 0.17, { sclera: !o.glow, glow: o.glow, spread: 0.36, up: 0, brow: o.horns || o.beard });
    if (front > 0.15) {
      const m = rig.p(g.f + r * 0.85, 0, g.h - r * 0.5);
      if (o.beard) {
        pen.begin().poly([m.x - r * 0.5, m.y - r * 0.2, m.x + r * 0.5, m.y - r * 0.2, m.x + fx * r * 0.2, m.y + r * 0.9], true);
        pen.body(shade(o.hair, 0.9), { lwk: 0.6 });
      }
      const open = mo.pose === 'attack' && mo.strike > 0.3;
      pen.begin().ellipse(m.x, m.y, r * (open ? 0.26 : 0.22), r * (open ? 0.14 : 0.04)).paint([0.45, 0.12, 0.14, 1]);
      if (o.fangs) teeth(pen, m.x - r * 0.22, m.y - r * 0.05, m.x + r * 0.22, m.y - r * 0.05, 2, r * 0.22);
    }
  }
  if (o.horns) for (const side of [-1, 1]) {
    const a = rig.p(g.f + r * 0.2, side * r * 0.45, g.h + r * 0.8);
    const t = rig.p(g.f - r * 0.5, side * r * (sc.boss ? 1.25 : 0.95), g.h + r * (sc.boss ? 2.1 : 1.7));
    horn(pen, a, t, r * 0.2, pal.horn, side * r * 0.35);
  }
}

/** Long hair falling down the back (drawn on the back layer). */
export function backHair(sc: Sc, g: BipedHead, hair: Rgba): void {
  const { rig, pen, mo } = sc;
  const a = rig.p(g.f - g.r * 0.3, 0, g.h);
  const b = rig.p(g.f - g.r * 0.9, Math.sin(mo.t) * 1.5, g.h - g.r * 3.4);
  pen.begin().tube(a.x, a.y, g.r * 1.0, b.x, b.y, g.r * 0.7);
  pen.body(hair);
  pen.inside(() => pen.glow(a.x - g.r * 0.4, a.y, g.r * 0.6, g.r * 2.5, alpha(mix(hair, [1, 1, 1, 1], 0.4), 0.4)));
}

export type Beast = 'ox' | 'goat' | 'horse' | 'boar' | 'wolf' | 'bear' | 'elephant' | 'deer' | 'cat' | 'turtle';

export function beastKind(name: string): Beast {
  const rules: [RegExp, Beast][] = [[/牛/, 'ox'], [/羊/, 'goat'], [/马/, 'horse'], [/猪/, 'boar'], [/狼|犬|狗/, 'wolf'], [/熊/, 'bear'], [/象/, 'elephant'], [/鹿/, 'deer'], [/虎|豹|狮/, 'cat'], [/龟/, 'turtle']];
  for (const [re, k] of rules) if (re.test(name)) return k;
  return 'ox';
}

const SNOUT: Record<Beast, [number, number, Quad['ear'], number]> = {
  ox: [7, 5.5, 'floppy', 6], goat: [8, 4, 'floppy', 6], horse: [12, 4.6, 'point', 6], boar: [7, 5.5, 'point', 6],
  wolf: [9, 4, 'point', 8], bear: [6, 5, 'round', 4], elephant: [13, 4, 'floppy', 12], deer: [8, 3.8, 'point', 7],
  cat: [4, 4.6, 'round', 5], turtle: [5, 4.5, 'none', 0],
};

/** An animal head on a biped neck. */
export function animalHead(sc: Sc, g: BipedHead, kind: Beast, fur: Rgba): void {
  const { rig, pen, pal } = sc;
  const [snout, snoutR, earK, earS] = SNOUT[kind];
  const r = g.r * 1.05;
  const q = { head: r, snout, snoutR, ear: earK, earS } as Quad;
  const geo: HeadGeo = { f: g.f, h: g.h, r, tf: g.f + r * 0.45 + snout, th: g.h - r * 0.3, p: g.p, bodyH: 0, q };
  const tip = rig.p(geo.tf, 0, geo.th);
  const ahead = tip.d - g.p.d > 0.3;
  for (const side of [-1, 1]) if (earK !== 'none' && rig.vis(0, side, 0) < 0) ear(sc, q, g.f, g.h, side);
  if (!ahead) muzzle(sc, q, geo, Math.max(sc.mo.strike, 0));
  pen.begin().circle(g.p.x, g.p.y, r);
  pen.body(fur);
  eyes(sc, g.f, 0, g.h + r * 0.15, r, r * 0.19, { spread: 0.5, brow: true, slit: kind === 'goat' || kind === 'cat' });
  if (ahead) muzzle(sc, q, geo, Math.max(sc.mo.strike, 0));
  for (const side of [-1, 1]) if (earK !== 'none' && rig.vis(0, side, 0) >= 0) ear(sc, q, g.f, g.h, side);
  if (kind === 'ox') horns(sc, geo, 'ox');
  if (kind === 'goat') horns(sc, geo, 'curl');
  if (kind === 'deer') horns(sc, geo, 'antler');
  if (kind === 'boar' || kind === 'elephant') for (const side of [-1, 1]) {
    horn(pen, rig.p(geo.tf - 2, side * 3.5, geo.th - 1.5), rig.p(geo.tf + 1, side * 5, geo.th + (kind === 'boar' ? 6 : -6)), 1.5, pal.horn, side, 0);
  }
  if (kind === 'horse') {
    const a = rig.p(g.f - r * 0.6, 0, g.h + r * 0.9);
    const b = rig.p(g.f - r * 1.2, 0, g.h - r * 1.6);
    pen.begin().tube(a.x, a.y, r * 0.35, b.x, b.y, r * 0.25).body(shade(pal.dark, 0.8));
  }
}
