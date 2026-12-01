// Building layout from the silhouette, and the timber-framed facade storey
// (posts, beam, bays with a door and lattice windows) shared by houses,
// inns and temples.

import { beam, door, eaveShadow, lattice, post, sideWall, stairs, wall } from './parts';
import { clampN, lerp, STONE, type Paint, type Rgba } from './style';

export interface Layout {
  /** Roof eave tips. */
  rx0: number;
  rx1: number;
  /** Front facade. */
  fx0: number;
  fx1: number;
  /** Visible side depth. */
  depth: number;
  top: number;
  ground: number;
  height: number;
}

/** Fit a building into the silhouette's extent; `depthK` sets the side face. */
export function layout(p: Paint, depthK = 0.15): Layout {
  const s = p.sil;
  const w = s.x1 - s.x0;
  // Roof line from the mask's highest centre columns, ground from the lowest.
  const top = Math.min(s.top(lerp(s.x0, s.x1, 0.4)), s.top(lerp(s.x0, s.x1, 0.55)), s.y0 + (s.y1 - s.y0) * 0.12);
  const ground = s.y1;
  const height = Math.max(4, ground - top);
  const depth = Math.min(w * depthK, height * 0.4);
  const ov = w * 0.05;
  return { rx0: s.x0 + w * 0.01, rx1: s.x1 - depth - w * 0.01, fx0: s.x0 + ov, fx1: s.x1 - depth - ov * 0.6, depth, top, ground, height };
}

export interface Storey {
  x0: number;
  x1: number;
  y0: number;
  y1: number;
  depth: number;
  wall: Rgba;
  timber: Rgba;
  bays: number;
  /** Bay index holding the door (-1: none). */
  doorBay: number;
  doorColor: Rgba;
  studs: boolean;
  pattern: number;
  glow: number;
  /** Beam band colour (painted 彩画) or undefined. */
  band?: Rgba;
  /** Stairs below the door, of this height (0: none). */
  steps: number;
}

/** One storey: side wall, front wall, posts at bay lines, beam, door, windows. */
export function storey(p: Paint, st: Storey): void {
  const { x0, x1, y0, y1 } = st;
  const h = y1 - y0;
  const w = x1 - x0;
  sideWall(p, x1, y0, y1, st.depth, st.wall);
  wall(p, x0, y0, x1, y1, st.wall);
  const pw = clampN(w * 0.035, 1.5, 12);
  const bh = clampN(h * 0.12, 1.5, 14);
  const bayW = w / st.bays;
  for (let i = 0; i < st.bays; i++) {
    const bx0 = x0 + bayW * i + pw * 0.5;
    const bx1 = x0 + bayW * (i + 1) - pw * 0.5;
    const cy0 = y0 + bh;
    const inner = bx1 - bx0;
    if (i === st.doorBay) {
      const dw = Math.min(inner * 0.62, h * 0.62);
      const dx = (bx0 + bx1) / 2;
      door(p, dx - dw / 2, cy0 + (y1 - cy0) * 0.22, dx + dw / 2, y1, st.doorColor, st.studs);
      if (st.steps > 0) stairs(p, dx - dw * 0.62, dx + dw * 0.62, y1, y1 + st.steps, 3, STONE, 0.04);
      // Small windows beside a door in a wide bay.
      const side = (inner - dw) / 2;
      if (side > h * 0.32) {
        const ww = side * 0.62;
        const wy0 = cy0 + (y1 - cy0) * 0.24;
        const wy1 = cy0 + (y1 - cy0) * 0.62;
        lattice(p, bx0 + side * 0.19, wy0, bx0 + side * 0.19 + ww, wy1, st.timber, st.pattern, st.glow);
        lattice(p, bx1 - side * 0.19 - ww, wy0, bx1 - side * 0.19, wy1, st.timber, st.pattern, st.glow);
      }
    } else {
      const mx = inner * 0.14;
      lattice(p, bx0 + mx, cy0 + (y1 - cy0) * 0.16, bx1 - mx, cy0 + (y1 - cy0) * 0.72, st.timber, st.pattern, st.glow);
      // Low panel (槛墙) below the window.
      wall(p, bx0 + mx * 0.6, cy0 + (y1 - cy0) * 0.76, bx1 - mx * 0.6, y1, st.timber);
    }
  }
  for (let i = 0; i <= st.bays; i++) {
    const x = clampN(x0 + bayW * i, x0 + pw / 2, x1 - pw / 2);
    post(p, x, y0, y1, pw, st.timber);
  }
  beam(p, x0 - pw * 0.3, x1 + pw * 0.3, y0, bh, st.timber, st.band);
  eaveShadow(p, x0, x1 + st.depth, y0, Math.max(2, h * 0.22));
}

/** Pick 1–3 bays for a facade of this aspect. */
export function bayCount(p: Paint, w: number, h: number): number {
  const ratio = w / Math.max(1, h);
  const base = ratio > 2.2 ? 3 : ratio > 1.15 ? 2 : 1;
  return Math.max(1, Math.min(5, base + (p.rng.next() < 0.3 ? 1 : 0)));
}
