import { describe, expect, it } from 'vitest';
import { natureKind, paintNature } from '../../src/art/fine/nature';
import { occ, silhouetteLoops } from '../../src/art/fine/nature/shape';
import type { FineBox, FineInput } from '../../src/art/fine/types';
import { MockCtx, type Bounds } from './mock_ctx';

/** MockCtx plus the Canvas2D calls the fine painters use; clips intersect shape bounds. */
class FineMock extends MockCtx {
  globalAlpha = 1;
  lineCap = 'butt';
  lineJoin = 'miter';
  lineDashOffset = 0;
  readonly clips: Bounds[] = [];
  readonly calls: string[] = [];
  private stack: (Bounds | null)[] = [];
  private clipBox: Bounds | null = null;
  private pathBox: Bounds = { x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity };

  private grow(x: number, y: number): void {
    const p = this.pathBox;
    p.x0 = Math.min(p.x0, x);
    p.y0 = Math.min(p.y0, y);
    p.x1 = Math.max(p.x1, x);
    p.y1 = Math.max(p.y1, y);
    super.lineTo(x, y);
  }
  override beginPath(): void {
    this.pathBox = { x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity };
    super.beginPath();
  }
  override moveTo(x: number, y: number): void {
    this.grow(x, y);
  }
  override lineTo(x: number, y: number): void {
    this.grow(x, y);
  }
  override arc(x: number, y: number, r: number): void {
    this.grow(x - r, y - r);
    this.grow(x + r, y + r);
  }
  override ellipse(x: number, y: number, rx: number, ry: number): void {
    this.grow(x - rx, y - ry);
    this.grow(x + rx, y + ry);
  }
  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void {
    this.grow(cx, cy);
    this.grow(x, y);
  }
  bezierCurveTo(ax: number, ay: number, bx: number, by: number, x: number, y: number): void {
    this.grow(ax, ay);
    this.grow(bx, by);
    this.grow(x, y);
  }
  rect(x: number, y: number, w: number, h: number): void {
    this.grow(x, y);
    this.grow(x + w, y + h);
  }
  fillRect(x: number, y: number, w: number, h: number): void {
    this.beginPath();
    this.rect(x, y, w, h);
    this.fill();
  }
  private clipped(): void {
    const last = this.shapes[this.shapes.length - 1];
    const c = this.clipBox;
    if (!c) return;
    const b = last.bounds;
    last.bounds = { x0: Math.max(b.x0, c.x0), y0: Math.max(b.y0, c.y0), x1: Math.min(b.x1, c.x1), y1: Math.min(b.y1, c.y1) };
  }
  override fill(): void {
    this.calls.push('fill');
    super.fill();
    this.clipped();
  }
  override stroke(): void {
    this.calls.push('stroke');
    super.stroke();
    this.clipped();
  }
  clip(): void {
    const p = { ...this.pathBox };
    const c = this.clipBox;
    this.clipBox = c ? { x0: Math.max(p.x0, c.x0), y0: Math.max(p.y0, c.y0), x1: Math.min(p.x1, c.x1), y1: Math.min(p.y1, c.y1) } : p;
    this.clips.push({ ...this.clipBox });
  }
  save(): void {
    this.stack.push(this.clipBox && { ...this.clipBox });
  }
  restore(): void {
    this.clipBox = this.stack.pop() ?? null;
  }
  setLineDash(): void {}
  createLinearGradient(): CanvasGradient {
    return { addColorStop() {} } as CanvasGradient;
  }
  createRadialGradient(): CanvasGradient {
    return { addColorStop() {} } as CanvasGradient;
  }
}

const BOX: FineBox = { x0: 20, y0: 30, x1: 220, y1: 180 };

function input(name: string, over: Partial<FineInput> = {}): FineInput {
  return { box: BOX, color: [90, 120, 80], seed: 1234, frame: 0, mask: undefined, name, ...over };
}

/** A mask covering only the left `cols` columns. */
function leftMask(cols: number): Uint8Array {
  const m = new Uint8Array(32);
  for (let y = 0; y < 16; y++) for (let x = 0; x < cols; x++) m[(y * 16 + x) >> 3] |= 1 << ((y * 16 + x) & 7);
  return m;
}

function render(i: FineInput): FineMock {
  const ctx = new FineMock();
  paintNature(ctx as unknown as CanvasRenderingContext2D, i);
  return ctx;
}

const NAMES: Record<string, string> = {
  conifer: 'img/树木/侧柏/001_f000.png',
  willow: 'img/树木/柳树/002_f000.png',
  blossom: 'img/树木/桃树/001_f000.png',
  maple: 'img/树木/红叶/001_f000.png',
  bamboo: 'img/树木/竹子/003_f000.png',
  dead: 'img/树木/枯树/001_f000.png',
  broadleaf: 'img/树木/大树/001_f000.png',
  rock: 'img/石头/石块/002_f000.png',
  cliff: 'img/华北/天台山/悬崖/001_f000.png',
  cave: 'img/华北/天台山/洞口/001_f000.png',
  moat: 'img/华东/杭州城/护城河/004_f000.png',
  waterfall: 'img/华中/某山/瀑布/001_f000.png',
  fountain: 'img/华东/杭州城/喷泉/001_f000.png',
  flowers: 'img/花草/野花/009_f000.png',
  potted: 'img/花草/盆花/001_f000.png',
  reeds: 'img/花草/芦苇/001_f000.png',
  field: 'img/华东/杭州城/菜地/001_f000.png',
  cloud: 'img/云/001_f000.png',
  smoke: 'img/烟/001_f000.png',
  shadow: 'img/阴影/001_f000.png',
};

describe('fine nature painter', () => {
  it('dispatches each name to its kind', () => {
    // Arrange
    const expected: Record<string, string> = {
      conifer: 'tree', bamboo: 'tree', rock: 'rock', cliff: 'rock', cave: 'rock', moat: 'water', waterfall: 'water',
      fountain: 'water', flowers: 'plant', potted: 'plant', reeds: 'plant', field: 'plant', cloud: 'air', shadow: 'shadow',
    };

    // Act
    const got = Object.fromEntries(Object.keys(expected).map((k) => [k, natureKind(NAMES[k])]));

    // Assert
    expect(got).toEqual(expected);
  });

  it.each(Object.keys(NAMES))('draws %s within its box (± margin)', (kind) => {
    // Arrange
    const i = input(NAMES[kind]);
    const mx = (BOX.x1 - BOX.x0) * 0.15;
    const my = (BOX.y1 - BOX.y0) * 0.15;

    // Act
    const ctx = render(i);

    // Assert
    const b = ctx.bounds();
    expect(ctx.shapes.length).toBeGreaterThan(5);
    expect(b.x0).toBeGreaterThanOrEqual(BOX.x0 - mx);
    expect(b.y0).toBeGreaterThanOrEqual(BOX.y0 - my);
    expect(b.x1).toBeLessThanOrEqual(BOX.x1 + mx);
    expect(b.y1).toBeLessThanOrEqual(BOX.y1 + my);
  });

  it('is deterministic for the same input', () => {
    // Arrange
    const i = input(NAMES.broadleaf, { frame: 3 });

    // Act
    const a = render(i);
    const b = render(i);

    // Assert
    expect(JSON.stringify(a.shapes)).toBe(JSON.stringify(b.shapes));
  });

  it.each(['broadleaf', 'conifer', 'moat', 'flowers', 'rock'])('adds detail for a bigger %s box', (kind) => {
    // Arrange
    const small = input(NAMES[kind], { box: { x0: 0, y0: 0, x1: 60, y1: 40 } });
    const big = input(NAMES[kind], { box: { x0: 0, y0: 0, x1: 800, y1: 600 } });

    // Act
    const s = render(small).calls.length;
    const l = render(big).calls.length;

    // Assert
    expect(l).toBeGreaterThan(s);
  });

  it('clips water to the silhouette', () => {
    // Arrange
    const i = input(NAMES.moat, { mask: leftMask(6) });
    const edge = BOX.x0 + ((BOX.x1 - BOX.x0) * 7) / 16;

    // Act
    const ctx = render(i);

    // Assert
    const narrowest = Math.min(...ctx.clips.map((c) => c.x1));
    expect(narrowest).toBeLessThan(edge);
    const fills = ctx.shapes.filter((s) => s.kind === 'fill' && s.bounds.x1 > s.bounds.x0);
    for (const s of fills.filter((f) => f.bounds.x0 > edge)) expect(s.bounds.x1 - s.bounds.x0).toBeLessThan(1);
  });

  it('places silhouette outlines on the mask edge and beyond touched borders', () => {
    // Arrange
    const mask = leftMask(8);

    // Act
    const loops = silhouetteLoops(mask, BOX);

    // Assert
    expect(loops.length).toBe(1);
    const xs = loops[0].map((p) => p[0]);
    expect(Math.min(...xs)).toBeLessThan(BOX.x0);
    expect(Math.max(...xs)).toBeCloseTo(BOX.x0 + (BOX.x1 - BOX.x0) / 2, 0);
    expect(occ(mask, 0.25, 0.5)).toBe(1);
  });

  it.each(['moat', 'broadleaf', 'willow', 'waterfall', 'smoke'])('animates %s across frames', (kind) => {
    // Arrange
    const f0 = input(NAMES[kind], { frame: 0 });
    const f1 = input(NAMES[kind], { frame: 1 });

    // Act
    const a = JSON.stringify(render(f0).shapes);
    const b = JSON.stringify(render(f1).shapes);

    // Assert
    expect(a).not.toBe(b);
  });

  it('ignores an empty box', () => {
    // Arrange
    const i = input(NAMES.broadleaf, { box: { x0: 10, y0: 10, x1: 10, y1: 40 } });

    // Act
    const ctx = render(i);

    // Assert
    expect(ctx.shapes.length).toBe(0);
  });
});
