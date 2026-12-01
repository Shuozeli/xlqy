import { describe, expect, it } from 'vitest';
import { seedOf, stemOf } from '../../src/art/noise';
import { drawScenery, sceneryKind, type SceneryKind } from '../../src/art/scenery';
import { MockCtx } from './mock_ctx';

const KINDS: SceneryKind[] = ['tree', 'flowers', 'building', 'prop', 'light', 'smoke', 'ripple', 'critter', 'banner', 'rock'];

describe('sceneryKind', () => {
  it('reads the kind from the folder names', () => {
    // Arrange
    const paths = [
      'img/树木/侧柏/001_f000.png',
      'img/花草/x/1.png',
      'img/物件/寺庙/2.png',
      'img/物件/告示/3.png',
      'img/物件/花坛/4.png',
      'img/物件/桌子/5.png',
      'img/动画/灯笼/6.png',
      'img/动画/烟/7.png',
      'img/动画/鱼/8.png',
      'img/动画/蝴蝶/9.png',
      'img/动画/招牌/10.png',
      'img/动画/荷花/11.png',
      'img/动画/其他/12.png',
      'img/太湖/石头/13.png',
    ];

    // Act
    const kinds = paths.map(sceneryKind);

    // Assert
    expect(kinds).toEqual([
      'tree', 'flowers', 'building', 'banner', 'flowers', 'prop', 'light', 'smoke', 'ripple', 'critter', 'banner', 'flowers', 'prop', 'rock',
    ]);
  });
});

describe('drawScenery', () => {
  const box = { x0: 20, y0: 10, x1: 140, y1: 170 };
  const seed = seedOf(stemOf('img/树木/侧柏/001_f000.png'));

  it.each(KINDS)('draws a %s inside its opaque box', (kind) => {
    // Arrange
    const ctx = new MockCtx();

    // Act
    drawScenery(ctx, kind, box, [90, 120, 70], 200, seed, 2);

    // Assert
    expect(ctx.shapes.length).toBeGreaterThan(2);
    const b = ctx.bounds();
    // Smoke puffs and glows may spill a little past the box (Rust clipped
    // them to the canvas).
    const slack = 0.2 * (box.x1 - box.x0);
    expect(b.x0).toBeGreaterThanOrEqual(box.x0 - slack);
    expect(b.x1).toBeLessThanOrEqual(box.x1 + slack);
    expect(b.y0).toBeGreaterThanOrEqual(box.y0 - slack);
    expect(b.y1).toBeLessThanOrEqual(box.y1 + slack);
  });

  it('is deterministic per seed and frame', () => {
    // Arrange
    const [a, b] = [new MockCtx(), new MockCtx()];

    // Act
    drawScenery(a, 'tree', box, [90, 120, 70], 200, seed, 1);
    drawScenery(b, 'tree', box, [90, 120, 70], 200, seed, 1);

    // Assert
    expect(b.shapes).toEqual(a.shapes);
  });

  it('draws nothing for a blank box', () => {
    // Arrange
    const ctx = new MockCtx();

    // Act
    drawScenery(ctx, 'rock', { x0: 5, y0: 5, x1: 5, y1: 40 }, [90, 90, 90], 0, seed, 0);

    // Assert
    expect(ctx.shapes).toHaveLength(0);
  });

  it('scatters sparse clumps when coverage is low', () => {
    // Arrange
    const [sparse, solid] = [new MockCtx(), new MockCtx()];

    // Act
    drawScenery(sparse, 'rock', box, [90, 90, 90], 40, seed, 0);
    drawScenery(solid, 'rock', box, [90, 90, 90], 220, seed, 0);

    // Assert: clumps come in ellipse pairs; solid rocks start with a shadow.
    expect(sparse.shapes.length % 2).toBe(0);
    expect(solid.shapes[0].style).toBe('rgba(0,0,0,0.28)');
  });
});
