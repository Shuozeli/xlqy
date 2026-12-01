// A procedural humanoid in the source's eight facings (0 = toward the
// viewer, 2 = left, 4 = away, 6 = right) and its main poses; port of
// `figure/mod.rs`. Drawn directly at a feet point; `look.height` is the
// feet-to-crown height in pixels.
//
// Limbs are capsules placed from the facing vector `v` and the figure's
// right-hand vector `R = (-v.y, v.x)`; limbs nearer the viewer are drawn
// last, so a turning figure stays readable from every direction.

import { alpha, shade, type Rgba } from './color';
import { hand, head, lying, weapon } from './figure_parts';
import { capsule, circle, ellipse, polygon, type Ctx2D } from './paint';

export type Pose = 'idle' | 'walk' | 'attack' | 'cast' | 'sit' | 'dead' | 'jump';
export type Weapon = 'none' | 'sword' | 'blade' | 'staff';

export interface Look {
  skin: Rgba;
  hair: Rgba;
  cloth: Rgba;
  trim: Rgba;
  robe: boolean;
  longHair: boolean;
  weapon: Weapon;
  /** Feet-to-crown height in pixels. */
  height: number;
  /** A ground shadow under the feet (off for a rider). */
  shadow: boolean;
}

export type Vec = readonly [number, number];

const D = Math.SQRT1_2;
const FACINGS: readonly Vec[] = [[0, 1], [-D, D], [-1, 0], [-D, -D], [0, -1], [D, -D], [1, 0], [D, D]];

/** Unit facing vector for a source direction 0..7. */
export function facing(dir: number): Vec {
  return FACINGS[(((dir | 0) % 8) + 8) % 8];
}

const has = (name: string, keys: readonly string[]): boolean => keys.some((k) => name.includes(k));

/** The pose a source action name shows. */
export function poseOf(action: string | undefined | null): Pose {
  if (!action) return 'idle';
  if (has(action, ['死'])) return 'dead';
  if (has(action, ['坐'])) return 'sit';
  if (has(action, ['跳'])) return 'jump';
  if (has(action, ['法', '施', '咒', '术'])) return 'cast';
  if (has(action, ['攻', '击', '砍', '刺', '劈', '斩'])) return 'attack';
  if (has(action, ['跑', '走', '行', '移'])) return 'walk';
  return 'idle';
}

/** Frames in a pose's source clip. */
export function framesOf(pose: Pose): number {
  if (pose === 'walk' || pose === 'jump') return 8;
  if (pose === 'attack' || pose === 'cast') return 6;
  return 4;
}

/** Cycle position 0..1 for frame `frame` of a `count`-frame clip. */
export function phaseOf(frame: number, count: number): number {
  const n = Math.max(1, count | 0);
  return ((frame | 0) % n) / n;
}

interface Limb {
  depth: number;
  fx: number;
  fy: number;
  tx: number;
  ty: number;
  width: number;
  color: Rgba;
  endR: number;
  endColor: Rgba;
  weaponHand: boolean;
}

const SHADOW: Rgba = [0, 0, 0, 0.3];
const BOOT: Rgba = [0.16, 0.12, 0.1, 1];
const TAU = Math.PI * 2;

function paintLimb(c: Ctx2D, l: Limb): void {
  capsule(c, l.fx, l.fy, l.tx, l.ty, l.width, l.color);
  circle(c, l.tx, l.ty, l.endR, l.endColor);
}

/** Draw `look` standing at (feetX, feetY) in `pose`; `phase` 0..1 runs the cycle. */
export function drawFigure(c: Ctx2D, feetX: number, feetY: number, dir: number, pose: Pose, phase: number, look: Look): void {
  const u = look.height / 88;
  const v = facing(dir);
  const r0 = -v[1];
  const r1 = v[0];
  if (look.shadow) ellipse(c, feetX, feetY, 15 * u, 5 * u, SHADOW);
  if (pose === 'dead') {
    lying(c, feetX, feetY, u, look);
    return;
  }
  const wave = Math.sin(phase * TAU);
  let lift = wave * 0.7 * u;
  let stride = 0;
  const sit = pose === 'sit';
  if (pose === 'walk') {
    lift = Math.abs(Math.sin(phase * TAU * 2)) * 2.5 * u;
    stride = 13 * u * wave;
  } else if (pose === 'jump') {
    lift = Math.sin(phase * Math.PI) * 22 * u;
  } else if (sit) {
    lift = -26 * u;
  }
  const ground = feetY;
  const hipX = feetX;
  const hipY = ground - 40 * u - lift;
  const neck: Vec = [feetX, ground - 66 * u - lift];
  const pants = shade(look.cloth, 0.62);
  const sleeve = shade(look.cloth, 0.85);
  const limbs: Limb[] = [];
  for (const side of [-1, 1]) {
    const depth = side * r1;
    const hx = hipX + side * r0 * 4.5 * u;
    const hy = hipY + side * r1 * 1.5 * u;
    let fx: number;
    let fy: number;
    if (sit) {
      fx = hx + side * r0 * 11 * u + v[0] * 6 * u;
      fy = ground - 2 * u;
    } else {
      const swing = stride * side;
      const tuck = pose === 'jump' ? 9 * u : 0;
      fx = hx + v[0] * swing;
      fy = ground - lift + v[1] * swing * 0.35 + side * r1 * 1.5 * u - tuck;
    }
    limbs.push({ depth, fx: hx, fy: hy, tx: fx, ty: fy, width: 3.4 * u, color: pants, endR: 3.2 * u, endColor: BOOT, weaponHand: false });
    const sx = neck[0] + side * r0 * (5 + 3 * Math.abs(v[1])) * u;
    const sy = neck[1] + 3 * u + side * r1 * 1.5 * u;
    const [ax, ay] = hand(pose, side, phase, sx, sy, v, u, stride);
    limbs.push({ depth: depth + 0.01, fx: sx, fy: sy, tx: ax, ty: ay, width: 3 * u, color: sleeve, endR: 2.7 * u, endColor: look.skin, weaponHand: side > 0 });
  }
  limbs.sort((a, b) => a.depth - b.depth);
  const away = v[1] < -0.3;
  if (away) head(c, neck, u, v, look);
  paintLimb(c, limbs[0]);
  paintLimb(c, limbs[1]);
  // Torso, robe skirt and belt.
  if (look.robe && !sit) {
    const w0 = 6 * u;
    const w1 = 12 * u + Math.abs(stride) * 0.25;
    const top = hipY - 4 * u;
    const hem = ground - lift - 3 * u;
    polygon(c, [hipX - w0, top, hipX + w0, top, hipX + w1, hem, hipX - w1, hem], shade(look.cloth, 0.92));
  }
  capsule(c, neck[0], neck[1], hipX, hipY - 2 * u, (6 + 1.5 * Math.abs(v[1])) * u, look.cloth);
  capsule(c, hipX - 6 * u, hipY - 4 * u, hipX + 6 * u, hipY - 4 * u, 1.4 * u, look.trim);
  capsule(c, neck[0] - 3 * u, neck[1] + 2 * u, neck[0] + 3 * u, neck[1] + 2 * u, 2 * u, look.trim);
  paintLimb(c, limbs[2]);
  paintLimb(c, limbs[3]);
  const right = limbs.find((l) => l.weaponHand);
  if (right) weapon(c, look.weapon, right.tx, right.ty, pose, phase, v, u);
  if (!away) head(c, neck, u, v, look);
  if (pose === 'cast') {
    const gx = feetX + v[0] * 14 * u;
    const gy = neck[1] - 6 * u;
    const glow = alpha(look.trim, 0.18);
    for (let k = 4; k >= 1; k--) circle(c, gx, gy, k * 3 * u, glow);
  }
}
