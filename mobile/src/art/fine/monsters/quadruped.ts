// A parametric four-legged body: spine chain, jointed legs with a trot gait,
// neck and head with snout, jaw, ears and eyes, a swaying tail and coat
// patterns (fur, stripes, rosettes, scales, shag). Species give proportions
// and head extras (horns, tusks, manes, antlers).

import { alpha, mix, shade, type Rgba } from '../../color';
import { lerp, type Pt } from './kit';
import { claws, eyes, strokes, teeth } from './parts';
import { coat, tail } from './quad_coat';
import { lieFlat, lieSide, react, swing, type Sc } from './scene';

export interface Quad {
  /** Half the shoulder-to-hip length. */
  len: number;
  chest: number;
  hip: number;
  /** Ground to body underside. */
  leg: number;
  legR: number;
  neck: number;
  /** Head height above the spine. */
  neckUp: number;
  head: number;
  snout: number;
  snoutR: number;
  ear: 'point' | 'round' | 'long' | 'floppy' | 'none';
  earS: number;
  tail: 'bushy' | 'thin' | 'tuft' | 'short' | 'heavy' | 'none';
  tailL: number;
  coat: 'fur' | 'stripe' | 'spot' | 'scale' | 'smooth' | 'shag';
  paw: 'claw' | 'hoof';
  slit?: boolean;
  /** Lateral leg splay (lizards). */
  sprawl?: number;
  /** Dead pose flattens instead of rolling onto the side (low lizards). */
  flat?: boolean;
}

export interface HeadGeo {
  f: number;
  h: number;
  r: number;
  /** Snout tip (creature space). */
  tf: number;
  th: number;
  p: Pt;
  bodyH: number;
  q: Quad;
}

/** Ornaments; 'back' draws before the head sphere, 'front' after the face, 'body' over the back. */
export type Extra = (sc: Sc, g: HeadGeo, layer: 'back' | 'front' | 'body') => void;

const NOSE: Rgba = [0.12, 0.08, 0.09, 1];
const MOUTH: Rgba = [0.42, 0.08, 0.1, 1];

export function quadruped(sc: Sc, q: Quad, extra?: Extra): void {
  const { pen, pal, mo, L } = sc;
  const bodyH = q.leg + q.chest * 0.8;
  if (mo.dead && q.flat) lieFlat(sc, 0.4, true);
  else if (mo.dead) lieSide(sc, bodyH, q.chest * 0.85);
  const rig = sc.rig;
  react(sc, q.len * 0.3);
  const lunge = Math.max(mo.strike, 0);
  const breath = mo.pose === 'idle' ? Math.sin(mo.t) * 0.03 : 0;
  const chain: [number, number, number][] = [];
  for (let k = 0; k <= 4; k++) {
    const s = k / 4;
    chain.push([lerp(-q.len, q.len, s), bodyH + (s - 0.5) * q.chest * 0.25 - Math.sin(s * Math.PI) * q.chest * 0.06, lerp(q.hip, q.chest, s) * (1 + breath)]);
  }
  const centre = rig.p(0, 0, bodyH);
  const hf = q.len + q.chest * 0.35 + q.neck + lunge * 6 - Math.max(-mo.strike, 0) * 4;
  const hh = bodyH + q.neckUp - lunge * q.neckUp * 0.4 + (mo.gait ? Math.sin(mo.t * 2) * 1.2 : 0);
  const hp = rig.p(hf, 0, hh);
  const tf = hf + q.head * 0.45 + q.snout;
  const th = hh - q.head * 0.3;
  const geo: HeadGeo = { f: hf, h: hh, r: q.head, tf, th, p: hp, bodyH, q };

  // Body and neck, then coat patterns clipped to it.
  L.add(centre.d, () => {
    pen.begin();
    for (let k = 0; k < chain.length - 1; k++) {
      const a = rig.p(chain[k][0], 0, chain[k][1]);
      const b = rig.p(chain[k + 1][0], 0, chain[k + 1][1]);
      pen.tube(a.x, a.y, chain[k][2], b.x, b.y, chain[k + 1][2]);
    }
    const n0 = rig.p(q.len + q.chest * 0.1, 0, bodyH + q.chest * 0.3);
    const n1 = rig.p(hf - q.head * 0.35, 0, hh - q.head * 0.25);
    pen.tube(n0.x, n0.y, q.chest * 0.66, n1.x, n1.y, q.head * 0.72);
    pen.body(pal.base);
    pen.inside(() => coat(sc, q, bodyH, centre));
    extra?.(sc, geo, 'body');
  });

  // Legs: trot (diagonal pairs together).
  const stride = q.leg * 0.42;
  const LEGS: [number, number, number][] = [[1, -1, 0], [1, 1, Math.PI], [-1, -1, Math.PI], [-1, 1, 0]];
  for (const [fr, side, off] of LEGS) {
    const [sw, lift] = swing(mo, off);
    const ft = fr > 0 ? q.len * 0.78 : -q.len * 0.8;
    const ls = side * (fr > 0 ? q.chest : q.hip) * 0.5 * (1 + (q.sprawl ?? 0));
    let pf = ft + sw * stride + (q.sprawl ?? 0) * fr * 4;
    let ph = lift * q.leg * 0.22;
    if (fr > 0 && side > 0 && q.paw === 'claw' && lunge > 0) {
      pf += lunge * q.leg * 0.55;
      ph += lunge * q.leg * 0.55;
    }
    const topH = bodyH - q.chest * 0.25;
    const pts: [number, number, number, number][] = fr > 0
      ? [[ft, topH, q.legR, 0], [ft - 1.5, lerp(topH, ph, 0.45), q.legR * 0.8, 0], [pf + 1, ph + q.leg * 0.2, q.legR * 0.6, 0], [pf + 2, ph + q.legR * 0.5, q.legR * 0.62, 0]]
      : [[ft, topH, q.legR * 1.3, 0], [ft + q.leg * 0.14, lerp(topH, ph, 0.38), q.legR * 0.95, 0], [pf - q.leg * 0.14, ph + q.leg * 0.34, q.legR * 0.6, 0], [pf, ph + q.legR * 0.5, q.legR * 0.62, 0]];
    const top = rig.p(ft, ls, topH);
    const far = rig.vis(0, side, 0) < -0.05;
    L.add(top.d, () => {
      const P = pts.map(([f, h]) => rig.p(f, ls, h));
      pen.begin();
      for (let i = 0; i < 3; i++) pen.tube(P[i].x, P[i].y, pts[i][2], P[i + 1].x, P[i + 1].y, pts[i + 1][2]);
      const foot = P[3];
      pen.ellipse(foot.x + rig.fwd()[0] * q.legR * 0.35, foot.y, q.legR * 0.85, q.legR * 0.5);
      pen.body(far ? shade(pal.base, 0.78) : pal.base);
      if (q.paw === 'hoof') {
        pen.begin().ellipse(foot.x + rig.fwd()[0] * q.legR * 0.3, foot.y + q.legR * 0.15, q.legR * 0.78, q.legR * 0.42);
        pen.body(shade(pal.dark, 0.6), { lit: 0.6, lwk: 0.6 });
      } else if (sc.det > 0.7) {
        claws(pen, foot.x + rig.fwd()[0] * q.legR * 0.8, foot.y + q.legR * 0.1, rig.fwd()[0], 0.3, q.legR * 0.55, pal.horn);
      }
    });
  }

  // Tail.
  if (q.tail !== 'none') {
    const base = rig.p(-q.len - q.hip * 0.55, 0, bodyH + q.hip * 0.3);
    L.add(base.d - 0.2, () => tail(sc, q, bodyH));
  }

  // Head, snout and ears.
  const tip = rig.p(tf, 0, th);
  for (const side of [-1, 1]) if (q.ear !== 'none') L.add(rig.p(hf - q.head * 0.3, side * q.head * 0.5, hh + q.head * 0.6).d, () => ear(sc, q, hf, hh, side));
  L.add(hp.d, () => {
    extra?.(sc, geo, 'back');
    pen.begin().circle(hp.x, hp.y, q.head);
    pen.body(mix(pal.base, pal.belly, 0.08));
    pen.inside(() => {
      pen.glow(hp.x + rig.fwd()[0] * q.head * 0.5, hp.y + q.head * 0.55, q.head * 0.8, q.head * 0.55, alpha(pal.belly, 0.75));
      if (sc.det > 0.8) strokes(pen, hp.x, hp.y - q.head * 0.2, q.head * 0.7, q.head * 0.5, -rig.fwd()[0], -0.4, Math.round(5 * sc.det), q.head * 0.3, alpha(pal.dark, 0.5), 0.45, sc.seed + 7);
    });
    eyes(sc, hf, 0, hh + q.head * 0.12, q.head, q.head * 0.2, { slit: q.slit, spread: 0.5, brow: sc.boss || /魔|妖|凶|恶|血/.test(sc.name) });
    sc.crown = { x: hp.x, y: hp.y - q.head * 0.9, r: q.head * 0.55, d: hp.d };
  });
  if (q.snout > 0) L.add(hp.d + (tip.d - hp.d) - 0.4, () => muzzle(sc, q, geo, Math.max(mo.strike, 0)));
  L.add(Math.max(hp.d, tip.d) + 0.1, () => extra?.(sc, geo, 'front'));
}

export function muzzle(sc: Sc, q: Quad, g: HeadGeo, open: number): void {
  const { rig, pen, pal } = sc;
  const rf = g.f + q.head * 0.3;
  const rh = g.h - q.head * 0.12;
  const root = rig.p(rf, 0, rh);
  const tip = rig.p(g.tf, 0, g.th);
  if (open > 0.05) {
    const jt = rig.p(g.tf - 2, 0, g.th - q.snoutR * 0.9 - open * q.head * 0.75);
    const jr = rig.p(rf, 0, rh - q.snoutR * 0.8);
    pen.begin().poly([root.x, root.y, tip.x, tip.y, jt.x, jt.y, jr.x, jr.y]).paint(MOUTH);
    pen.begin().tube(jr.x, jr.y, q.snoutR * 0.7, jt.x, jt.y, q.snoutR * 0.45);
    pen.body(shade(pal.base, 0.85));
    if (Math.abs(rig.vx) > 0.3) teeth(pen, jt.x - rig.vx * 1.5, jt.y - q.snoutR * 0.4, jr.x, jr.y - q.snoutR * 0.5, 3, -q.snoutR * 0.45);
  }
  pen.begin().tube(root.x, root.y, q.snoutR, tip.x, tip.y, q.snoutR * 0.72);
  pen.body(mix(pal.base, pal.belly, 0.25));
  pen.inside(() => pen.glow(tip.x, tip.y + q.snoutR * 0.7, q.snout * 0.8 + q.snoutR, q.snoutR * 0.8, alpha(pal.belly, 0.9)));
  const nv = rig.vis(1, 0, 0.3);
  if (nv > -0.4) {
    const nx = tip.x + rig.vx * q.snoutR * 0.55;
    const ny = tip.y - q.snoutR * 0.3;
    pen.begin().ellipse(nx, ny, q.snoutR * (0.3 + 0.25 * Math.max(nv, 0)), q.snoutR * 0.32).paint(NOSE);
    pen.begin().circle(nx - q.snoutR * 0.12, ny - q.snoutR * 0.12, q.snoutR * 0.1).paint([1, 1, 1, 0.8]);
  }
  if (open > 0.05 && Math.abs(rig.vx) > 0.3) {
    teeth(pen, tip.x - rig.vx * 1, tip.y + q.snoutR * 0.55, root.x, root.y + q.snoutR * 0.7, 3, q.snoutR * 0.55);
  } else if (Math.abs(rig.vx) > 0.2) {
    pen.begin().line([tip.x - rig.vx * q.snoutR * 0.2, tip.y + q.snoutR * 0.45, (tip.x + root.x) / 2, tip.y + q.snoutR * 0.62, root.x, root.y + q.snoutR * 0.5], true);
    pen.ink(shade(pal.dark, 0.5), Math.max(0.4, q.snoutR * 0.12));
  }
}

export function ear(sc: Sc, q: Quad, hf: number, hh: number, side: number): void {
  const { rig, pen, pal } = sc;
  const r = q.head;
  const s = q.earS;
  const tipOf: Record<Quad['ear'], [number, number, number]> = {
    point: [hf - r * 0.35, side * r * 0.62, hh + r * 0.7 + s],
    round: [hf - r * 0.3, side * r * 0.75, hh + r * 0.6 + s * 0.8],
    long: [hf - r * 0.7, side * r * 0.5, hh + r * 0.5 + s],
    floppy: [hf - r * 0.2, side * (r * 0.95 + s * 0.4), hh + r * 0.1 - s * 0.3],
    none: [hf, 0, hh],
  };
  const a = rig.p(hf - r * 0.05, side * r * 0.42, hh + r * 0.72);
  const b = rig.p(hf - r * 0.55, side * r * 0.62, hh + r * 0.5);
  const t = rig.p(...tipOf[q.ear]);
  const mx = (a.x + b.x) / 2;
  const my = (a.y + b.y) / 2;
  pen.begin();
  if (q.ear === 'long' || q.ear === 'round') pen.tube(mx, my, s * (q.ear === 'long' ? 0.2 : 0.35), t.x, t.y, s * 0.16);
  else pen.poly([a.x, a.y, t.x, t.y, b.x, b.y], q.ear === 'floppy');
  pen.body(shade(pal.base, 0.92));
  if (rig.vis(0.7, side * 0.3, 0.2) > -0.1) {
    const k = 0.55;
    pen.begin().poly([mx + (a.x - mx) * k, my + (a.y - my) * k, mx + (t.x - mx) * 0.8, my + (t.y - my) * 0.8, mx + (b.x - mx) * k, my + (b.y - my) * k], true);
    pen.paint(mix(pal.belly, [0.9, 0.55, 0.55, 1], 0.5));
  }
}
