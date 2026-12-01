// Monsters, pets and summons: one of five body plans picked by the sheet id,
// coloured by the sheet's table colour, posed per facing and phase; port of
// `creature.rs`. Drawn directly at a feet point with a body height in px.

import { alpha, hsv, mix, rgb8, shade, type Rgb8, type Rgba } from './color';
import { facing, type Vec } from './figure';
import { fnvMod, Rng } from './noise';
import { capsule, circle, ellipse, polygon, type Ctx2D } from './paint';

export type Plan = 'beast' | 'blob' | 'brute' | 'flyer' | 'serpent';

const PLANS: readonly Plan[] = ['beast', 'blob', 'brute', 'flyer', 'serpent'];

/** The body plan for a sheet id: `fnv1a(id) % 5`, as in Rust. */
export function planOf(id: string): Plan {
  return PLANS[fnvMod(id, 5)];
}

interface Body {
  fx: number;
  fy: number;
  h: number;
  v: Vec;
  t: number;
  skin: Rgba;
  accent: Rgba;
}

const SHADOW: Rgba = [0, 0, 0, 0.3];
const PUPIL: Rgba = [0.05, 0.02, 0.02, 1];
const WHITE: Rgba = [1, 1, 1, 1];
const TUSK: Rgba = [0.92, 0.9, 0.8, 1];

/**
 * Draw creature `id` at (feetX, feetY), `height` px tall, facing `dir`, at
 * cycle `phase` 0..1; `color` is the sheet's table colour when known.
 */
export function drawCreature(
  c: Ctx2D,
  feetX: number,
  feetY: number,
  height: number,
  dir: number,
  phase: number,
  id: string,
  color?: Rgb8 | null,
): void {
  const rng = Rng.ofText(id);
  const skin = color ? shade(rgb8(color), 1.1) : hsv(rng.next(), 0.5, 0.6);
  const accent = hsv(rng.next(), 0.7, 0.9);
  const h = Math.max(height, 16);
  const b: Body = { fx: feetX, fy: feetY, h, v: facing(dir), t: phase * Math.PI * 2, skin, accent };
  const plan = planOf(id);
  if (plan !== 'flyer') ellipse(c, feetX, feetY, h * 0.42, h * 0.12, SHADOW);
  if (plan === 'beast') beast(c, b);
  else if (plan === 'blob') blob(c, b);
  else if (plan === 'brute') brute(c, b);
  else if (plan === 'flyer') flyer(c, b);
  else serpent(c, b);
}

function eyes(c: Ctx2D, x: number, y: number, v: Vec, r: number, color: Rgba): void {
  if (v[1] < -0.3) return;
  const across = Math.max(Math.abs(v[1]), 0.15);
  for (const side of [-1, 1]) {
    const ex = x + v[0] * r * 1.2 + side * r * 1.4 * across;
    circle(c, ex, y, r, color);
    circle(c, ex + v[0] * r * 0.3, y, r * 0.45, PUPIL);
  }
}

function beast(c: Ctx2D, b: Body): void {
  const { h, v } = b;
  const ax = v[0] * h * 0.45;
  const ay = v[1] * h * 0.15;
  const cx = b.fx;
  const cy = b.fy - h * 0.45;
  const leg = shade(b.skin, 0.7);
  for (let k = 0; k < 4; k++) {
    const front = k < 2 ? 1 : -1;
    const side = k % 2 === 0 ? -1 : 1;
    const swing = Math.sin(b.t + k * 1.7) * h * 0.1;
    const hx = cx + front * ax * 0.8 + side * h * 0.1 * Math.abs(v[1]);
    const hy = cy + h * 0.1;
    capsule(c, hx, hy, hx + v[0] * swing, b.fy - h * 0.02 + side * h * 0.02, h * 0.06, leg);
  }
  capsule(c, cx - ax, cy - ay, cx + ax, cy + ay, h * 0.22, b.skin);
  capsule(c, cx - ax, cy - ay, cx - ax * 1.5, cy - h * 0.25 + Math.sin(b.t) * h * 0.05, h * 0.05, shade(b.skin, 0.8));
  const hx = cx + ax * 1.15;
  const hy = cy - h * 0.2 + ay;
  circle(c, hx, hy, h * 0.2, shade(b.skin, 1.05));
  const ear = shade(b.skin, 0.75);
  polygon(c, [hx - h * 0.15, hy - h * 0.12, hx - h * 0.08, hy - h * 0.36, hx - h * 0.01, hy - h * 0.15], ear);
  polygon(c, [hx + h * 0.15, hy - h * 0.12, hx + h * 0.08, hy - h * 0.36, hx + h * 0.01, hy - h * 0.15], ear);
  eyes(c, hx, hy - h * 0.02, v, h * 0.04, b.accent);
}

function blob(c: Ctx2D, b: Body): void {
  const h = b.h * 0.8;
  const squash = Math.sin(b.t) * 0.08;
  const rx = h * 0.5 * (1 + squash);
  const ry = h * 0.42 * (1 - squash);
  const cx = b.fx;
  const cy = b.fy - ry;
  ellipse(c, cx, cy, rx, ry, shade(b.skin, 0.8));
  ellipse(c, cx - rx * 0.1, cy - ry * 0.12, rx * 0.85, ry * 0.8, alpha(b.skin, 0.95));
  ellipse(c, cx - rx * 0.4, cy - ry * 0.45, rx * 0.22, ry * 0.15, [1, 1, 1, 0.55]);
  eyes(c, cx, cy - ry * 0.1, b.v, h * 0.07, WHITE);
}

function brute(c: Ctx2D, b: Body): void {
  const h = b.h * 1.15;
  const v = b.v;
  const stride = Math.sin(b.t) * h * 0.1;
  const hipY = b.fy - h * 0.42;
  const neckY = b.fy - h * 0.8;
  const r0 = -v[1];
  const r1 = v[0];
  const limbs: [number, number, number, number, number, number][] = [];
  for (const side of [-1, 1]) {
    const depth = side * r1;
    const hx = b.fx + side * r0 * h * 0.1;
    limbs.push([depth, hx, hipY, hx + v[0] * stride * side, b.fy, h * 0.08]);
    const sx = b.fx + side * r0 * h * 0.2 + side * h * 0.08 * Math.abs(v[1]);
    const sy = neckY + h * 0.06;
    limbs.push([depth, sx, sy, sx - v[0] * stride * side + side * h * 0.06, sy + h * 0.4, h * 0.075]);
  }
  limbs.sort((p, q) => p[0] - q[0]);
  const limb = shade(b.skin, 0.78);
  const fist = shade(b.skin, 0.6);
  limbs.forEach(([, x0, y0, x1, y1, w], k) => {
    if (k === 2) ellipse(c, b.fx, (hipY + neckY) * 0.5, h * 0.26, h * 0.3, b.skin);
    capsule(c, x0, y0, x1, y1, w, limb);
    circle(c, x1, y1, w * 1.1, fist);
  });
  const hx = b.fx + v[0] * h * 0.04;
  const hy = neckY - h * 0.1;
  circle(c, hx, hy, h * 0.13, shade(b.skin, 1.05));
  for (const side of [-1, 1]) {
    capsule(c, hx + side * h * 0.08, hy - h * 0.08, hx + side * h * 0.18, hy - h * 0.24, h * 0.025, TUSK);
  }
  eyes(c, hx, hy, v, h * 0.03, b.accent);
}

function flyer(c: Ctx2D, b: Body): void {
  const h = b.h;
  const hover = Math.sin(b.t) * h * 0.06;
  const cx = b.fx;
  const cy = b.fy - h * 0.75 + hover;
  ellipse(c, b.fx, b.fy, h * 0.25, h * 0.07, [0, 0, 0, 0.22]);
  const flap = Math.sin(b.t * 2);
  const wing = alpha(mix(b.accent, b.skin, 0.6), 0.9);
  for (const side of [-1, 1]) {
    polygon(c, [cx + side * h * 0.08, cy, cx + side * h * 0.6, cy - h * 0.25 * flap, cx + side * h * 0.35, cy + h * 0.18], wing);
  }
  ellipse(c, cx, cy, h * 0.14, h * 0.2, b.skin);
  circle(c, cx + b.v[0] * h * 0.05, cy - h * 0.2, h * 0.11, shade(b.skin, 1.1));
  eyes(c, cx, cy - h * 0.2, b.v, h * 0.03, b.accent);
}

const SEGMENTS = 7;

function serpent(c: Ctx2D, b: Body): void {
  const { h, v } = b;
  const xs: number[] = [];
  const ys: number[] = [];
  for (let k = 0; k < SEGMENTS; k++) {
    const s = k / (SEGMENTS - 1);
    const wiggle = Math.sin(b.t + s * 5) * h * 0.12;
    const along = (s - 0.5) * h * 1.1;
    xs.push(b.fx - v[0] * along + v[1] * wiggle);
    ys.push(b.fy - h * 0.12 - v[1] * along * 0.3 + v[0] * wiggle * 0.3);
  }
  const even = shade(b.skin, 0.85);
  const odd = shade(b.skin, 0.9);
  for (let k = 0; k + 1 < SEGMENTS; k++) {
    capsule(c, xs[k], ys[k], xs[k + 1], ys[k + 1], h * (0.06 + (0.07 * k) / SEGMENTS), k % 2 === 0 ? even : odd);
  }
  const tx = xs[SEGMENTS - 1];
  const ty = ys[SEGMENTS - 1];
  const hy = ty - h * 0.35;
  capsule(c, tx, ty, tx, hy, h * 0.11, b.skin);
  ellipse(c, tx + v[0] * h * 0.06, hy, h * 0.15, h * 0.12, shade(b.skin, 1.08));
  eyes(c, tx, hy - h * 0.02, v, h * 0.035, b.accent);
}
