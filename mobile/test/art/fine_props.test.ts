import { describe, expect, it } from 'vitest';
import { paintProp, propKind, type PropKind } from '../../src/art/fine/props';
import type { FineInput } from '../../src/art/fine/types';
import { MockCtx } from './mock_ctx';

/** A recorded gradient: its stops stringify into the shape log. */
class MockGradient {
  readonly stops: string[] = [];
  constructor(readonly kind: string, readonly coords: number[]) {}
  addColorStop(offset: number, color: string): void {
    this.stops.push(`${offset}:${color}`);
  }
  toString(): string {
    return `${this.kind}(${this.coords.map((v) => v.toFixed(2)).join(',')}|${this.stops.join(';')})`;
  }
}

/** MockCtx plus the curve, gradient and state calls the props use. */
class PropCtx extends MockCtx {
  lineCap = 'butt';
  lineJoin = 'miter';
  private depth = 0;
  /** Path vertices issued (a measure of drawn detail). */
  ops = 0;
  moveTo(x: number, y: number): void {
    this.ops++;
    super.moveTo(x, y);
  }
  lineTo(x: number, y: number): void {
    this.ops++;
    super.lineTo(x, y);
  }
  arc(x: number, y: number, r: number): void {
    this.ops++;
    super.arc(x, y, r);
  }
  ellipse(x: number, y: number, rx: number, ry: number): void {
    this.ops++;
    super.ellipse(x, y, rx, ry);
  }
  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void {
    this.lineTo(cx, cy);
    this.lineTo(x, y);
  }
  bezierCurveTo(ax: number, ay: number, bx: number, by: number, x: number, y: number): void {
    this.lineTo(ax, ay);
    this.lineTo(bx, by);
    this.lineTo(x, y);
  }
  createLinearGradient(...c: number[]): MockGradient {
    return new MockGradient('linear', c);
  }
  createRadialGradient(...c: number[]): MockGradient {
    return new MockGradient('radial', c);
  }
  save(): void {
    this.depth++;
  }
  restore(): void {
    this.depth--;
  }
  balanced(): boolean {
    return this.depth === 0;
  }
  log(): string {
    return this.shapes.map((s) => `${s.kind}:${s.style}:${s.bounds.x0.toFixed(2)},${s.bounds.y0.toFixed(2)},${s.bounds.x1.toFixed(2)},${s.bounds.y1.toFixed(2)}`).join('\n');
  }
}

const NAMES: Record<PropKind, string> = {
  lantern: '物件/灯笼_001_f000.png',
  'stone-lantern': '装饰/石灯_002_f000.png',
  torch: '物件/火把_001_f000.png',
  flame: '物件/火焰_003_f000.png',
  rays: '物件/光线_001_f000.png',
  stall: '杂物/货摊_002_f000.png',
  sedan: '物件/轿子_001_f000.png',
  carriage: '物件/马车_001_f000.png',
  cart: '物件/推车_001_f000.png',
  net: '杂物/渔网_001_f000.png',
  boat: '码头/船只_004_f000.png',
  barrel: '杂物/木桶_001_f000.png',
  crate: '杂物/箱子_002_f000.png',
  woodpile: '杂物/木柴_001_f000.png',
  ladder: '物件/竹梯_001_f000.png',
  sign: '物件/招牌_003_f000.png',
  carpet: '装饰/地毯_001_f000.png',
  'dragon-pillar': '雕塑/龙柱_001_f000.png',
  pillar: '建筑/石柱_001_f000.png',
  'turtle-stele': '雕塑/龟碑_001_f000.png',
  tombstone: '野外/墓碑_002_f000.png',
  stele: '雕塑/石碑_001_f000.png',
  statue: '雕塑/石像_001_f000.png',
  butterfly: '生物/蝴蝶_001_f000.png',
  bird: '生物/鸟_002_f000.png',
  fish: '生物/鱼_001_f000.png',
  decoration: '杂物/摆设_001_f000.png',
};

function input(name: string, side: number, frame = 0, seed = 1234): FineInput {
  return { box: { x0: 10, y0: 20, x1: 10 + side, y1: 20 + side * 1.2 }, color: [150, 120, 90], seed, frame, mask: undefined, name };
}

function paint(i: FineInput): PropCtx {
  const ctx = new PropCtx();
  paintProp(ctx as unknown as CanvasRenderingContext2D, i);
  return ctx;
}

describe('fine props', () => {
  it('dispatches by keywords in the name', () => {
    // Arrange
    const kinds = Object.keys(NAMES) as PropKind[];

    // Act
    const found = kinds.map((k) => propKind(NAMES[k]));

    // Assert
    expect(found).toEqual(kinds);
  });

  it.each(Object.entries(NAMES))('keeps %s inside its box with balanced state', (_kind, name) => {
    // Arrange
    const i = input(name, 120);

    // Act
    const ctx = paint(i);

    // Assert
    const b = ctx.bounds();
    expect(ctx.shapes.length).toBeGreaterThan(3);
    expect(b.x0).toBeGreaterThanOrEqual(i.box.x0 - 2.5);
    expect(b.y0).toBeGreaterThanOrEqual(i.box.y0 - 2.5);
    expect(b.x1).toBeLessThanOrEqual(i.box.x1 + 2.5);
    expect(b.y1).toBeLessThanOrEqual(i.box.y1 + 2.5);
    expect(ctx.balanced()).toBe(true);
  });

  it('is deterministic for the same input', () => {
    // Arrange
    const i = input(NAMES.stall, 150);

    // Act
    const [a, b] = [paint(i), paint(i)];

    // Assert
    expect(a.log()).toBe(b.log());
  });

  it.each(['barrel', 'crate', 'cart', 'stall', 'net', 'ladder', 'dragon-pillar'] as PropKind[])('adds detail to a big %s', (kind) => {
    // Arrange
    const small = input(NAMES[kind], 40);
    const big = input(NAMES[kind], 320);

    // Act
    const [s, b] = [paint(small), paint(big)];

    // Assert
    expect(b.ops).toBeGreaterThan(s.ops * 1.2);
  });

  it.each(['lantern', 'torch', 'stone-lantern', 'flame', 'rays', 'butterfly', 'bird', 'fish'] as PropKind[])('animates %s across frames', (kind) => {
    // Arrange
    const f0 = input(NAMES[kind], 120, 0);
    const f3 = input(NAMES[kind], 120, 3);

    // Act
    const [a, b] = [paint(f0), paint(f3)];

    // Assert
    expect(a.log()).not.toBe(b.log());
  });

  it('skips degenerate boxes', () => {
    // Arrange
    const i = { ...input(NAMES.barrel, 100), box: { x0: 5, y0: 5, x1: 6, y1: 50 } };

    // Act
    const ctx = paint(i);

    // Assert
    expect(ctx.shapes.length).toBe(0);
  });
});
