// Canvas2D shape primitives replacing the Rust SDF canvas: the same shapes
// (circle, ellipse, round-capped capsule, rounded rect, convex polygon,
// ring), filled with the browser's anti-aliasing and source-over blend.

import { css, type Rgba } from './color';

/** The subset of `CanvasRenderingContext2D` the painters use. */
export interface Ctx2D {
  fillStyle: string | CanvasGradient | CanvasPattern;
  strokeStyle: string | CanvasGradient | CanvasPattern;
  lineWidth: number;
  beginPath(): void;
  closePath(): void;
  moveTo(x: number, y: number): void;
  lineTo(x: number, y: number): void;
  arc(x: number, y: number, r: number, a0: number, a1: number, ccw?: boolean): void;
  ellipse(x: number, y: number, rx: number, ry: number, rot: number, a0: number, a1: number, ccw?: boolean): void;
  fill(): void;
  stroke(): void;
}

/** `ImageData` or a test stand-in with the same fields. */
export interface ImageDataLike {
  readonly data: Uint8ClampedArray;
  readonly width: number;
  readonly height: number;
}

/** A context that can write whole pixel blocks (terrain tiles). */
export interface PixelCtx {
  createImageData(w: number, h: number): ImageDataLike;
  putImageData(image: ImageDataLike, x: number, y: number): void;
}

const TAU = Math.PI * 2;
const HALF_PI = Math.PI / 2;

export function clamp(v: number, lo: number, hi: number): number {
  return hi < lo ? lo : v < lo ? lo : v > hi ? hi : v;
}

export function circle(c: Ctx2D, x: number, y: number, r: number, color: Rgba): void {
  if (!(r > 0) || color[3] <= 0) return;
  c.fillStyle = css(color);
  c.beginPath();
  c.arc(x, y, r, 0, TAU);
  c.fill();
}

export function ellipse(c: Ctx2D, x: number, y: number, rx: number, ry: number, color: Rgba): void {
  if (color[3] <= 0) return;
  c.fillStyle = css(color);
  c.beginPath();
  c.ellipse(x, y, Math.max(rx, 0.5), Math.max(ry, 0.5), 0, 0, TAU);
  c.fill();
}

/** A stroke from (ax, ay) to (bx, by) with round caps of radius `r`. */
export function capsule(c: Ctx2D, ax: number, ay: number, bx: number, by: number, r: number, color: Rgba): void {
  if (!(r > 0) || color[3] <= 0) return;
  const a = Math.atan2(by - ay, bx - ax);
  c.fillStyle = css(color);
  c.beginPath();
  c.arc(bx, by, r, a - HALF_PI, a + HALF_PI);
  c.arc(ax, ay, r, a + HALF_PI, a + 3 * HALF_PI);
  c.closePath();
  c.fill();
}

export function roundedRect(c: Ctx2D, x0: number, y0: number, x1: number, y1: number, radius: number, color: Rgba): void {
  if (x1 <= x0 || y1 <= y0 || color[3] <= 0) return;
  const r = Math.max(0, Math.min(radius, (x1 - x0) / 2, (y1 - y0) / 2));
  c.fillStyle = css(color);
  c.beginPath();
  c.moveTo(x0 + r, y0);
  c.lineTo(x1 - r, y0);
  c.arc(x1 - r, y0 + r, r, -HALF_PI, 0);
  c.lineTo(x1, y1 - r);
  c.arc(x1 - r, y1 - r, r, 0, HALF_PI);
  c.lineTo(x0 + r, y1);
  c.arc(x0 + r, y1 - r, r, HALF_PI, Math.PI);
  c.lineTo(x0, y0 + r);
  c.arc(x0 + r, y0 + r, r, Math.PI, 3 * HALF_PI);
  c.closePath();
  c.fill();
}

/** A polygon from flat `[x0, y0, x1, y1, ...]` vertices. */
export function polygon(c: Ctx2D, points: readonly number[], color: Rgba): void {
  if (points.length < 6 || color[3] <= 0) return;
  c.fillStyle = css(color);
  c.beginPath();
  c.moveTo(points[0], points[1]);
  for (let i = 2; i + 1 < points.length; i += 2) c.lineTo(points[i], points[i + 1]);
  c.closePath();
  c.fill();
}

/** An elliptical ring of half-thickness `half` centred on the outline. */
export function ring(c: Ctx2D, x: number, y: number, rx: number, ry: number, half: number, color: Rgba): void {
  if (!(rx > 0) || !(ry > 0) || color[3] <= 0) return;
  c.strokeStyle = css(color);
  c.lineWidth = half * 2;
  c.beginPath();
  c.ellipse(x, y, rx, ry, 0, 0, TAU);
  c.stroke();
}
