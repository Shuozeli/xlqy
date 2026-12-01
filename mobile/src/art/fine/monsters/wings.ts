// Flapping wings in creature space: feathered (birds, harpies), membrane
// with finger bones (bats, dragons) and butterfly wings (fairies).

import { alpha, mix, shade, type Rgba } from '../../color';
import type { Pt } from './kit';
import type { Sc } from './scene';

export type WingKind = 'feather' | 'bat' | 'butterfly';

/** The flap angle (radians, up +) for the current pose. */
export function flapOf(sc: Sc, speed = 2): number {
  const { mo } = sc;
  if (mo.dead) return -0.15;
  if (mo.pose === 'attack') return 0.9 - Math.max(mo.strike, 0) * 1.4;
  if (mo.pose === 'hurt') return 0.6;
  return Math.sin(mo.t * speed) * (mo.gait ? 0.75 : 0.45) + 0.15;
}

/** Both wings at root (f, l, h) with half-span `span` (drawn in one go). */
export function wings(sc: Sc, f: number, l: number, h: number, kind: WingKind, span: number, color?: Rgba): void {
  for (const side of [-1, 1]) wing(sc, side, f, l, h, kind, span, color);
}

/** One wing (`side` −1 left, +1 right). */
export function wing(sc: Sc, side: number, f: number, l: number, h: number, kind: WingKind, span: number, color?: Rgba): void {
  const { rig, pen, pal } = sc;
  const a = flapOf(sc);
  const c = Math.cos(a);
  const s = Math.sin(a);
  const P = (ff: number, ll: number, hh: number): Pt => rig.p(f + ff, l + side * (2 + ll * c), h + ll * s + hh);
  const col = color ?? pal.base;
  const far = rig.vis(0, side, 0) < -0.1;
  const base = far ? shade(col, 0.82) : col;
  if (kind === 'butterfly') {
    const fore = [P(2, 0, 0), P(6, span * 0.5, span * 0.35), P(-2, span, span * 0.3), P(-8, span * 0.85, -span * 0.1), P(-4, span * 0.3, -span * 0.05)];
    const hind = [P(-2, 0, -2), P(-6, span * 0.55, -span * 0.2), P(-10, span * 0.7, -span * 0.55), P(-4, span * 0.3, -span * 0.5)];
    for (const [pts, k] of [[hind, 0.9], [fore, 1]] as const) {
      pen.begin().poly(pts.flatMap((p) => [p.x, p.y]), true);
      pen.body(alpha(shade(base, k), 0.92));
      pen.inside(() => pen.glow(pts[1].x, pts[1].y, span * 0.45, span * 0.45, alpha(mix(pal.accent, [1, 1, 1, 1], 0.3), 0.7)));
    }
    return;
  }
  const root = P(0, 0, 0);
  const wrist = P(4, span * 0.45, span * 0.12);
  const tip = P(-span * 0.35, span, kind === 'bat' ? span * 0.05 : -span * 0.05);
  const rear = P(-span * 0.25, 0, -2);
  if (kind === 'bat') {
    const f1 = P(-span * 0.55, span * 0.78, -span * 0.25);
    const f2 = P(-span * 0.45, span * 0.42, -span * 0.38);
    const pts = [root.x, root.y, wrist.x, wrist.y, tip.x, tip.y];
    const scal = (p: Pt, q: Pt) => pts.push((p.x + q.x) / 2 + (root.x - (p.x + q.x) / 2) * 0.18, (p.y + q.y) / 2 + (root.y - (p.y + q.y) / 2) * 0.18, q.x, q.y);
    scal(tip, f1);
    scal(f1, f2);
    scal(f2, rear);
    pen.begin().poly(pts, false);
    const mem = mix(base, pal.accent, 0.18);
    pen.body(alpha(mem, 0.95));
    pen.inside(() => pen.glow(wrist.x, wrist.y, span * 0.6, span * 0.5, alpha(mix(mem, [1, 0.85, 0.8, 1], 0.4), 0.55)));
    pen.begin().line([root.x, root.y, wrist.x, wrist.y, tip.x, tip.y]).line([wrist.x, wrist.y, f1.x, f1.y]).line([wrist.x, wrist.y, f2.x, f2.y]);
    pen.ink(shade(base, 0.45), Math.max(0.6, span * 0.035));
    return;
  }
  // Feathered: leading edge, scalloped primaries and secondaries.
  const pts = [root.x, root.y, wrist.x, wrist.y, tip.x, tip.y];
  const n = 6;
  for (let i = 1; i <= n; i++) {
    const t = i / n;
    const q = P(-span * (0.35 - t * 0.05) - Math.sin(t * Math.PI) * span * 0.25, span * (1 - t), -span * 0.12 * (1 - t) - 3 * Math.sin(t * Math.PI));
    pts.push(q.x, q.y);
  }
  pen.begin().poly(pts, true);
  pen.body(base);
  pen.inside(() => {
    pen.glow(wrist.x, wrist.y, span * 0.5, span * 0.3, alpha(mix(base, [1, 1, 1, 1], 0.4), 0.6));
    pen.begin();
    for (let i = 0; i < 7; i++) {
      const t = i / 6;
      const a0 = P(-2, span * (0.2 + t * 0.7), span * 0.05);
      const a1 = P(-span * 0.4, span * (0.1 + t * 0.85), -span * 0.15);
      pen.line([a0.x, a0.y, a1.x, a1.y]);
    }
    pen.ink(alpha(shade(base, 0.5), 0.8), Math.max(0.5, span * 0.025));
    const tipC = mix(base, pal.dark, 0.6);
    pen.glow(tip.x, tip.y, span * 0.45, span * 0.35, alpha(tipC, 0.75));
  });
}
