// Architecture fine painters: dispatch, bounds, determinism, detail scaling
// and silhouette clipping, against a recording 2D context (no real canvas).

import { describe, expect, test } from 'vitest';
import { archKindOf, paintArchitecture, type ArchKind } from '../../src/art/fine/architecture';
import type { FineInput } from '../../src/art/fine/types';

interface Bounds {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

const empty = (): Bounds => ({ x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity });
const meet = (a: Bounds, b: Bounds): Bounds => ({ x0: Math.max(a.x0, b.x0), y0: Math.max(a.y0, b.y0), x1: Math.min(a.x1, b.x1), y1: Math.min(a.y1, b.y1) });
const isEmpty = (b: Bounds) => !(b.x1 > b.x0 && b.y1 > b.y0);

/** A recording CanvasRenderingContext2D stand-in: logs every call, tracks
 * path bounds, and intersects drawn bounds with the active clip. */
class RecordingCtx {
  fillStyle: unknown = '#000';
  strokeStyle: unknown = '#000';
  lineWidth = 1;
  globalAlpha = 1;
  globalCompositeOperation = 'source-over';
  lineCap = 'butt';
  lineJoin = 'miter';
  readonly log: string[] = [];
  /** Drawn shapes: raw bounds and bounds after clipping. */
  readonly shapes: { raw: Bounds; clipped: Bounds }[] = [];
  private path = empty();
  private clipBox: Bounds = { x0: -Infinity, y0: -Infinity, x1: Infinity, y1: Infinity };
  private stack: { clip: Bounds; tx: number; ty: number }[] = [];
  private tx = 0;
  private ty = 0;

  private rec(name: string, args: ArrayLike<unknown>): void {
    this.log.push(`${name}(${Array.from(args, (a) => (typeof a === 'number' ? a.toFixed(3) : String(a))).join(',')})`);
  }
  private add(x: number, y: number, r = 0): void {
    const p = this.path;
    p.x0 = Math.min(p.x0, x + this.tx - r);
    p.y0 = Math.min(p.y0, y + this.ty - r);
    p.x1 = Math.max(p.x1, x + this.tx + r);
    p.y1 = Math.max(p.y1, y + this.ty + r);
  }
  private draw(pad: number): void {
    const p = this.path;
    const raw = { x0: p.x0 - pad, y0: p.y0 - pad, x1: p.x1 + pad, y1: p.y1 + pad };
    this.shapes.push({ raw, clipped: meet(raw, this.clipBox) });
  }

  save(): void {
    this.rec('save', []);
    this.stack.push({ clip: { ...this.clipBox }, tx: this.tx, ty: this.ty });
  }
  restore(): void {
    this.rec('restore', []);
    const s = this.stack.pop();
    if (s) ({ clip: this.clipBox, tx: this.tx, ty: this.ty } = s);
  }
  translate(x: number, y: number): void {
    this.rec('translate', arguments);
    this.tx += x;
    this.ty += y;
  }
  setTransform(): void {
    this.rec('setTransform', arguments);
    this.tx = 0;
    this.ty = 0;
  }
  clip(): void {
    this.rec('clip', []);
    this.clipBox = meet(this.clipBox, this.path);
  }
  beginPath(): void {
    this.rec('beginPath', []);
    this.path = empty();
  }
  closePath(): void {
    this.rec('closePath', []);
  }
  moveTo(x: number, y: number): void {
    this.rec('moveTo', arguments);
    this.add(x, y);
  }
  lineTo(x: number, y: number): void {
    this.rec('lineTo', arguments);
    this.add(x, y);
  }
  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void {
    this.rec('quadraticCurveTo', arguments);
    this.add(cx, cy);
    this.add(x, y);
  }
  bezierCurveTo(ax: number, ay: number, bx: number, by: number, x: number, y: number): void {
    this.rec('bezierCurveTo', arguments);
    this.add(ax, ay);
    this.add(bx, by);
    this.add(x, y);
  }
  arcTo(ax: number, ay: number, x: number, y: number): void {
    this.rec('arcTo', arguments);
    this.add(ax, ay);
    this.add(x, y);
  }
  arc(x: number, y: number, r: number, a0: number, a1: number, ccw = false): void {
    this.rec('arc', arguments);
    this.sweep(x, y, r, r, a0, a1, ccw);
  }
  ellipse(x: number, y: number, rx: number, ry: number, _rot: number, a0: number, a1: number, ccw = false): void {
    this.rec('ellipse', arguments);
    this.sweep(x, y, rx, ry, a0, a1, ccw);
  }
  /** Bounds of an (unrotated) elliptical arc, sampled along its sweep. */
  private sweep(x: number, y: number, rx: number, ry: number, a0: number, a1: number, ccw: boolean): void {
    const tau = Math.PI * 2;
    let span = ccw ? a0 - a1 : a1 - a0;
    if (span >= tau || span <= -tau) span = tau;
    else span = ((span % tau) + tau) % tau;
    const dir = ccw ? -1 : 1;
    for (let i = 0; i <= 32; i++) {
      const a = a0 + (dir * span * i) / 32;
      this.add(x + Math.cos(a) * rx, y + Math.sin(a) * ry);
    }
  }
  rect(x: number, y: number, w: number, h: number): void {
    this.rec('rect', arguments);
    this.add(x, y);
    this.add(x + w, y + h);
  }
  fill(): void {
    this.rec('fill', [String(this.fillStyle)]);
    this.draw(0);
  }
  stroke(): void {
    this.rec('stroke', [String(this.strokeStyle), this.lineWidth]);
    this.draw(this.lineWidth / 2);
  }
  fillRect(x: number, y: number, w: number, h: number): void {
    this.rec('fillRect', arguments);
    this.path = empty();
    this.add(x, y);
    this.add(x + w, y + h);
    this.draw(0);
  }
  strokeRect(x: number, y: number, w: number, h: number): void {
    this.rec('strokeRect', arguments);
    this.path = empty();
    this.add(x, y);
    this.add(x + w, y + h);
    this.draw(this.lineWidth / 2);
  }
  createLinearGradient(...a: number[]): CanvasGradient {
    this.rec('linearGradient', a);
    return this.gradient();
  }
  createRadialGradient(...a: number[]): CanvasGradient {
    this.rec('radialGradient', a);
    return this.gradient();
  }
  private gradient(): CanvasGradient {
    const stops: string[] = [];
    return { addColorStop: (o: number, c: string) => stops.push(`${o}:${c}`), toString: () => `gradient[${stops.join(' ')}]` } as unknown as CanvasGradient;
  }

  /** Union of non-empty clipped shape bounds. */
  inked(): Bounds {
    const b = empty();
    for (const { clipped: c } of this.shapes) {
      if (isEmpty(c)) continue;
      b.x0 = Math.min(b.x0, c.x0);
      b.y0 = Math.min(b.y0, c.y0);
      b.x1 = Math.max(b.x1, c.x1);
      b.y1 = Math.max(b.y1, c.y1);
    }
    return b;
  }
}

const NAMES: ReadonlyArray<readonly [ArchKind, string]> = [
  ['house', '民居/003_f000.png'],
  ['house', '茅屋/001_f000.png'],
  ['house', '破房子/002_f000.png'],
  ['inn', '客栈/003_f000.png'],
  ['inn', '酒楼/001_f000.png'],
  ['temple', '寺庙/001_f000.png'],
  ['temple', '南天门/001_f000.png'],
  ['temple', '黄鹤楼/001_f000.png'],
  ['pagoda', '塔/001_f000.png'],
  ['pavilion', '亭子/001_f000.png'],
  ['archway', '牌坊/001_f000.png'],
  ['gate', '城门/001_f000.png'],
  ['wall', '城墙/001_f000.png'],
  ['wall', '迷室/004_f000.png'],
  ['bridge', '桥/001_f000.png'],
  ['pier', '码头/001_f000.png'],
  ['pier', '栅栏/001_f000.png'],
  ['pier', '湖拦/001_f000.png'],
  ['steps', '台阶/001_f000.png'],
  ['platform', '月台/001_f000.png'],
  ['paving', '砖地/001_f000.png'],
];

function maskOf(on: (x: number, y: number) => boolean): Uint8Array {
  const m = new Uint8Array(32);
  for (let y = 0; y < 16; y++) {
    for (let x = 0; x < 16; x++) {
      if (!on(x, y)) continue;
      const i = y * 16 + x;
      m[i >> 3] |= 1 << (i & 7);
    }
  }
  return m;
}

function input(name: string, w: number, h: number, mask?: Uint8Array, seed = 7): FineInput {
  return { box: { x0: 20, y0: 30, x1: 20 + w, y1: 30 + h }, color: [120, 110, 100], seed, frame: 0, mask, name };
}

function draw(i: FineInput): RecordingCtx {
  const ctx = new RecordingCtx();
  paintArchitecture(ctx as unknown as CanvasRenderingContext2D, i);
  return ctx;
}

describe('archKindOf', () => {
  test.each(NAMES)('maps to %s for %s', (kind, name) => {
    // Arrange
    const expected = kind;

    // Act
    const got = archKindOf(name);

    // Assert
    expect(got).toBe(expected);
  });
});

describe('paintArchitecture', () => {
  test.each(NAMES)('%s (%s) draws within its box', (_kind, name) => {
    // Arrange
    const i = input(name, 300, 220);

    // Act
    const ctx = draw(i);

    // Assert
    const b = ctx.inked();
    const margin = 3;
    expect(ctx.shapes.length).toBeGreaterThan(3);
    expect(b.x0).toBeGreaterThanOrEqual(i.box.x0 - margin);
    expect(b.y0).toBeGreaterThanOrEqual(i.box.y0 - margin);
    expect(b.x1).toBeLessThanOrEqual(i.box.x1 + margin);
    expect(b.y1).toBeLessThanOrEqual(i.box.y1 + margin);
  });

  test.each(NAMES)('%s (%s) lays out near its box before clipping', (_kind, name) => {
    // Arrange
    const i = input(name, 300, 220);

    // Act
    const ctx = draw(i);

    // Assert: raw geometry overshoots by at most 12% (eave tips, ornaments).
    const out = ctx.shapes.filter(({ raw }) => raw.x0 < i.box.x0 - 36 || raw.x1 > i.box.x1 + 36 || raw.y0 < i.box.y0 - 27 || raw.y1 > i.box.y1 + 27);
    expect(out).toEqual([]);
  });

  test.each(NAMES)('%s (%s) is deterministic', (_kind, name) => {
    // Arrange
    const i = input(name, 260, 180, maskOf((x, y) => y >= Math.abs(x - 7.5) * 0.4), 1234);

    // Act
    const a = draw(i).log;
    const b = draw(i).log;

    // Assert
    expect(a.length).toBeGreaterThan(0);
    expect(b).toEqual(a);
  });

  test.each(NAMES)('%s (%s) draws more detail in a big box', (_kind, name) => {
    // Arrange
    const small = input(name, 70, 50);
    const big = input(name, 640, 460);

    // Act
    const few = draw(small).log.length;
    const many = draw(big).log.length;

    // Assert
    expect(many).toBeGreaterThan(few * 1.3);
  });

  test.each(NAMES)('%s (%s) leaves empty mask columns untouched', (_kind, name) => {
    // Arrange: only the right half of the silhouette is occupied.
    const i = input(name, 320, 200, maskOf((x) => x >= 8));
    const half = i.box.x0 + 160;

    // Act
    const ctx = draw(i);

    // Assert
    const b = ctx.inked();
    expect(ctx.shapes.length).toBeGreaterThan(3);
    expect(b.x0).toBeGreaterThanOrEqual(half - 3);
  });

  test('variants differ by seed', () => {
    // Arrange
    const a = input('民居/003_f000.png', 300, 200, undefined, 1);
    const b = input('民居/003_f000.png', 300, 200, undefined, 99);

    // Act
    const la = draw(a).log.join(';');
    const lb = draw(b).log.join(';');

    // Assert
    expect(la).not.toBe(lb);
  });

  test('a diagonal wall follows the mask top line', () => {
    // Arrange: occupied rows start lower on the left than on the right.
    const i = input('城墙/001_f000.png', 320, 320, maskOf((x, y) => y >= 12 - x * 0.7));

    // Act
    const ctx = draw(i);

    // Assert: nothing drawn above the top line near the left edge.
    const leftTop = i.box.y0 + (11 / 16) * 320;
    const leftInk = ctx.shapes.filter(({ clipped: c }) => !isEmpty(c) && c.x1 < i.box.x0 + 30);
    expect(leftInk.length).toBeGreaterThan(0);
    for (const { clipped: c } of leftInk) expect(c.y0).toBeGreaterThanOrEqual(leftTop - 30);
  });

  test('a degenerate box draws nothing', () => {
    // Arrange
    const i = input('民居/001_f000.png', 1, 0);

    // Act
    const ctx = draw(i);

    // Assert
    expect(ctx.log).toEqual([]);
  });
});
