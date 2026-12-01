import { describe, expect, it } from 'vitest';
import type { Rgb8 } from '../../src/art/color';
import type { ImageDataLike } from '../../src/art/paint';
import { drawGroundCell, groundCacheKey, type GroundCell, type GroundSample } from '../../src/art/fine/ground';
import { MockCtx } from './mock_ctx';

/** MockCtx plus the curve calls the ground strokes use. */
class GroundCtx extends MockCtx {
  lineCap = 'butt';
  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void {
    this.lineTo(cx, cy);
    this.lineTo(x, y);
  }
  get image(): ImageDataLike {
    return this.images[this.images.length - 1].image;
  }
}

const GRASS: Rgb8 = [86, 124, 62];
const ROAD: Rgb8 = [150, 122, 90];
const STONE: Rgb8 = [128, 124, 120];

function sample(color: Rgb8, rough = 20): GroundSample {
  return { color, rough };
}

function cell(color: Rgb8, seedX: number, seedY: number, around: Partial<GroundCell['neighbours']> = {}, rough = 20): GroundCell {
  const all = { n: null, s: null, e: null, w: null, ne: null, nw: null, se: null, sw: null };
  const self = sample(color, rough);
  const neighbours = { ...all, ...around };
  for (const k of Object.keys(all) as (keyof typeof all)[]) if (neighbours[k] === null) neighbours[k] = self;
  return { color, rough, neighbours, seedX, seedY };
}

function paint(c: GroundCell, w = 256, h = 128): ImageDataLike {
  const ctx = new GroundCtx();
  drawGroundCell(ctx as unknown as CanvasRenderingContext2D, w, h, c, 0);
  return ctx.image;
}

function columnMean(img: ImageDataLike, x: number): [number, number, number] {
  const sum = [0, 0, 0];
  for (let y = 0; y < img.height; y++) {
    const o = (y * img.width + x) * 4;
    for (let k = 0; k < 3; k++) sum[k] += img.data[o + k];
  }
  return sum.map((s) => s / img.height) as [number, number, number];
}

describe('fine ground', () => {
  it('blends border pixels toward the neighbour colour', () => {
    // Arrange: grass with a road to the east, at every texture phase.
    const road = { e: sample(ROAD), ne: sample(ROAD), se: sample(ROAD) };
    const cells = [0, 1, 2, 3].flatMap((x) => [0, 1, 2, 3].map((y) => cell(GRASS, x, y, road)));

    // Act
    const images = cells.map((c) => paint(c));

    // Assert
    const mean = (x: number) => {
      const sum = [0, 0, 0];
      for (const img of images) columnMean(img, x).forEach((v, k) => (sum[k] += v / images.length));
      return sum;
    };
    // Hue axis red-minus-green: grass is negative, the road positive.
    const hue = (c: readonly number[]) => c[0] - c[1];
    const moved = (hue(mean(255)) - hue(mean(128))) / (hue(ROAD) - hue(mean(128)));
    expect(moved).toBeGreaterThan(0.35);
  });

  it('keeps the texture continuous across a cell seam', () => {
    // Arrange
    const left = cell(GRASS, 6, 2);
    const right = cell(GRASS, 7, 2);

    // Act
    const a = paint(left);
    const b = paint(right);

    // Assert: the seam step is no larger than a typical step inside a cell.
    let seam = 0;
    let inside = 0;
    for (let y = 0; y < a.height; y++) {
      for (let k = 0; k < 3; k++) {
        const ar = a.data[(y * a.width + a.width - 1) * 4 + k];
        const bl = b.data[(y * b.width) * 4 + k];
        seam += Math.abs(ar - bl);
        inside += Math.abs(a.data[(y * a.width + 100) * 4 + k] - a.data[(y * a.width + 101) * 4 + k]);
      }
    }
    expect(seam).toBeLessThan(inside * 1.5);
  });

  it('gives equal cache keys to equal-looking cells', () => {
    // Arrange
    const a = cell([86, 124, 63], 1, 2, { s: sample(ROAD) });
    const b = cell([87, 125, 64], 5, 6, { s: sample([151, 123, 91]) });
    const c = cell(GRASS, 1, 2, { s: sample(STONE, 60) });

    // Act
    const [ka, kb, kc] = [a, b, c].map(groundCacheKey);

    // Assert
    expect(ka).toBe(kb);
    expect(ka).not.toBe(kc);
  });

  it('paints a 2x DPR cell within the time budget', () => {
    // Arrange
    const mixed = cell(GRASS, 3, 1, { e: sample(ROAD), s: sample(STONE, 60), se: sample(STONE, 60), n: sample(ROAD) });
    paint(mixed); // warm-up (JIT)

    // Act
    const t0 = performance.now();
    const runs = 10;
    for (let i = 0; i < runs; i++) paint({ ...mixed, seedX: i });
    const ms = (performance.now() - t0) / runs;

    // Assert: generous under the test runner's module transform and a loaded
    // CI box; the bundled browser build is measured at <= 2 ms (see report).
    expect(ms).toBeLessThan(30);
  });

  it('paints rich detail, not flat colour', () => {
    // Arrange
    const stone = cell(STONE, 2, 2, {}, 60);

    // Act
    const img = paint(stone);

    // Assert
    const lum = new Set<number>();
    for (let i = 0; i < img.data.length; i += 4) lum.add((img.data[i] + img.data[i + 1] + img.data[i + 2]) >> 2);
    expect(lum.size).toBeGreaterThan(40);
  });
});
