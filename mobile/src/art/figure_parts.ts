// Hands, weapons, heads and the lying (dead) figure; port of `figure/parts.rs`.

import { shade, type Rgba } from './color';
import type { Look, Pose, Vec, Weapon } from './figure';
import { capsule, circle, ellipse, type Ctx2D } from './paint';

const PI = Math.PI;
const TAU = PI * 2;
const clamp01 = (v: number): number => (v < 0 ? 0 : v > 1 ? 1 : v);

/** Where a hand is for this pose (`side` +1 = the figure's right hand). */
export function hand(pose: Pose, side: number, phase: number, sx: number, sy: number, v: Vec, u: number, stride: number): Vec {
  if (pose === 'attack' && side > 0) {
    // Raise behind the head, then cut down and forward.
    const a = -0.9 * PI + clamp01(phase) * 1.3 * PI;
    const reach = 21 * u;
    return [sx + v[0] * Math.cos(a) * reach + 2 * u * v[1], sy + Math.sin(a) * reach * 0.9 + v[1] * Math.cos(a) * reach * 0.3];
  }
  if (pose === 'cast') {
    return [sx + v[0] * 12 * u + side * 2 * u, sy - 12 * u - Math.abs(Math.sin(phase * TAU)) * 3 * u];
  }
  if (pose === 'sit') return [sx + v[0] * 7 * u - side * 2 * u, sy + 17 * u];
  const swing = -stride * side * 0.8;
  return [sx + v[0] * swing, sy + 21 * u + v[1] * swing * 0.3];
}

const STEEL: Rgba = [0.82, 0.85, 0.9, 1];
const WOOD: Rgba = [0.45, 0.3, 0.17, 1];
const GOLD: Rgba = [0.92, 0.75, 0.3, 1];
const TRAIL: Rgba = [1, 1, 1, 0.12];
const ORB: Rgba = [0.55, 0.8, 1, 0.9];
const SPARK: Rgba = [1, 1, 1, 0.9];
const EYE: Rgba = [0.12, 0.08, 0.08, 1];

export function weapon(c: Ctx2D, kind: Weapon, ax: number, ay: number, pose: Pose, phase: number, v: Vec, u: number): void {
  if (kind === 'none') return;
  // Blade direction: hanging forward-down at rest, swept during attacks.
  let dx: number;
  let dy: number;
  if (pose === 'attack') {
    const a = -0.75 * PI + clamp01(phase) * 1.2 * PI;
    dx = v[0] * Math.cos(a) + 0.3 * v[1];
    dy = Math.sin(a);
  } else {
    dx = v[0] * 0.45;
    dy = 0.9;
  }
  const n = Math.max(Math.hypot(dx, dy), 1e-3);
  dx /= n;
  dy /= n;
  if (kind === 'staff') {
    const tx = ax - dx * 16 * u + v[0] * 2 * u;
    const ty = ay - 30 * u;
    capsule(c, ax + dx * 10 * u, ay + 18 * u, tx, ty, 1.5 * u, WOOD);
    circle(c, tx, ty, 3.6 * u, ORB);
    circle(c, tx - u, ty - u, 1.5 * u, SPARK);
    return;
  }
  const blade = kind === 'blade';
  const len = (blade ? 30 : 34) * u;
  const w = (blade ? 2.2 : 1.2) * u;
  const tipX = ax + dx * len;
  const tipY = ay + dy * len;
  capsule(c, ax + dx * 3 * u, ay + dy * 3 * u, tipX, tipY, w, STEEL);
  capsule(c, ax - dy * 3.5 * u, ay + dx * 3.5 * u, ax + dy * 3.5 * u, ay - dx * 3.5 * u, u, GOLD);
  // Motion trail behind the swing.
  if (pose === 'attack' && phase > 0.35) capsule(c, ax, ay, tipX, tipY, 5 * u, TRAIL);
}

export function head(c: Ctx2D, neck: Vec, u: number, v: Vec, look: Look): void {
  const cx = neck[0] + v[0] * 0.8 * u;
  const cy = neck[1] - 11 * u;
  const r = 8.5 * u;
  if (look.longHair) {
    capsule(c, cx - v[0] * 3 * u, cy, cx - v[0] * 5 * u, cy + 16 * u, 7 * u, shade(look.hair, 0.85));
  }
  circle(c, cx, cy, r, look.skin);
  if (v[1] < -0.3) {
    // Seen from behind: hair covers the head.
    circle(c, cx, cy - 0.5 * u, r * 1.02, look.hair);
  } else {
    ellipse(c, cx - v[0] * 2.5 * u, cy - 4 * u, r * 1.05, r * 0.62, look.hair);
    const across = Math.abs(v[1]);
    const eye = (side: number): void => circle(c, cx + v[0] * 4 * u + side * 3.2 * u * across, cy + u, 1.1 * u, EYE);
    if (across > 0.3) {
      eye(-1);
      eye(1);
    } else {
      eye(0);
    }
  }
  circle(c, cx - v[0] * 2 * u, cy - r * 0.95, 2.8 * u, shade(look.hair, 0.9));
}

/** A fallen figure, lying across the ground at the feet point. */
export function lying(c: Ctx2D, fx: number, fy: number, u: number, look: Look): void {
  const y = fy - 4 * u;
  capsule(c, fx - 26 * u, y, fx + 4 * u, y, 6.5 * u, look.cloth);
  capsule(c, fx + 4 * u, y, fx + 30 * u, y + 2 * u, 3.4 * u, shade(look.cloth, 0.62));
  capsule(c, fx - 18 * u, y - 5 * u, fx + 2 * u, y - 9 * u, 3 * u, shade(look.cloth, 0.85));
  circle(c, fx - 35 * u, y - u, 8 * u, look.skin);
  circle(c, fx - 37 * u, y - 3 * u, 7.5 * u, look.hair);
}
