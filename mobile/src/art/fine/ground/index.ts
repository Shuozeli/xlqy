// Fine ground: one map cell painted as a continuous piece of a larger
// landscape. The per-pixel base blends the cell into its eight neighbours
// along noisy organic borders and adds world-space surface detail (grass,
// soil with ruts, cobbles, sand, wet water tint); vector strokes add grass
// blades, flowers and pebbles. Cells with equal `groundCacheKey` paint
// identically, so the caller may cache by key (plus the frame for water).

import type { ImageDataLike, PixelCtx } from '../../paint';
import { WATER, prepare, type GroundCell } from './blend';
import { paintBase } from './base';
import { paintStrokes } from './strokes';

export type { GroundCell, GroundNeighbours, GroundSample } from './blend';
export { groundCacheKey, groundSurface } from './blend';

/** Paint `cell` into `ctx` at its origin as a `w` x `h` pixel image. */
export function drawGroundCell(ctx: CanvasRenderingContext2D, w: number, h: number, cell: GroundCell, frame: number): void {
  const iw = Math.max(1, Math.round(w));
  const ih = Math.max(1, Math.round(h));
  const hood = prepare(cell);
  const pixels = ctx as unknown as PixelCtx;
  const image: ImageDataLike = pixels.createImageData(iw, ih);
  const anyWater = hood.surf.includes(WATER);
  paintBase(image, hood, anyWater ? frame : 0);
  pixels.putImageData(image, 0, 0);
  paintStrokes(ctx, iw, ih, hood);
}
