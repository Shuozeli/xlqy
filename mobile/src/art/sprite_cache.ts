// An LRU of pre-rendered sprites, budgeted in bytes (4 bytes per pixel).
// Drawing is the expensive part; the renderer blits cached canvases.

import type { Ctx2D } from './paint';

/** What the cache stores: an `OffscreenCanvas`, `HTMLCanvasElement` or a test fake. */
export interface CanvasLike {
  width: number;
  height: number;
}

/** Make a `w` x `h` canvas and its 2D context. */
export type CanvasFactory<C extends CanvasLike> = (w: number, h: number) => { canvas: C; ctx: Ctx2D };

export type DrawFn = (ctx: Ctx2D, w: number, h: number) => void;

export const DEFAULT_BUDGET = 48 * 1024 * 1024;

/** `OffscreenCanvas` where available, else a detached `<canvas>`. */
export function browserFactory(w: number, h: number): { canvas: OffscreenCanvas | HTMLCanvasElement; ctx: Ctx2D } {
  if (typeof OffscreenCanvas !== 'undefined') {
    const canvas = new OffscreenCanvas(w, h);
    const ctx = canvas.getContext('2d');
    if (ctx) return { canvas, ctx };
  }
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('2d canvas unavailable');
  return { canvas, ctx };
}

interface Entry<C> {
  canvas: C;
  bytes: number;
}

export class SpriteCache<C extends CanvasLike = OffscreenCanvas | HTMLCanvasElement> {
  private readonly entries = new Map<string, Entry<C>>();
  private used = 0;
  readonly budget: number;
  private readonly factory: CanvasFactory<C>;

  constructor(options: { budgetBytes?: number; factory?: CanvasFactory<C> } = {}) {
    this.budget = Math.max(0, options.budgetBytes ?? DEFAULT_BUDGET);
    this.factory = options.factory ?? (browserFactory as unknown as CanvasFactory<C>);
  }

  /** Bytes held by cached sprites. */
  get bytes(): number {
    return this.used;
  }

  get size(): number {
    return this.entries.size;
  }

  has(key: string): boolean {
    return this.entries.has(key);
  }

  /**
   * The sprite for `key`, drawing it with `draw` on a miss. A hit makes the
   * entry most recent; a miss evicts least-recent entries to fit the budget.
   * A sprite larger than the whole budget is drawn and returned uncached.
   */
  get(key: string, w: number, h: number, draw: DrawFn): C {
    const hit = this.entries.get(key);
    if (hit) {
      this.entries.delete(key);
      this.entries.set(key, hit);
      return hit.canvas;
    }
    const cw = Math.max(1, Math.ceil(w));
    const ch = Math.max(1, Math.ceil(h));
    const { canvas, ctx } = this.factory(cw, ch);
    draw(ctx, cw, ch);
    const bytes = cw * ch * 4;
    if (bytes > this.budget) return canvas;
    this.evictTo(this.budget - bytes);
    this.entries.set(key, { canvas, bytes });
    this.used += bytes;
    return canvas;
  }

  /** Drop least-recent entries until at most `limit` bytes remain. */
  private evictTo(limit: number): void {
    for (const [key, entry] of this.entries) {
      if (this.used <= limit) return;
      this.entries.delete(key);
      this.used -= entry.bytes;
    }
  }

  delete(key: string): void {
    const entry = this.entries.get(key);
    if (!entry) return;
    this.entries.delete(key);
    this.used -= entry.bytes;
  }

  clear(): void {
    this.entries.clear();
    this.used = 0;
  }
}
