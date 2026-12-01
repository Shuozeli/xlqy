// Quadruped tails and coat patterns (belly light, stripes, rosettes, scales,
// fur and shag strokes), drawn clipped inside the body.

import { alpha, mix, shade } from '../../color';
import { Rng } from '../../noise';
import { lerp, type Pt } from './kit';
import { scales, strokes } from './parts';
import type { Quad } from './quadruped';
import type { Sc } from './scene';

export function tail(sc: Sc, q: Quad, bodyH: number): void {
  const { rig, pen, pal, mo } = sc;
  const n = 6;
  const seg = q.tailL / n;
  const lift = { bushy: 0.22, thin: 0.25, tuft: -0.6, short: 0.9, heavy: -0.12, none: 0 }[q.tail];
  let f = -q.len - q.hip * 0.55;
  let h = bodyH + q.hip * 0.3;
  let a = lift;
  const pts: Pt[] = [];
  const rs: number[] = [];
  for (let k = 0; k <= n; k++) {
    const s = k / n;
    const sway = Math.sin(mo.t * (mo.gait ? 1 : 0.5) + s * 2) * s * (q.tail === 'heavy' ? 6 : 4) * (1 + mo.gait);
    pts.push(rig.p(f, sway, Math.max(h, 1)));
    const r0 = q.tail === 'bushy' ? q.hip * (0.2 + Math.sin(s * Math.PI * 0.85) * 0.35) : q.tail === 'heavy' ? q.hip * 0.65 * (1 - s * 0.85) : q.hip * 0.13 * (1 - s * 0.5);
    rs.push(Math.max(r0, 0.6));
    f -= seg * Math.cos(a);
    h += seg * Math.sin(a);
    if (q.tail === 'tuft' || q.tail === 'heavy') a -= 0.05;
    else a += q.tail === 'bushy' ? 0.07 : 0.04;
  }
  const len = q.tail === 'short' ? 2 : n;
  pen.begin();
  for (let k = 0; k < len; k++) pen.tube(pts[k].x, pts[k].y, rs[k], pts[k + 1].x, pts[k + 1].y, rs[k + 1]);
  if (q.tail === 'tuft') pen.ellipse(pts[n].x, pts[n].y, q.hip * 0.22, q.hip * 0.3);
  pen.body(shade(pal.base, 0.95));
  if (q.tail === 'bushy') {
    const tp = pts[n];
    pen.inside(() => pen.glow(tp.x, tp.y, q.hip * 0.6, q.hip * 0.6, alpha(pal.belly, 0.85)));
  }
}

export function coat(sc: Sc, q: Quad, bodyH: number, c: Pt): void {
  const { rig, pen, pal } = sc;
  const fw = rig.fwd();
  const rx = Math.abs(rig.vx) * q.len + q.chest;
  pen.glow(c.x, c.y + q.chest * 0.85, rx, q.chest * 0.6, alpha(pal.belly, 0.7));
  const n = Math.round(10 * sc.det);
  const rng = new Rng(sc.seed ^ 0x51);
  if (q.coat === 'stripe') {
    pen.begin();
    for (let i = 0; i < 6; i++) {
      const f = lerp(-q.len * 1.05, q.len * 0.85, i / 5);
      for (const side of [-1, 1]) {
        if (rig.vis(0, side, 0.5) < -0.25) continue;
        const a = rig.p(f + 1, 0, bodyH + q.chest);
        const m = rig.p(f - 1, side * q.chest * 0.75, bodyH + q.chest * 0.5);
        const b = rig.p(f + 2, side * q.chest * 0.95, bodyH - q.chest * 0.2);
        pen.line([a.x, a.y, m.x, m.y, b.x, b.y], true);
      }
    }
    pen.ink(shade(pal.dark, 0.35), q.chest * 0.16);
  } else if (q.coat === 'spot') {
    pen.begin();
    for (let i = 0; i < n * 2; i++) {
      const f = lerp(-q.len, q.len, rng.next());
      const ang = rng.range(-0.3, Math.PI + 0.3);
      const nl = Math.cos(ang);
      const nh = Math.sin(ang);
      if (rig.vis(0, nl, nh) < 0.05) continue;
      const p = rig.p(f, nl * q.chest * 0.9, bodyH + nh * q.chest * 0.9);
      pen.ellipse(p.x, p.y, q.chest * 0.1, q.chest * 0.08);
    }
    pen.ink(shade(pal.dark, 0.4), q.chest * 0.06);
  } else if (q.coat === 'scale') {
    scales(pen, c.x, c.y - q.chest * 0.2, rx, q.chest * 0.8, Math.max(2.5, q.chest * 0.28), alpha(pal.dark, 0.6), 0.5);
  }
  if (q.coat !== 'smooth' && q.coat !== 'scale') {
    const len = q.coat === 'shag' ? q.chest * 0.55 : q.chest * 0.3;
    strokes(pen, c.x, c.y - q.chest * 0.3, rx * 0.9, q.chest * 0.6, -fw[0], 0.55, n, len, alpha(pal.dark, 0.55), 0.5, sc.seed);
    strokes(pen, c.x - fw[0] * 2, c.y - q.chest * 0.55, rx * 0.8, q.chest * 0.35, -fw[0], 0.4, Math.round(n * 0.6), len * 0.8, alpha(mix(pal.base, [1, 1, 1, 1], 0.45), 0.6), 0.45, sc.seed + 3);
  }
}
