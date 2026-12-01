// Plant demons: walking tree spirits (bark trunk with a hollow face, branch
// arms, root legs, leafy crown), flower demons (petal disc with a toothed
// maw on a leafy stem) and creeping thorny vines with a bud head.

import { alpha, mix, shade, type Rgba } from '../../color';
import { Rng } from '../../noise';
import type { Pt } from './kit';
import { teeth } from './parts';
import { lieBack, lieFlat, lieSide, react, swing, type Sc } from './scene';
import { chain } from './serpents';

const BARK: Rgba = [0.42, 0.3, 0.2, 1];
const LEAF: Rgba = [0.3, 0.55, 0.24, 1];

function leaf(sc: Sc, p: Pt, dx: number, dy: number, len: number, color: Rgba): void {
  const { pen } = sc;
  const nx = -dy * 0.35;
  const ny = dx * 0.35;
  pen.begin().poly([p.x, p.y, p.x + dx * len * 0.5 + nx * len, p.y + dy * len * 0.5 + ny * len, p.x + dx * len, p.y + dy * len, p.x + dx * len * 0.5 - nx * len, p.y + dy * len * 0.5 - ny * len], true);
  pen.body(color, { lwk: 0.6 });
  pen.begin().line([p.x, p.y, p.x + dx * len * 0.9, p.y + dy * len * 0.9]).ink(shade(color, 0.6), 0.5);
}

function hollowFace(sc: Sc, f: number, h: number, r: number): void {
  const { rig, pen, pal, mo } = sc;
  if (rig.vis(1, 0, 0) < -0.1) return;
  for (const side of [-1, 1]) {
    if (rig.vis(0.8, side * 0.5, 0) < -0.1) continue;
    const e = rig.p(f + r * 0.9, side * r * 0.38, h);
    pen.begin().ellipse(e.x, e.y, r * 0.2, r * 0.13, side * 0.3).paint([0.08, 0.05, 0.03, 1]);
    if (!mo.dead) pen.glow(e.x, e.y, r * 0.28, r * 0.22, alpha(mix(pal.eye, [0.6, 1, 0.4, 1], 0.5), 0.9));
  }
  const m = rig.p(f + r * 0.9, 0, h - r * 0.45);
  pen.begin().ellipse(m.x, m.y, r * 0.3, r * (0.1 + Math.max(mo.strike, 0) * 0.15)).paint([0.08, 0.05, 0.03, 1]);
}

export function treant(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieBack(sc, 20, 10);
  react(sc, 5, 0.12);
  const rig = sc.rig;
  const bark = mix(BARK, pal.base, 0.35);
  const bare = /枯/.test(sc.name);
  const blossom = /桃|花/.test(sc.name);
  for (let k = 0; k < 4; k++) {
    const a = (k / 4) * Math.PI * 2 + 0.6;
    const root = rig.p(Math.cos(a) * 6, Math.sin(a) * 6, 14);
    L.add(root.d, () => {
      const [sw, lift] = swing(mo, k * Math.PI * 0.5);
      const kn = rig.p(Math.cos(a) * 14 + sw * 3, Math.sin(a) * 14, 8 + lift * 4);
      const ft = rig.p(Math.cos(a) * 22 + sw * 6, Math.sin(a) * 22, 1 + lift * 3);
      pen.begin().tube(root.x, root.y, 5, kn.x, kn.y, 3.4).tube(kn.x, kn.y, 3.4, ft.x, ft.y, 1.2).body(shade(bark, 0.85));
    });
  }
  const trunk = rig.p(0, 0, 36);
  L.add(trunk.d, () => {
    const a = rig.p(0, 0, 12);
    const b = rig.p(Math.max(mo.strike, 0) * 4, 0, 62);
    pen.begin().tube(a.x, a.y, 13, trunk.x, trunk.y, 11).tube(trunk.x, trunk.y, 11, b.x, b.y, 8);
    pen.body(bark);
    pen.inside(() => {
      const rng = new Rng(sc.seed ^ 0xba4c);
      pen.begin();
      for (let i = 0; i < Math.round(9 * sc.det); i++) {
        const x = trunk.x + rng.range(-11, 11);
        const y = rng.range(b.y, a.y);
        pen.line([x, y, x + rng.range(-1.5, 1.5), y + rng.range(6, 14)], true);
      }
      pen.ink(alpha(shade(bark, 0.45), 0.8), 0.8);
    });
    hollowFace(sc, 0, 44, 12);
  });
  for (const side of [-1, 1]) {
    const sh = rig.p(0, side * 9, 54);
    L.add(sh.d + 0.1, () => {
      const up = mo.pose === 'attack' && side > 0 ? Math.max(mo.strike, -0.3) : 0;
      const el = rig.p(6 + up * 10, side * 20, 50 + Math.sin(mo.t + side) * 2 + up * 10);
      const hd = rig.p(10 + up * 18, side * 24, 38 + up * 22);
      pen.begin().tube(sh.x, sh.y, 4.2, el.x, el.y, 3).tube(el.x, el.y, 3, hd.x, hd.y, 1.2);
      const tw = rig.p(14 + up * 18, side * 28, 44 + up * 22);
      pen.tube(el.x, el.y, 1.6, tw.x, tw.y, 0.6);
      pen.body(shade(bark, rig.vis(0, side, 0) < 0 ? 0.8 : 0.95));
      if (!bare) leaf(sc, hd, side * 0.3, 0.9, 7, mix(LEAF, pal.base, 0.2));
    });
  }
  const cr = rig.p(-2, 0, 74);
  L.add(Math.max(trunk.d, cr.d) + (rig.vy < 0 ? 1 : -0.05), () => {
    if (bare) {
      pen.begin();
      for (let i = 0; i < 5; i++) {
        const a = rig.p(0, (i - 2) * 3, 62);
        const t = rig.p(-2 + (i % 2) * 4, (i - 2) * 9, 82 + (i % 3) * 5);
        pen.line([a.x, a.y, (a.x + t.x) / 2 + (i - 2), (a.y + t.y) / 2, t.x, t.y], true);
      }
      pen.ink(shade(bark, 0.8), 2.4);
      return;
    }
    const green = mix(LEAF, pal.base, 0.25);
    const rng = new Rng(sc.seed ^ 0x1eaf);
    pen.begin();
    for (let i = 0; i < 9; i++) {
      const a = (i / 9) * Math.PI * 2;
      pen.circle(cr.x + Math.cos(a) * 15 + rng.range(-2, 2), cr.y + Math.sin(a) * 9 + rng.range(-2, 2), 10 + rng.range(-2, 2));
    }
    pen.circle(cr.x, cr.y - 3, 15);
    pen.body(green);
    pen.inside(() => {
      pen.glow(cr.x - 8, cr.y - 10, 16, 12, alpha(mix(green, [1, 1, 0.7, 1], 0.45), 0.8));
      pen.begin();
      for (let i = 0; i < Math.round(12 * sc.det); i++) pen.ellipse(cr.x + rng.range(-24, 24), cr.y + rng.range(-16, 12), 2.2, 1.3, rng.range(-1, 1));
      pen.paint(blossom ? [1, 0.7, 0.78, 1] : alpha(shade(green, 0.6), 0.7));
    });
    sc.crown = { x: cr.x, y: cr.y - 18, r: 6, d: cr.d };
  });
}

export function flower(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieSide(sc, 20, 8);
  const rig = sc.rig;
  const sway = mo.dead ? 0 : Math.sin(mo.t) * (mo.gait ? 5 : 2) + Math.max(mo.strike, 0) * 12 - mo.recoil * 8;
  const fh = 58;
  const stem = mix(LEAF, [0.2, 0.45, 0.2, 1], 0.4);
  const petal = pal.base;
  for (const side of [-1, 1]) {
    const b = rig.p(0, side * 3, 4);
    L.add(b.d + 0.05, () => {
      const t = rig.p(4, side * 18, 14 + Math.sin(mo.t + side) * 2);
      leaf(sc, b, (t.x - b.x) / 18, (t.y - b.y) / 18, 20, stem);
    });
  }
  const top = rig.p(sway, 0, fh);
  L.add(0, () => {
    const a = rig.p(0, 0, 2);
    const m = rig.p(sway * 0.3 - 3, 0, fh * 0.5);
    pen.begin().line([a.x, a.y, m.x, m.y, top.x, top.y], true).ink(shade(stem, 0.5), 5.4);
    pen.begin().line([a.x, a.y, m.x, m.y, top.x, top.y], true).ink(stem, 3.6);
    const lf = rig.p(sway * 0.4, 0, fh * 0.55);
    leaf(sc, lf, 0.9, -0.3, 13, stem);
    leaf(sc, lf, -0.9, -0.2, 11, shade(stem, 0.9));
  });
  const maw = /食人|血|毒/.test(sc.name);
  const face = rig.vis(1, 0, 0);
  L.add(top.d + 0.5, () => {
    const n = 8;
    const R = 17;
    const ring = (k: number, rad: number, phase: number) => {
      pen.begin();
      for (let i = 0; i < n; i++) {
        const a = (i / n) * Math.PI * 2 + phase;
        const c = rig.p(sway + 3, Math.cos(a) * rad * 0.62, fh + Math.sin(a) * rad * 0.62);
        const t = rig.p(sway + 3 - rad * 0.1, Math.cos(a) * rad * 1.15, fh + Math.sin(a) * rad * 1.15);
        pen.tube(c.x, c.y, rad * 0.32, t.x, t.y, rad * 0.24);
      }
      pen.body(shade(petal, k));
      pen.inside(() => pen.glow(top.x, top.y, rad * 0.8, rad * 0.8, alpha(mix(petal, [1, 1, 0.85, 1], 0.6), 0.8)));
    };
    ring(0.8, R, Math.PI / n);
    ring(1, R * 0.82, 0);
    const cen = rig.p(sway + 6, 0, fh);
    pen.begin().ellipse(cen.x, cen.y, 9 * (0.35 + 0.65 * Math.max(face, 0.1)), 9);
    pen.body(maw ? [0.5, 0.08, 0.12, 1] : [0.95, 0.78, 0.25, 1], { lit: 1.2 });
    if (face > 0.1) {
      if (maw) {
        const open = 2 + Math.max(mo.strike, 0) * 4;
        teeth(pen, cen.x - 6 * face, cen.y - open, cen.x + 6 * face, cen.y - open, 4, 3);
        teeth(pen, cen.x - 6 * face, cen.y + open, cen.x + 6 * face, cen.y + open, 4, -3);
      } else {
        pen.begin().circle(cen.x - 3 * face, cen.y - 1.5, 1.4).circle(cen.x + 3 * face, cen.y - 1.5, 1.4).paint([0.15, 0.08, 0.05, 1]);
        pen.begin().line([cen.x - 2.5 * face, cen.y + 2.5, cen.x, cen.y + 4, cen.x + 2.5 * face, cen.y + 2.5], true).ink([0.4, 0.15, 0.1, 1], 0.8);
      }
    }
    sc.crown = { x: top.x, y: top.y - R - 2, r: 6, d: top.d };
  });
}

export function vine(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieFlat(sc, 0.5, true);
  react(sc, 10);
  const rig = sc.rig;
  const green = mix(LEAF, pal.base, 0.4);
  const nodes: [number, number, number, number][] = [];
  const n = 12;
  for (let i = 0; i < n; i++) {
    const s = i / (n - 1);
    const rise = s < 0.4 && !mo.dead ? (0.4 - s) / 0.4 : 0;
    nodes.push([16 - s * 46 + Math.max(mo.strike, 0) * 10 * (1 - s), Math.sin(s * 8 - mo.t) * 12 * s, 4 + rise * (50 + Math.sin(mo.t) * 4), 4.5 - s * 2.5]);
  }
  L.add(0, () => {
    const P = chain(sc, nodes, green, null, 0);
    pen.begin();
    for (let i = 1; i < P.length; i++) {
      const r = nodes[i][3];
      pen.poly([P[i].x - 1, P[i].y - r * 0.6, P[i].x + 1, P[i].y - r * 0.6, P[i].x, P[i].y - r - 3]);
    }
    pen.body([0.82, 0.78, 0.6, 1], { lwk: 0.4 });
    for (let i = 2; i < P.length; i += 2) leaf(sc, P[i], i % 4 ? 0.7 : -0.7, -0.6, 9, shade(green, 1.1));
    const h = P[0];
    pen.begin().ellipse(h.x, h.y, 8, 10).body(mix(pal.accent, [0.85, 0.2, 0.3, 1], 0.5));
    if (rig.vis(1, 0, 0) > -0.2) teeth(pen, h.x - 4, h.y, h.x + 4, h.y, 3, 3.5);
    sc.crown = { x: h.x, y: h.y - 10, r: 5, d: 0 };
  });
}
