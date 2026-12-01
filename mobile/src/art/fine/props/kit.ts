// Shared drawing kit for the prop painters: a box-clamped pen (every path
// stays inside the object's box), colour helpers, gradients, a seeded rng
// and the detail level that scales with box size. Light: upper left.

import type { Rgb8 } from '../../color';
import { Rng } from '../../noise';
import type { FineBox, FineInput } from '../types';

export const TAU = Math.PI * 2;
export type Ctx = CanvasRenderingContext2D;
export type Rgb = readonly [number, number, number];

export const WOOD: Rgb = [140, 98, 60];
export const STONE: Rgb = [150, 146, 136];
export const IRON: Rgb = [70, 66, 64];
export const GOLD: Rgb = [214, 172, 82];
export const LACQUER: Rgb = [168, 42, 36];
export const INK: Rgb = [42, 30, 24];

export function clampN(v: number, lo: number, hi: number): number {
  return v < lo ? lo : v > hi ? hi : v;
}

/** `c` shaded by `k` (< 1 darker, > 1 toward white), as CSS with alpha `a`. */
export function rgba(c: Rgb, k = 1, a = 1): string {
  const f = (v: number) => {
    const s = k <= 1 ? v * k : v + (255 - v) * Math.min(k - 1, 1);
    return Math.round(clampN(s, 0, 255));
  };
  return `rgba(${f(c[0])},${f(c[1])},${f(c[2])},${Math.round(clampN(a, 0, 1) * 1000) / 1000})`;
}

export function mixRgb(a: Rgb, b: Rgb, t: number): Rgb {
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
}

/** A material colour nudged toward the source image's mean colour. */
export function hinted(base: Rgb, hint: Rgb8, t = 0.3): Rgb {
  return mixRgb(base, hint, t);
}

/** Everything a prop painter needs about its box. */
export interface Geo {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  w: number;
  h: number;
  cx: number;
  /** Detail level: 0.4 (tiny) .. 4 (huge). */
  d: number;
  /** Outline width in px. */
  lw: number;
  rng: Rng;
  hint: Rgb8;
  frame: number;
  seed: number;
}

export function geoOf(input: FineInput): Geo {
  const { x0, y0, x1, y1 } = input.box;
  const w = Math.max(1, x1 - x0);
  const h = Math.max(1, y1 - y0);
  const d = clampN(Math.min(w, h) / 60, 0.4, 4);
  return { x0, y0, x1, y1, w, h, cx: (x0 + x1) / 2, d, lw: clampN(Math.min(w, h) / 70, 0.6, 2.4), rng: new Rng(input.seed ^ 0x9e3779b9), hint: input.color, frame: input.frame, seed: input.seed };
}

/** Count of repeated details (staves, rungs …) for detail `d`. */
export function count(base: number, d: number, max = 40): number {
  return Math.max(1, Math.min(max, Math.round(base * Math.sqrt(d))));
}

/** A pen whose coordinates are clamped to the box (inset by `m`). */
export class Pen {
  readonly ctx: Ctx;
  private readonly b: FineBox;
  private readonly m: number;

  constructor(ctx: Ctx, box: FineBox, m = 1) {
    this.ctx = ctx;
    this.b = box;
    this.m = m;
  }

  X(x: number): number {
    return clampN(x, this.b.x0 + this.m, this.b.x1 - this.m);
  }
  Y(y: number): number {
    return clampN(y, this.b.y0 + this.m, this.b.y1 - this.m);
  }
  begin(): this {
    this.ctx.beginPath();
    return this;
  }
  move(x: number, y: number): this {
    this.ctx.moveTo(this.X(x), this.Y(y));
    return this;
  }
  line(x: number, y: number): this {
    this.ctx.lineTo(this.X(x), this.Y(y));
    return this;
  }
  quad(cx: number, cy: number, x: number, y: number): this {
    this.ctx.quadraticCurveTo(this.X(cx), this.Y(cy), this.X(x), this.Y(y));
    return this;
  }
  bez(ax: number, ay: number, bx: number, by: number, x: number, y: number): this {
    this.ctx.bezierCurveTo(this.X(ax), this.Y(ay), this.X(bx), this.Y(by), this.X(x), this.Y(y));
    return this;
  }
  close(): this {
    this.ctx.closePath();
    return this;
  }
  /** Ellipse (radii shrunk to fit the box). */
  ell(x: number, y: number, rx: number, ry: number, a0 = 0, a1 = TAU, ccw = false): this {
    const px = this.X(x);
    const py = this.Y(y);
    const fx = Math.max(0.3, Math.min(rx, px - this.b.x0 - this.m, this.b.x1 - this.m - px));
    const fy = Math.max(0.3, Math.min(ry, py - this.b.y0 - this.m, this.b.y1 - this.m - py));
    if (a1 - a0 >= TAU) this.ctx.moveTo(px + fx, py);
    this.ctx.ellipse(px, py, fx, fy, 0, a0, a1, ccw);
    return this;
  }
  circle(x: number, y: number, r: number): this {
    return this.ell(x, y, r, r);
  }
  rect(x0: number, y0: number, x1: number, y1: number): this {
    return this.move(x0, y0).line(x1, y0).line(x1, y1).line(x0, y1).close();
  }
  poly(pts: readonly number[]): this {
    this.move(pts[0], pts[1]);
    for (let i = 2; i < pts.length; i += 2) this.line(pts[i], pts[i + 1]);
    return this.close();
  }
  fill(style: string | CanvasGradient): this {
    this.ctx.fillStyle = style;
    this.ctx.fill();
    return this;
  }
  stroke(style: string | CanvasGradient, width: number): this {
    this.ctx.strokeStyle = style;
    this.ctx.lineWidth = width;
    this.ctx.stroke();
    return this;
  }
  /** Fill then outline. */
  shape(fill: string | CanvasGradient, line: string, width: number): this {
    return this.fill(fill).stroke(line, width);
  }
  linear(x0: number, y0: number, x1: number, y1: number, stops: ReadonlyArray<readonly [number, string]>): CanvasGradient {
    const g = this.ctx.createLinearGradient(this.X(x0), this.Y(y0), this.X(x1), this.Y(y1));
    for (const [o, c] of stops) g.addColorStop(o, c);
    return g;
  }
  radial(x: number, y: number, r0: number, r1: number, stops: ReadonlyArray<readonly [number, string]>, fx = x, fy = y): CanvasGradient {
    const g = this.ctx.createRadialGradient(this.X(fx), this.Y(fy), Math.max(0, r0), this.X(x), this.Y(y), Math.max(r0 + 0.1, r1));
    for (const [o, c] of stops) g.addColorStop(o, c);
    return g;
  }
}

/** Soft contact shadow on the ground under an object. */
export function shadow(pen: Pen, cx: number, cy: number, rx: number, ry: number, a = 0.32): void {
  const g = pen.radial(cx, cy, 0, rx, [[0, `rgba(20,14,10,${a})`], [1, 'rgba(20,14,10,0)']]);
  pen.begin().ell(cx, cy, rx, ry).fill(g);
}

/** Horizontal lit-cylinder gradient (light from the left) for `c`. */
export function cylinder(pen: Pen, x0: number, x1: number, y: number, c: Rgb): CanvasGradient {
  return pen.linear(x0, y, x1, y, [[0, rgba(c, 0.82)], [0.28, rgba(c, 1.22)], [0.55, rgba(c, 1)], [1, rgba(c, 0.58)]]);
}

/** Vertical gradient: lit top to shaded bottom. */
export function vertical(pen: Pen, y0: number, y1: number, x: number, c: Rgb, top = 1.18, bottom = 0.72): CanvasGradient {
  return pen.linear(x, y0, x, y1, [[0, rgba(c, top)], [1, rgba(c, bottom)]]);
}

/** Wood grain: wavy lines across a rectangle (horizontal grain). */
export function grain(pen: Pen, g: Geo, x0: number, y0: number, x1: number, y1: number, c: Rgb, lines: number): void {
  const step = (y1 - y0) / (lines + 1);
  pen.begin();
  for (let i = 1; i <= lines; i++) {
    const y = y0 + step * i + (g.rng.next() - 0.5) * step * 0.6;
    const wob = step * 0.35 * (g.rng.next() - 0.5);
    pen.move(x0 + (x1 - x0) * 0.05 * g.rng.next(), y).quad((x0 + x1) / 2, y + wob, x1 - (x1 - x0) * 0.05 * g.rng.next(), y - wob * 0.5);
  }
  pen.stroke(rgba(c, 0.62, 0.55), Math.max(0.5, g.lw * 0.5));
}

export function pick<T>(g: Geo, items: readonly T[]): T {
  return items[Math.floor(g.rng.next() * items.length) % items.length];
}
