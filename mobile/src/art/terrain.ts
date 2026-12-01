// Ground tiles (128x64 cells of the map grid), port of `terrain.rs`.
//
// A tile is its table colour shaped by tile-periodic noise, so neighbouring
// cells share one continuous texture. The colour family picks the surface:
// green = grass blades, blue = moving water, everything else = earth/stone.
// Written per pixel into `ImageData` (tiles are cached, so this runs once
// per tile and frame).

import type { Rgb8 } from './color';
import type { ImageDataLike, PixelCtx } from './paint';
import { fbm, hash2, unit, value } from './noise';

export type Surface = 'grass' | 'water' | 'stone' | 'earth';

export function surfaceOf(color: Rgb8, rough: number): Surface {
  const [r, g, b] = color;
  if (b > r + 12 && b >= g - 4) return 'water';
  if (g > r + 4 && g > b + 4) return 'grass';
  if (rough > 40 && Math.abs(r - b) < 30) return 'stone';
  return 'earth';
}

// Scratch colour channels: the per-pixel loop allocates nothing.
let cr = 0;
let cg = 0;
let cb = 0;

function shadeBy(k: number): void {
  if (k <= 1) {
    cr *= k;
    cg *= k;
    cb *= k;
  } else {
    const t = Math.min(k - 1, 1);
    cr += (1 - cr) * t;
    cg += (1 - cg) * t;
    cb += (1 - cb) * t;
  }
}

function toByte(v: number): number {
  return Math.floor((v < 0 ? 0 : v > 1 ? 1 : v) * 255 + 0.5);
}

const QUARTER = Math.PI / 2;

/** Fill `image` with the tile for `color`/`rough` at animation `frame`. */
export function paintTile(image: ImageDataLike, color: Rgb8, rough: number, frame: number): void {
  const { width: w, height: h, data } = image;
  const kind = surfaceOf(color, rough);
  const depth = 0.1 + Math.min(rough, 120) / 400;
  // Lattice cells per tile; integer periods keep every edge seamless.
  const px = 4 / w;
  const py = 2 / h;
  const t = frame * 0.35;
  const br = color[0] / 255;
  const bg = color[1] / 255;
  const bb = color[2] / 255;
  let o = 0;
  for (let iy = 0; iy < h; iy++) {
    const y = iy + 0.5;
    const v = y * py;
    for (let ix = 0; ix < w; ix++) {
      const x = ix + 0.5;
      const u = x * px;
      cr = br;
      cg = bg;
      cb = bb;
      shadeBy(1 + (fbm(u, v, 11, 4) - 0.5) * 2 * depth);
      if (kind === 'water') {
        const wave =
          (Math.sin(u * QUARTER + v * 2 * QUARTER + t) + Math.sin(u * 3 * QUARTER - v * 2 * QUARTER - t * 0.7)) * 0.5;
        const crest = Math.min(Math.max((wave - 0.72) * 6, 0), 1) * 0.55;
        cr += (0.92 - cr) * crest;
        cg += (0.97 - cg) * crest;
        cb += (1 - cb) * crest;
      } else if (kind === 'grass') {
        const blade = value(x * 0.55, y * 0.9, 23, 0);
        if (blade > 0.78) shadeBy(1.18);
        else if (blade < 0.16) shadeBy(0.82);
      } else if (kind === 'stone') {
        const cell = value(u * 2, v * 2, 37, 8) * 12;
        if (cell - Math.floor(cell) < 0.08) shadeBy(0.78);
      } else if (unit(hash2(ix, iy, 51)) > 0.985) {
        shadeBy(1.25);
      }
      data[o] = toByte(cr);
      data[o + 1] = toByte(cg);
      data[o + 2] = toByte(cb);
      data[o + 3] = 255;
      o += 4;
    }
  }
}

/** Draw a `w` x `h` tile into `ctx` at its origin. */
export function drawTile(ctx: PixelCtx, w: number, h: number, color: Rgb8, rough: number, frame: number): void {
  const image = ctx.createImageData(Math.max(1, w | 0), Math.max(1, h | 0));
  paintTile(image, color, rough, frame);
  ctx.putImageData(image, 0, 0);
}
