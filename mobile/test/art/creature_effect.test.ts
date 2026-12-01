import { describe, expect, it } from 'vitest';
import { drawCreature, planOf, type Plan } from '../../src/art/creature';
import { burstPhase, drawBurst, drawIcon } from '../../src/art/effect';
import { seedOf } from '../../src/art/noise';
import { MockCtx } from './mock_ctx';

// Plans from Rust `fnv1a(id) % 5` (0 beast, 1 blob, 2 brute, 3 flyer, 4 serpent).
const RUST_PLANS: [string, Plan][] = [
  ['', 'brute'],
  ['a', 'blob'],
  ['abc123', 'brute'],
  ['pet9', 'flyer'],
];

function idFor(plan: Plan): string {
  for (let i = 0; i < 100; i++) if (planOf(`m${i}`) === plan) return `m${i}`;
  throw new Error(plan);
}

describe('planOf', () => {
  it('matches the Rust body plans', () => {
    // Arrange
    const ids = RUST_PLANS.map(([id]) => id);

    // Act
    const plans = ids.map(planOf);

    // Assert
    expect(plans).toEqual(RUST_PLANS.map(([, p]) => p));
  });
});

describe('drawCreature', () => {
  const plans: Plan[] = ['beast', 'blob', 'brute', 'flyer', 'serpent'];

  it.each(plans)('draws a %s around its feet in every facing', (plan) => {
    // Arrange
    const id = idFor(plan);
    const height = 60;

    // Act
    const boxes = Array.from({ length: 8 }, (_, dir) => {
      const ctx = new MockCtx();
      drawCreature(ctx, 100, 150, height, dir, 0.3, id, [120, 80, 60]);
      return ctx;
    });

    // Assert
    for (const ctx of boxes) {
      const b = ctx.bounds();
      expect(ctx.shapes.length).toBeGreaterThan(3);
      expect(b.x0).toBeGreaterThanOrEqual(100 - height * 1.1);
      expect(b.x1).toBeLessThanOrEqual(100 + height * 1.1);
      expect(b.y0).toBeGreaterThanOrEqual(150 - height * 1.4);
      expect(b.y1).toBeLessThanOrEqual(150 + height * 0.2);
    }
  });
});

describe('drawBurst', () => {
  it('grows with progress and stays deterministic per seed', () => {
    // Arrange
    const seed = seedOf('skills/01019d3fcb4d7f36');
    const [early, late, again] = [new MockCtx(), new MockCtx(), new MockCtx()];

    // Act
    drawBurst(early, 100, 100, 50, burstPhase(0), [200, 80, 40], seed);
    drawBurst(late, 100, 100, 50, burstPhase(8), [200, 80, 40], seed);
    drawBurst(again, 100, 100, 50, burstPhase(8), [200, 80, 40], seed);

    // Assert
    const width = (c: MockCtx) => c.bounds().x1 - c.bounds().x0;
    expect(width(late)).toBeGreaterThan(width(early));
    expect(again.shapes).toEqual(late.shapes);
    expect(late.bounds().x1).toBeLessThanOrEqual(100 + 50 * 1.4);
  });
});

describe('drawIcon', () => {
  it('fills the tile square and nothing outside it', () => {
    // Arrange
    const keys = ['items/00175d637f51077e.png', 'skills/002e9934bdb7213f_icon.png', 'items/a.png', 'items/b.png'];

    // Act
    const ctxs = keys.map((key) => {
      const ctx = new MockCtx();
      drawIcon(ctx, 48, key);
      return ctx;
    });

    // Assert
    for (const ctx of ctxs) {
      const b = ctx.bounds();
      expect(ctx.shapes.length).toBeGreaterThanOrEqual(5);
      expect([b.x0, b.y0]).toEqual([0.5, 0.5]);
      expect([b.x1, b.y1]).toEqual([47.5, 47.5]);
    }
  });
});
