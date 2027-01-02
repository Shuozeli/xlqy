// A recording stand-in for CanvasRenderingContext2D (happy-dom has no canvas):
// it counts fills/strokes and tracks the bounding box of everything drawn.

import type { Ctx2D, ImageDataLike, PixelCtx } from '../../src/art/paint';

export interface Bounds {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export interface Shape {
  kind: 'fill' | 'stroke';
  style: string;
  bounds: Bounds;
}

const empty = (): Bounds => ({ x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity });

export class MockCtx implements Ctx2D, PixelCtx {
  fillStyle: string | CanvasGradient | CanvasPattern = '#000';
  strokeStyle: string | CanvasGradient | CanvasPattern = '#000';
  lineWidth = 1;
  readonly shapes: Shape[] = [];
  readonly images: { image: ImageDataLike; x: number; y: number }[] = [];
  private path = empty();

  private add(x0: number, y0: number, x1: number, y1: number): void {
    const p = this.path;
    p.x0 = Math.min(p.x0, x0);
    p.y0 = Math.min(p.y0, y0);
    p.x1 = Math.max(p.x1, x1);
    p.y1 = Math.max(p.y1, y1);
  }

  beginPath(): void {
    this.path = empty();
  }
  closePath(): void {}
  moveTo(x: number, y: number): void {
    this.add(x, y, x, y);
  }
  lineTo(x: number, y: number): void {
    this.add(x, y, x, y);
  }
  arc(x: number, y: number, r: number): void {
    this.add(x - r, y - r, x + r, y + r);
  }
  ellipse(x: number, y: number, rx: number, ry: number): void {
    this.add(x - rx, y - ry, x + rx, y + ry);
  }
  fill(): void {
    this.shapes.push({ kind: 'fill', style: String(this.fillStyle), bounds: { ...this.path } });
  }
  stroke(): void {
    const h = this.lineWidth / 2;
    const p = this.path;
    this.shapes.push({ kind: 'stroke', style: String(this.strokeStyle), bounds: { x0: p.x0 - h, y0: p.y0 - h, x1: p.x1 + h, y1: p.y1 + h } });
  }
  createImageData(w: number, h: number): ImageDataLike {
    return { data: new Uint8ClampedArray(w * h * 4), width: w, height: h };
  }
  putImageData(image: ImageDataLike, x: number, y: number): void {
    this.images.push({ image, x, y });
  }

  /** Union of every shape's bounds. */
  bounds(): Bounds {
    const b = empty();
    for (const s of this.shapes) {
      b.x0 = Math.min(b.x0, s.bounds.x0);
      b.y0 = Math.min(b.y0, s.bounds.y0);
      b.x1 = Math.max(b.x1, s.bounds.x1);
      b.y1 = Math.max(b.y1, s.bounds.y1);
    }
    return b;
  }

  /** Bounds-area-weighted mean x of the drawn shapes ("ink" centroid). */
  centroidX(): number {
    let sum = 0;
    let weighted = 0;
    for (const { bounds: b } of this.shapes) {
      const area = Math.max(0, b.x1 - b.x0) * Math.max(0, b.y1 - b.y0);
      sum += area;
      weighted += area * (b.x0 + b.x1) * 0.5;
    }
    return weighted / Math.max(sum, 1e-9);
  }
}
