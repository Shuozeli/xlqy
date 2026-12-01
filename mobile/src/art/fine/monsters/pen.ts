// Canvas pen for the monster painters: local units (1/100 of the drawn
// height) to pixels, clamped to the drawing limits; outlined, gradient-lit
// body groups; strokes, glows and clipping.

import { css, mix, shade, type Rgba } from '../../color';

export const TAU = Math.PI * 2;
export type Ctx = CanvasRenderingContext2D;

/** A projected point: local screen units (x right, y down) and depth (larger = nearer). */
export interface Pt {
  x: number;
  y: number;
  d: number;
}

/** Local drawing limits (units of 1/100 of the drawn height, boss scale included). */
export const LIM = { x: 110, top: -103, bot: 11 };

export const clamp = (v: number, lo: number, hi: number): number => (v < lo ? lo : v > hi ? hi : v);
export const lerp = (a: number, b: number, t: number): number => a + (b - a) * t;
export const smooth = (t: number): number => clamp(t, 0, 1) ** 2 * (3 - 2 * clamp(t, 0, 1));

/** Canvas pen in local units; tracks the path's pixel box for gradients. */
export class Pen {
  readonly lw: number;
  private bx0 = Infinity;
  private by0 = Infinity;
  private bx1 = -Infinity;
  private by1 = -Infinity;

  readonly u: number;
  private readonly lx: number;
  private readonly lt: number;
  private readonly lb: number;

  /** `u` px per local unit; `k` enlarges a small species (limits stay put in pixels). */
  constructor(readonly ctx: Ctx, readonly ox: number, readonly oy: number, u: number, k = 1) {
    this.u = u * k;
    this.lx = LIM.x / k;
    this.lt = LIM.top / k;
    this.lb = LIM.bot / k;
    this.lw = clamp(u * 1.25, 0.6, 3.2);
  }

  private grow(x: number, y: number, r: number): void {
    if (x - r < this.bx0) this.bx0 = x - r;
    if (y - r < this.by0) this.by0 = y - r;
    if (x + r > this.bx1) this.bx1 = x + r;
    if (y + r > this.by1) this.by1 = y + r;
  }
  /** Pixel x/y of a local point, clamped (with room for radius `r`, local units). */
  X(x: number, r = 0): number {
    const m = this.lx - r;
    return this.ox + (m > 0 ? clamp(x, -m, m) : 0) * this.u;
  }
  Y(y: number, r = 0): number {
    const lo = this.lt + r;
    const hi = this.lb - r;
    return this.oy + (hi > lo ? clamp(y, lo, hi) : (lo + hi) / 2) * this.u;
  }

  begin(): this {
    this.ctx.beginPath();
    this.bx0 = this.by0 = Infinity;
    this.bx1 = this.by1 = -Infinity;
    return this;
  }
  circle(x: number, y: number, r: number): this {
    return this.ellipse(x, y, r, r, 0);
  }
  ellipse(x: number, y: number, rx: number, ry: number, rot = 0): this {
    const a = Math.max(rx, 0.05);
    const b = Math.max(ry, 0.05);
    const c = Math.cos(rot);
    const s = Math.sin(rot);
    const hx = Math.hypot(a * c, b * s);
    const hy = Math.hypot(a * s, b * c);
    const px = this.X(x, hx);
    const py = this.Y(y, hy);
    this.ctx.moveTo(px + a * this.u * c, py + a * this.u * s);
    this.ctx.ellipse(px, py, a * this.u, b * this.u, rot, 0, TAU);
    this.grow(px, py, 0);
    this.grow(px - hx * this.u, py - hy * this.u, 0);
    this.grow(px + hx * this.u, py + hy * this.u, 0);
    return this;
  }
  /** A tapered capsule from (x0, y0) radius r0 to (x1, y1) radius r1. */
  tube(x0: number, y0: number, r0: number, x1: number, y1: number, r1: number): this {
    const ax = this.X(x0, r0);
    const ay = this.Y(y0, r0);
    const bx = this.X(x1, r1);
    const by = this.Y(y1, r1);
    const ra = Math.max(r0, 0.05) * this.u;
    const rb = Math.max(r1, 0.05) * this.u;
    const dx = bx - ax;
    const dy = by - ay;
    const d = Math.hypot(dx, dy);
    if (d <= Math.abs(ra - rb) + 1e-3) {
      const big = ra >= rb;
      const cx = big ? ax : bx;
      const cy = big ? ay : by;
      const r = Math.max(ra, rb);
      this.ctx.moveTo(cx + r, cy);
      this.ctx.arc(cx, cy, r, 0, TAU);
      this.grow(cx, cy, r);
      return this;
    }
    const th = Math.atan2(dy, dx);
    const ph = Math.acos(clamp((ra - rb) / d, -1, 1));
    this.ctx.moveTo(ax + ra * Math.cos(th + ph), ay + ra * Math.sin(th + ph));
    this.ctx.arc(ax, ay, ra, th + ph, th + TAU - ph);
    this.ctx.arc(bx, by, rb, th - ph, th + ph);
    this.ctx.closePath();
    this.grow(ax, ay, ra);
    this.grow(bx, by, rb);
    return this;
  }
  /** A closed polygon (flat x,y pairs); `round` smooths corners through edge midpoints. */
  poly(pts: readonly number[], round = false): this {
    const n = pts.length >> 1;
    if (n < 3) return this;
    let area = 0;
    for (let i = 0; i < n; i++) {
      const j = (i + 1) % n;
      area += pts[i * 2] * pts[j * 2 + 1] - pts[j * 2] * pts[i * 2 + 1];
    }
    const at = (k: number): [number, number] => {
      const i = area >= 0 ? k % n : (n - 1 - (k % n));
      const x = this.X(pts[i * 2]);
      const y = this.Y(pts[i * 2 + 1]);
      this.grow(x, y, 0);
      return [x, y];
    };
    const c = this.ctx;
    if (!round) {
      const p0 = at(0);
      c.moveTo(p0[0], p0[1]);
      for (let k = 1; k < n; k++) {
        const p = at(k);
        c.lineTo(p[0], p[1]);
      }
    } else {
      const ps: [number, number][] = [];
      for (let k = 0; k < n; k++) ps.push(at(k));
      c.moveTo((ps[n - 1][0] + ps[0][0]) / 2, (ps[n - 1][1] + ps[0][1]) / 2);
      for (let k = 0; k < n; k++) {
        const q = ps[(k + 1) % n];
        c.quadraticCurveTo(ps[k][0], ps[k][1], (ps[k][0] + q[0]) / 2, (ps[k][1] + q[1]) / 2);
      }
    }
    c.closePath();
    return this;
  }
  /** An open stroke path (flat x,y pairs); `curve` passes through via quadratic midpoints. */
  line(pts: readonly number[], curve = false): this {
    const n = pts.length >> 1;
    if (n < 2) return this;
    const c = this.ctx;
    const x = (i: number) => this.X(pts[i * 2]);
    const y = (i: number) => this.Y(pts[i * 2 + 1]);
    c.moveTo(x(0), y(0));
    this.grow(x(0), y(0), 0);
    if (!curve || n < 3) {
      for (let i = 1; i < n; i++) {
        c.lineTo(x(i), y(i));
        this.grow(x(i), y(i), 0);
      }
      return this;
    }
    for (let i = 1; i < n - 1; i++) {
      c.quadraticCurveTo(x(i), y(i), (x(i) + x(i + 1)) / 2, (y(i) + y(i + 1)) / 2);
      this.grow(x(i), y(i), 0);
    }
    c.lineTo(x(n - 1), y(n - 1));
    this.grow(x(n - 1), y(n - 1), 0);
    return this;
  }

  /** Outline (thin, darker) then fill with an upper-left lit gradient. */
  body(fill: Rgba, o: { line?: Rgba; lit?: number; flat?: boolean; lwk?: number } = {}): void {
    const c = this.ctx;
    c.lineJoin = 'round';
    c.lineWidth = this.lw * 2 * (o.lwk ?? 1);
    c.strokeStyle = css(o.line ?? outlineOf(fill));
    c.stroke();
    c.fillStyle = o.flat ? css(fill) : this.lit(fill, o.lit ?? 1);
    c.fill();
  }
  /** Clip to the current path while `f` draws (coat patterns inside a body). */
  inside(f: () => void): void {
    this.ctx.save();
    this.ctx.clip();
    f();
    this.ctx.restore();
  }
  /** Fill only (flat colour or lit gradient). */
  paint(fill: Rgba, lit = 0): void {
    this.ctx.fillStyle = lit ? this.lit(fill, lit) : css(fill);
    this.ctx.fill();
  }
  /** Stroke only. */
  ink(color: Rgba, widthLocal: number): void {
    const c = this.ctx;
    c.lineCap = 'round';
    c.lineJoin = 'round';
    c.lineWidth = Math.max(0.5, widthLocal * this.u);
    c.strokeStyle = css(color);
    c.stroke();
  }
  /** Radial gradient over the current path box, light from the upper left. */
  lit(fill: Rgba, k: number): CanvasGradient | string {
    if (!(this.bx1 > this.bx0)) return css(fill);
    const w = this.bx1 - this.bx0;
    const h = this.by1 - this.by0;
    const gx = this.bx0 + w * 0.33;
    const gy = this.by0 + h * 0.24;
    const g = this.ctx.createRadialGradient(gx, gy, 0, gx, gy, Math.max(w, h, 1) * 0.95);
    g.addColorStop(0, css(shade(fill, 1 + 0.3 * k)));
    g.addColorStop(0.45, css(fill));
    g.addColorStop(1, css(shade(fill, 1 - 0.36 * k)));
    return g;
  }
  /** A soft radial glow (aura, eye glow), centre colour fading out. */
  glow(x: number, y: number, rx: number, ry: number, color: Rgba): void {
    const a = Math.max(rx, 0.05);
    const b = Math.max(ry, 0.05);
    const px = this.X(x, a);
    const py = this.Y(y, b);
    const c = this.ctx;
    c.save();
    c.translate(px, py);
    c.scale(1, b / a);
    const g = c.createRadialGradient(0, 0, 0, 0, 0, a * this.u);
    g.addColorStop(0, css(color));
    g.addColorStop(1, css([color[0], color[1], color[2], 0]));
    c.fillStyle = g;
    c.beginPath();
    c.arc(0, 0, a * this.u, 0, TAU);
    c.fill();
    c.restore();
  }
}

/** The darker outline colour of a fill. */
export function outlineOf(fill: Rgba): Rgba {
  const d = mix(shade(fill, 0.3), [0.1, 0.06, 0.1, 1], 0.35);
  return [d[0], d[1], d[2], fill[3]];
}
