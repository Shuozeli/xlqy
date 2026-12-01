// Per-draw state shared by the species painters: pose motion curves, the
// rig/pen/layers and the palette.

import { Rig, smooth, TAU, type Layers, type Pen } from './kit';
import type { Pal, Species } from './species';

export type MonsterPose = 'idle' | 'walk' | 'attack' | 'hurt' | 'dead';

export interface Mo {
  pose: MonsterPose;
  ph: number;
  /** phase in radians. */
  t: number;
  /** 1 while walking (legs swing), else 0. */
  gait: number;
  /** Breathing / step bob, local units. */
  bob: number;
  /** Attack curve: −0.6 wind-up … 1 full strike … 0 recovered. */
  strike: number;
  /** Hurt recoil 0..1..0. */
  recoil: number;
  dead: boolean;
}

export interface Sc {
  pen: Pen;
  rig: Rig;
  L: Layers;
  pal: Pal;
  mo: Mo;
  /** Detail level ~0.5 (tiny) … 3 (large boss). */
  det: number;
  boss: boolean;
  name: string;
  species: Species;
  seed: number;
  /** Where boss ornaments go (head top, local units), set by the painter. */
  crown?: { x: number; y: number; r: number; d: number };
}

export function motionOf(pose: MonsterPose, phase: number): Mo {
  const ph = ((phase % 1) + 1) % 1;
  const t = ph * TAU;
  let strike = 0;
  if (pose === 'attack') {
    if (ph < 0.35) strike = -0.6 * smooth(ph / 0.35);
    else if (ph < 0.6) strike = -0.6 + 1.6 * smooth((ph - 0.35) / 0.25);
    else strike = 1 - smooth((ph - 0.6) / 0.4);
  }
  return {
    pose,
    ph,
    t,
    gait: pose === 'walk' ? 1 : 0,
    bob: pose === 'walk' ? Math.abs(Math.sin(t)) * 2 : pose === 'idle' ? Math.sin(t) * 1.2 : 0,
    strike,
    recoil: pose === 'hurt' ? Math.sin(ph * Math.PI) : 0,
    dead: pose === 'dead',
  };
}

/** Leg swing for a leg with phase offset `off`: [forward swing −1..1, lift 0..1]. */
export function swing(mo: Mo, off: number): [number, number] {
  if (!mo.gait) return [0, 0];
  const a = mo.t + off;
  return [Math.sin(a), Math.max(0, Math.cos(a))];
}

/**
 * Lay the rig on its side (quadrupeds, bugs): rolls around the body centre
 * with the legs toward the viewer; pure side views turn a step toward the
 * viewer so the legs splay readably. Replaces `sc.rig` (re-read it after).
 */
export function lieSide(sc: Sc, centreH: number, restH: number): void {
  const d = sc.rig.dir;
  const r = d === 2 || d === 6 ? new Rig(d === 2 ? 1 : 7) : sc.rig;
  sc.rig = r;
  r.pivot = centreH;
  r.roll = r.vx < -0.01 ? -1.4 : 1.4;
  r.dh = restH - centreH;
}

/**
 * Flatten a low body onto the ground (crabs, turtles, beetles, spiders);
 * `long` bodies (snakes, lizards) are turned side-on so they read low.
 */
export function lieFlat(sc: Sc, k = 0.45, long = false): void {
  if (long) sc.rig = new Rig(sc.rig.vx < -0.01 ? 2 : 6);
  sc.rig.sh = k;
}

/** Lay the rig on its back (bipeds): pitches backward around the hips (replaces `sc.rig`). */
export function lieBack(sc: Sc, hipH: number, restH: number): void {
  const d = sc.rig.dir;
  const r = d === 0 || d === 4 ? new Rig(d === 0 ? 1 : 5) : sc.rig;
  sc.rig = r;
  r.pivot = hipH;
  r.pitch = 1.45;
  r.dh = restH - hipH;
  r.df = 12;
}

/** Standard whole-body reactions: lunge on attack, lean back on hurt. */
export function react(sc: Sc, lunge = 8, lean = 0.2): void {
  const { rig, mo } = sc;
  if (mo.dead) return;
  rig.df += Math.max(mo.strike, -0.4) * lunge - mo.recoil * 6;
  rig.pitch += mo.recoil * lean;
  rig.dh += mo.bob;
}
