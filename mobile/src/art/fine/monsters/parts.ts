// Shared monster details: eyes with highlights, fur/scale strokes, teeth,
// claws, horns, wings membranes, boss crown and aura, ground shadow.

import { alpha, mix, shade, type Rgba } from '../../color';
import { Rng } from '../../noise';
import { clamp, outlineOf, TAU, type Pen, type Pt } from './kit';
import type { Sc } from './scene';

const WHITE: Rgba = [1, 1, 1, 1];
const PUPIL: Rgba = [0.06, 0.03, 0.05, 1];

export interface EyeOpt {
  /** Lateral spread of the eye normals (0 = together, 1 = on the sides). */
  spread?: number;
  /** Upward tilt of the eye normals. */
  up?: number;
  /** Vertical slit pupil (cats, snakes, dragons). */
  slit?: boolean;
  /** White sclera with coloured iris (humanoids) instead of an all-iris eye. */
  sclera?: boolean;
  /** Glowing eyes (undead, demons). */
  glow?: boolean;
  /** Angry brow stroke. */
  brow?: boolean;
}

/**
 * A pair of eyes on a head sphere at creature-space (f, l, h), radius r;
 * each eye radius er. Skips eyes facing away; closed in the dead pose.
 */
export function eyes(sc: Sc, f: number, l: number, h: number, r: number, er: number, o: EyeOpt = {}): void {
  const { rig, pen, pal, mo } = sc;
  const spread = o.spread ?? 0.55;
  const up = o.up ?? 0.15;
  for (const side of [-1, 1]) {
    let nf = Math.cos(spread * 1.2);
    let nl = side * Math.sin(spread * 1.2);
    let nh = up;
    const n = Math.hypot(nf, nl, nh);
    nf /= n;
    nl /= n;
    nh /= n;
    const vis = rig.vis(nf, nl, nh);
    if (vis < 0.08) continue;
    const p = rig.p(f + nf * r * 0.9, l + nl * r * 0.9, h + nh * r * 0.9);
    const w = er * (0.4 + 0.6 * clamp(vis, 0, 1));
    const fx = rig.fwd()[0];
    if (mo.dead) {
      pen.begin().line([p.x - w, p.y - er * 0.5, p.x + w, p.y + er * 0.5, p.x - w, p.y + er * 0.5, p.x + w, p.y - er * 0.5]);
      pen.ink(outlineOf(pal.base), Math.max(0.5, er * 0.3));
      continue;
    }
    if (o.glow) pen.glow(p.x, p.y, er * 2.6, er * 2.2, alpha(pal.eye, 0.45));
    pen.begin().ellipse(p.x, p.y, w, er);
    pen.body(o.sclera ? [0.97, 0.95, 0.9, 1] : pal.eye, { lit: 0.6, lwk: 0.6, line: PUPIL });
    const px = p.x + fx * w * 0.3;
    if (o.sclera) {
      pen.begin().ellipse(px, p.y, w * 0.6, er * 0.7);
      pen.paint(pal.eye);
    }
    pen.begin();
    if (o.slit) pen.ellipse(px, p.y, Math.max(w * 0.18, 0.25), er * 0.82);
    else pen.ellipse(px, p.y + er * 0.05, w * 0.42, er * 0.45);
    pen.paint(o.glow ? mix(pal.eye, WHITE, 0.6) : PUPIL);
    pen.begin().circle(p.x - w * 0.3, p.y - er * 0.35, Math.max(er * 0.26, 0.3)).paint(WHITE);
    if (o.brow) {
      pen.begin().line([p.x - w * 1.3 * side * Math.sign(fx || 1), p.y - er * 1.6, p.x + w * 1.1 * side * Math.sign(fx || 1), p.y - er * 0.95]);
      pen.ink(outlineOf(pal.base), er * 0.45);
    }
  }
}

/** Short strokes over an ellipse region, pointing along (dx, dy): fur, feathers, scales. */
export function strokes(pen: Pen, cx: number, cy: number, rx: number, ry: number, dx: number, dy: number, n: number, len: number, color: Rgba, w: number, seed: number): void {
  const rng = new Rng(seed);
  const m = Math.hypot(dx, dy) || 1;
  const ux = dx / m;
  const uy = dy / m;
  pen.begin();
  const pts: number[] = [];
  for (let i = 0; i < n; i++) {
    const a = rng.next() * TAU;
    const k = Math.sqrt(rng.next()) * 0.85;
    const x = cx + Math.cos(a) * rx * k;
    const y = cy + Math.sin(a) * ry * k;
    const l = len * (0.6 + rng.next() * 0.6);
    pts.length = 0;
    pts.push(x, y, x + ux * l * 0.5 + uy * l * 0.15, y + uy * l * 0.5 - ux * l * 0.1, x + ux * l, y + uy * l);
    pen.line(pts, true);
  }
  pen.ink(color, w);
}

/** Arcs in rows across an ellipse: scales / plates. */
export function scales(pen: Pen, cx: number, cy: number, rx: number, ry: number, size: number, color: Rgba, w: number): void {
  pen.begin();
  const rows = Math.max(2, Math.round((ry * 2) / size));
  for (let r = 0; r < rows; r++) {
    const y = cy - ry + (r + 0.5) * ((ry * 2) / rows);
    const half = rx * Math.sqrt(Math.max(0, 1 - ((y - cy) / ry) ** 2)) * 0.85;
    const cols = Math.max(1, Math.round((half * 2) / size));
    for (let c = 0; c < cols; c++) {
      const x = cx - half + (c + 0.5 + (r % 2) * 0.5) * ((half * 2) / cols);
      if (x > cx + half) continue;
      pen.line([x - size * 0.5, y, x, y + size * 0.45, x + size * 0.5, y], true);
    }
  }
  pen.ink(color, w);
}

/** A row of small fangs from a to b, pointing down (dir 1) or up (−1). */
export function teeth(pen: Pen, ax: number, ay: number, bx: number, by: number, n: number, size: number, dir = 1): void {
  pen.begin();
  for (let i = 0; i < n; i++) {
    const t0 = i / n;
    const t1 = (i + 1) / n;
    const x0 = ax + (bx - ax) * t0;
    const y0 = ay + (by - ay) * t0;
    const x1 = ax + (bx - ax) * t1;
    const y1 = ay + (by - ay) * t1;
    pen.poly([x0, y0, x1, y1, (x0 + x1) / 2, (y0 + y1) / 2 + size * dir]);
  }
  pen.body([0.96, 0.93, 0.84, 1], { lit: 0.3, lwk: 0.4 });
}

/** Three curved claws at a paw tip pointing (dx, dy). */
export function claws(pen: Pen, x: number, y: number, dx: number, dy: number, size: number, color: Rgba): void {
  pen.begin();
  for (const k of [-1, 0, 1]) {
    const bx = x + k * size * 0.45;
    pen.line([bx, y, bx + dx * size * 0.6, y + dy * size * 0.6 + size * 0.2, bx + dx * size, y + size * 0.55], true);
  }
  pen.ink(color, Math.max(0.35, size * 0.22));
}

/** A horn from base to tip with growth rings; `curl` bends it sideways. */
export function horn(pen: Pen, a: Pt, b: Pt, r: number, color: Rgba, curl = 0, rings = 3): void {
  const mx = (a.x + b.x) / 2 + curl;
  const my = (a.y + b.y) / 2 - Math.abs(curl) * 0.3;
  pen.begin().tube(a.x, a.y, r, mx, my, r * 0.62).tube(mx, my, r * 0.62, b.x, b.y, r * 0.12);
  pen.body(color, { lit: 0.8, lwk: 0.7 });
  pen.begin();
  for (let i = 1; i <= rings; i++) {
    const t = i / (rings + 1);
    const x = t < 0.5 ? a.x + (mx - a.x) * t * 2 : mx + (b.x - mx) * (t * 2 - 1);
    const y = t < 0.5 ? a.y + (my - a.y) * t * 2 : my + (b.y - my) * (t * 2 - 1);
    const rr = r * (1 - t * 0.8);
    pen.line([x - rr, y - rr * 0.2, x + rr, y + rr * 0.2]);
  }
  pen.ink(shade(color, 0.6), Math.max(0.3, r * 0.18));
}

/** Soft oval ground shadow at the feet. */
export function shadow(pen: Pen, rx: number, ry: number, a = 0.32): void {
  const c = pen.ctx;
  const px = pen.X(0, rx);
  const py = pen.Y(0, ry);
  const g = c.createRadialGradient(px, py, 0, px, py, rx * pen.u);
  g.addColorStop(0, `rgba(20,14,18,${a})`);
  g.addColorStop(0.7, `rgba(20,14,18,${a * 0.6})`);
  g.addColorStop(1, 'rgba(20,14,18,0)');
  c.fillStyle = g;
  c.beginPath();
  c.ellipse(px, py, rx * pen.u, ry * pen.u, 0, 0, TAU);
  c.fill();
}

/** Boss aura behind the body and a rune ring on the ground. */
export function aura(sc: Sc, top: number): void {
  const { pen, pal, mo } = sc;
  const pulse = 0.85 + 0.15 * Math.sin(mo.t);
  const glowC = mix(pal.accent, [1, 0.85, 0.45, 1], 0.35);
  const ry = Math.min(52, -top / 2 + 4);
  pen.glow(0, -ry + 2, Math.min(78, ry * 1.4) * pulse, ry * pulse, alpha(glowC, 0.32));
  pen.begin().ellipse(0, 0, 56, 14).ellipse(0, 0, 47, 11.5);
  pen.ink(alpha(glowC, 0.55), 1.1);
  pen.begin();
  for (let i = 0; i < 12; i++) {
    const a = (i / 12) * TAU + mo.t * 0.25;
    pen.line([Math.cos(a) * 49, Math.sin(a) * 12, Math.cos(a) * 54, Math.sin(a) * 13.5]);
  }
  pen.ink(alpha(glowC, 0.7), 1.4);
}

/** A small golden crown with jewels at (x, y) (bottom centre), size r. */
export function crown(pen: Pen, x: number, y: number, r: number, jewel: Rgba): void {
  const w = r * 1.1;
  const h = r * 0.9;
  pen.begin().poly([x - w, y, x - w * 1.1, y - h, x - w * 0.5, y - h * 0.45, x, y - h * 1.25, x + w * 0.5, y - h * 0.45, x + w * 1.1, y - h, x + w, y]);
  pen.body([0.95, 0.76, 0.3, 1], { lit: 1, lwk: 0.7, line: [0.4, 0.25, 0.08, 1] });
  pen.begin().circle(x, y - h * 0.3, r * 0.2).circle(x - w * 0.62, y - h * 0.22, r * 0.13).circle(x + w * 0.62, y - h * 0.22, r * 0.13);
  pen.paint(jewel);
  pen.begin().circle(x - r * 0.06, y - h * 0.36, r * 0.07).paint(WHITE);
}

/** Thin dark membrane veins from a root to several tips. */
export function veins(pen: Pen, root: Pt, tips: readonly Pt[], color: Rgba, w: number): void {
  pen.begin();
  for (const t of tips) pen.line([root.x, root.y, (root.x + t.x) / 2, (root.y + t.y) / 2 - 1, t.x, t.y], true);
  pen.ink(color, w);
}
