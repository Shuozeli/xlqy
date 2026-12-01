// Contract for the fine (illustrated) scene painters.
//
// A painter draws one map object as a detailed vector illustration with
// Canvas2D (paths, bezier curves, linear/radial gradients, strokes) into
// `box`, the object's opaque box in the target canvas's pixels. The canvas
// is already at screen resolution (no later upscaling), so detail must scale
// with `box` size. Light comes from the upper left. Style: refined Chinese
// xianxia illustration — clean silhouettes, soft gradients, thin darker
// outlines, warm highlights; never photographic noise.

import type { Rgb8 } from '../color';

export interface FineBox {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export interface FineInput {
  /** Where to draw (target canvas pixels). */
  box: FineBox;
  /** Mean colour of the source image (hue hint: roof slate vs red, water tint …). */
  color: Rgb8;
  /** Stable per image (variants: roof style, tree species, window count …). */
  seed: number;
  /** Animation frame (water, lights, flags, leaves). */
  frame: number;
  /**
   * 16x16 silhouette of the source image over `box` (bit per cell, row-major,
   * LSB first); use it for footprint / outline hints (e.g. where the ground
   * line or a diagonal road runs). `coverage(mask,u,v)` in ../material.ts.
   */
  mask: Uint8Array | undefined;
  /** The object's descriptive path part (folder + file name), e.g. `客栈/003_f000.png`. */
  name: string;
}

/** A painter; `ctx` is a CanvasRenderingContext2D (or OffscreenCanvas's). */
export type FinePainter = (ctx: CanvasRenderingContext2D, input: FineInput) => void;
