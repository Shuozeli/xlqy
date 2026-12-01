// Shared drawing state and colour helpers for the architecture painters.

import { css, mix, rgb8, shade, type Rgb8, type Rgba } from '../../color';
import type { Rng } from '../../noise';
import type { Silhouette } from './silhouette';

export type { Rgba };
export type Pt = readonly [number, number];
export type Ctx = CanvasRenderingContext2D;

/** One object being drawn: context, extent, variation and detail scale. */
export interface Paint {
  ctx: Ctx;
  sil: Silhouette;
  rng: Rng;
  seed: number;
  frame: number;
  /** The source colour hint. */
  hint: Rgba;
  /** Extent of the occupied silhouette (target px). */
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  w: number;
  h: number;
  /** Outline width. */
  lw: number;
  /** True when fine strokes (tile tubes, lattice, grain) are worth drawing. */
  fine: boolean;
}

export const rgba = (r: number, g: number, b: number, a = 1): Rgba => [r / 255, g / 255, b / 255, a];

/** A palette colour pulled a little toward the image's own colour. */
export function tone(p: Paint, base: Rgba, k = 0.2): Rgba {
  return mix(base, p.hint, k);
}

/** CSS for `c` lightened/darkened by `k` with alpha `a`. */
export function cs(c: Rgba, k = 1, a = 1): string {
  const s = shade(c, k);
  return css([s[0], s[1], s[2], s[3] * a]);
}

export function hintOf(color: Rgb8): Rgba {
  return rgb8(color);
}

export const INK = 'rgba(34,22,16,0.72)';
export const INK_SOFT = 'rgba(34,22,16,0.4)';

/** Linear gradient from stops of [offset, colour css]. */
export function grad(ctx: Ctx, x0: number, y0: number, x1: number, y1: number, stops: ReadonlyArray<readonly [number, string]>): CanvasGradient {
  const g = ctx.createLinearGradient(x0, y0, x1, y1);
  for (const [o, c] of stops) g.addColorStop(o, c);
  return g;
}

/** Vertical gradient of `c` from lit (top) to shaded (bottom). */
export function vshade(ctx: Ctx, c: Rgba, y0: number, y1: number, top = 1.12, bottom = 0.78): CanvasGradient {
  return grad(ctx, 0, y0, 0, y1, [[0, cs(c, top)], [1, cs(c, bottom)]]);
}

/** Diagonal gradient, upper-left lit to lower-right shaded. */
export function dshade(ctx: Ctx, c: Rgba, x0: number, y0: number, x1: number, y1: number, lit = 1.15, dark = 0.75): CanvasGradient {
  return grad(ctx, x0, y0, x1, y1, [[0, cs(c, lit)], [0.55, cs(c, 1)], [1, cs(c, dark)]]);
}

export function poly(ctx: Ctx, pts: ReadonlyArray<Pt>): void {
  ctx.beginPath();
  ctx.moveTo(pts[0][0], pts[0][1]);
  for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i][0], pts[i][1]);
  ctx.closePath();
}

/** Fill a closed polygon and give it a thin dark outline. */
export function shape(p: Paint, pts: ReadonlyArray<Pt>, fill: string | CanvasGradient, outline = INK, width = p.lw): void {
  const { ctx } = p;
  poly(ctx, pts);
  ctx.fillStyle = fill;
  ctx.fill();
  if (width > 0) {
    ctx.strokeStyle = outline;
    ctx.lineWidth = width;
    ctx.stroke();
  }
}

export function box(p: Paint, x0: number, y0: number, x1: number, y1: number, fill: string | CanvasGradient, outline = INK, width = p.lw): void {
  shape(p, [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], fill, outline, width);
}

export function line(ctx: Ctx, x0: number, y0: number, x1: number, y1: number, style: string, width: number): void {
  ctx.beginPath();
  ctx.moveTo(x0, y0);
  ctx.lineTo(x1, y1);
  ctx.strokeStyle = style;
  ctx.lineWidth = width;
  ctx.stroke();
}

export const lerp = (a: number, b: number, t: number): number => a + (b - a) * t;
export const clampN = (v: number, lo: number, hi: number): number => (v < lo ? lo : v > hi ? hi : v);

/** Roof tile palettes: slate blue-grey, dark grey, glazed gold, red-brown. */
export const ROOF = {
  slate: rgba(100, 112, 130),
  grey: rgba(94, 94, 100),
  gold: rgba(206, 156, 52),
  green: rgba(58, 110, 92),
  thatch: rgba(176, 146, 92),
} as const;

export const WALL = {
  plaster: rgba(222, 214, 196),
  wood: rgba(150, 102, 64),
  ochre: rgba(196, 92, 54),
  yellow: rgba(214, 170, 92),
  stone: rgba(150, 146, 136),
  brick: rgba(118, 114, 108),
} as const;

export const TIMBER = {
  red: rgba(150, 44, 32),
  brown: rgba(104, 62, 36),
  dark: rgba(70, 44, 30),
} as const;

export const STONE = rgba(168, 162, 150);
export const GOLD = rgba(222, 178, 70);
export const PAPER = rgba(238, 222, 176);
