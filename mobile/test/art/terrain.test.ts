import { describe, expect, it } from 'vitest';
import { bytes, css, hsv, mix, shade } from '../../src/art/color';
import { drawTile, paintTile, surfaceOf } from '../../src/art/terrain';
import { MockCtx } from './mock_ctx';

function tile(w = 128, h = 64) {
  return { data: new Uint8ClampedArray(w * h * 4), width: w, height: h };
}

describe('color helpers', () => {
  it('convert hsv, shade toward white and mix like the Rust Rgba', () => {
    // Arrange
    const red = hsv(0, 1, 1);

    // Act
    const out = [bytes(hsv(1 / 3, 1, 1)), bytes(shade(red, 0.5)), bytes(shade(red, 1.5)), bytes(mix(red, [0, 0, 1, 1], 0.5))];

    // Assert
    expect(out).toEqual([
      [0, 255, 0, 255],
      [128, 0, 0, 255],
      [255, 128, 128, 255],
      [128, 0, 128, 255],
    ]);
    expect(css([1, 0.5, 0, 0.25])).toBe('rgba(255,128,0,0.25)');
  });
});

describe('surfaceOf', () => {
  it('picks the surface from the colour family', () => {
    // Arrange
    const cases: [[number, number, number], number][] = [
      [[60, 120, 50], 20],
      [[40, 80, 140], 20],
      [[120, 118, 112], 60],
      [[140, 110, 70], 20],
    ];

    // Act
    const kinds = cases.map(([c, r]) => surfaceOf(c, r));

    // Assert
    expect(kinds).toEqual(['grass', 'water', 'stone', 'earth']);
  });
});

describe('paintTile', () => {
  it('is opaque and near its table colour', () => {
    // Arrange
    const image = tile();

    // Act
    paintTile(image, [60, 120, 50], 30, 0);

    // Assert
    let g = 0;
    for (let x = 0; x < 64; x++) g += image.data[(32 * 128 + x * 2) * 4 + 1];
    expect(Math.abs(g / 64 - 120)).toBeLessThan(0.08 * 255);
    expect(image.data[3]).toBe(255);
    expect(image.data[image.data.length - 1]).toBe(255);
  });

  it('joins opposite edges without seams', () => {
    // Arrange
    const image = tile();

    // Act
    paintTile(image, [140, 110, 70], 10, 0);

    // Assert
    const left = image.data[(20 * 128 + 0) * 4];
    const right = image.data[(20 * 128 + 127) * 4];
    expect(Math.abs(left - right)).toBeLessThan(0.05 * 255);
  });

  it('animates water between frames but repeats exactly for one frame', () => {
    // Arrange
    const [a, b, c] = [tile(), tile(), tile()];

    // Act
    paintTile(a, [40, 80, 140], 20, 0);
    paintTile(b, [40, 80, 140], 20, 3);
    paintTile(c, [40, 80, 140], 20, 0);

    // Assert
    expect(c.data).toEqual(a.data);
    expect(b.data).not.toEqual(a.data);
  });
});

describe('drawTile', () => {
  it('writes one ImageData of the requested size at the origin', () => {
    // Arrange
    const ctx = new MockCtx();

    // Act
    drawTile(ctx, 128, 64, [120, 118, 112], 60, 0);

    // Assert
    expect(ctx.images).toHaveLength(1);
    const { image, x, y } = ctx.images[0];
    expect([image.width, image.height, x, y]).toEqual([128, 64, 0, 0]);
    expect(image.data[3]).toBe(255);
  });
});
