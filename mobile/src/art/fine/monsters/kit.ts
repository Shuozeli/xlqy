// Drawing kit for the fine monster painters.
//
// Monsters are modelled in a small 3D "creature space" (f = forward, l = the
// creature's right, h = up; 100 units = the drawn height) and projected by a
// `Rig` for one of the 8 facings onto a 2.5D ground plane (depth squashed by
// K). A `Pen` maps the projected local units to canvas pixels and keeps every
// coordinate inside the monster's drawing limits. Bodies are drawn as groups
// of overlapping primitives: one path, stroked with a doubled outline width
// and then filled with an upper-left lit gradient, so a group reads as one
// clean silhouette with a thin darker outline. Parts are depth-sorted by
// `Layers` so far legs sit behind the body and near legs and heads in front.

import { facing } from '../../figure';
import type { Pt } from './pen';


export * from './pen';

/** Projection of creature space for one facing, plus whole-body pose transforms. */
export class Rig {
  static readonly K = 0.5;
  readonly vx: number;
  readonly vy: number;
  readonly rx: number;
  readonly ry: number;
  /** Lean back (+) / forward (-) around the lateral axis at height `pivot`. */
  pitch = 0;
  /** Roll toward the left side (+) around the forward axis at height `pivot`. */
  roll = 0;
  pivot = 40;
  /** Offsets applied after the rotations. */
  df = 0;
  dl = 0;
  dh = 0;
  /** Vertical squash of the final heights (flattened corpses). */
  sh = 1;

  readonly dir: number;

  constructor(dir: number) {
    this.dir = (((dir | 0) % 8) + 8) % 8;
    const v = facing(dir);
    this.vx = v[0];
    this.vy = v[1];
    this.rx = -v[1];
    this.ry = v[0];
  }

  p(f: number, l: number, h: number): Pt {
    let F = f;
    let L = l;
    let H = h - this.pivot;
    if (this.pitch) {
      const c = Math.cos(this.pitch);
      const s = Math.sin(this.pitch);
      const nf = F * c - H * s;
      H = F * s + H * c;
      F = nf;
    }
    if (this.roll) {
      const c = Math.cos(this.roll);
      const s = Math.sin(this.roll);
      const nl = L * c - H * s;
      H = L * s + H * c;
      L = nl;
    }
    F += this.df;
    L += this.dl;
    H = (H + this.pivot + this.dh) * this.sh;
    const gx = F * this.vx + L * this.rx;
    const gy = F * this.vy + L * this.ry;
    return { x: gx, y: gy * Rig.K - H, d: gy };
  }

  /** How much a surface with creature-space normal (nf, nl, nh) faces the viewer (−1..1). */
  vis(nf: number, nl: number, nh: number): number {
    return (nf * this.vy + nl * this.ry) * 0.86 + nh * 0.5;
  }

  /** Screen direction (unit-ish) of the creature's forward axis. */
  fwd(): [number, number] {
    return [this.vx, this.vy * Rig.K];
  }
}

/** Depth-sorted drawing callbacks (far first). */
export class Layers {
  private items: { d: number; k: number; f: () => void }[] = [];
  add(d: number, f: () => void): void {
    this.items.push({ d, k: this.items.length, f });
  }
  flush(): void {
    this.items.sort((a, b) => a.d - b.d || a.k - b.k);
    for (const it of this.items) it.f();
    this.items = [];
  }
}
