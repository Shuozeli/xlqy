// 过关特效 overlay: a new celebration seq plays fireworks and a banner for
// the show's duration; the seq already there when the world mounts does not.
// happy-dom has no 2D canvas context, so the painter draws nothing here and
// these tests cover the triggering, the review hooks and the reduced-motion
// fallback (the particles are covered by fireworks_sim.test.ts).

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { render } from 'preact';
import { act } from 'preact/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Fireworks } from '../../src/ui/world/Fireworks';
import { celebration } from './fake_driver';

let root: HTMLDivElement;

beforeEach(() => {
  vi.useFakeTimers();
  root = document.createElement('div');
  document.body.appendChild(root);
});

afterEach(() => {
  act(() => render(null, root));
  root.remove();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const mount = (view: ReturnType<typeof celebration> | undefined) =>
  act(() => render(<Fireworks celebration={view} />, root));
const overlay = () => {
  const el = root.querySelector<HTMLElement>('[data-fx="fireworks"]');
  if (!el) throw new Error('no fireworks overlay');
  return el;
};
const advance = (ms: number) =>
  act(() => {
    vi.advanceTimersByTime(ms);
  });
const reduceMotion = (reduce: boolean) =>
  vi.spyOn(window, 'matchMedia').mockImplementation(
    (query: string) => ({ matches: reduce && query.includes('reduce'), media: query }) as MediaQueryList,
  );

describe('fireworks overlay', () => {
  it('starts with fireworks and the banner when the seq changes', () => {
    // Arrange
    reduceMotion(false);
    mount(celebration({ seq: 0, title: '' }));

    // Act
    mount(celebration({ seq: 1 }));

    // Assert
    const fx = overlay();
    expect(fx.getAttribute('data-playing')).toBe('true');
    expect(fx.getAttribute('data-title')).toBe('通过第2个检查点（2/4）');
    expect(fx.querySelector('canvas[data-fx-canvas]')).not.toBeNull();
    expect(fx.querySelector('[data-fx-banner]')?.textContent).toBe('通过第2个检查点（2/4）');
    expect(fx.querySelector('[data-fx-banner]')?.classList.contains('finale')).toBe(false);
  });

  it('does not play the seq that was already there on mount', () => {
    // Arrange
    const old = celebration({ seq: 3 });

    // Act
    mount(old);

    // Assert
    const fx = overlay();
    expect(fx.getAttribute('data-playing')).toBe('false');
    expect(fx.querySelector('canvas')).toBeNull();
    expect(fx.querySelector('[data-fx-banner]')).toBeNull();
  });

  it('does not play a re-render with the same seq', () => {
    // Arrange
    mount(celebration({ seq: 3 }));

    // Act
    mount(celebration({ seq: 3, title: '另一个标题' }));

    // Assert
    expect(overlay().getAttribute('data-playing')).toBe('false');
  });

  it('stops after the duration', () => {
    // Arrange
    reduceMotion(false);
    mount(undefined);
    mount(celebration({ seq: 1 }));
    advance(2_599);
    const before = overlay().getAttribute('data-playing');

    // Act
    advance(1);

    // Assert
    const fx = overlay();
    expect(before).toBe('true');
    expect(fx.getAttribute('data-playing')).toBe('false');
    expect(fx.querySelector('canvas')).toBeNull();
    expect(fx.querySelector('[data-fx-banner]')).toBeNull();
  });

  it('restarts the show on a new seq', () => {
    // Arrange
    reduceMotion(false);
    mount(celebration({ seq: 1 }));
    mount(celebration({ seq: 2 }));
    advance(2_000);

    // Act
    mount(celebration({ seq: 3, stage: 4, finished: true, title: '御风台通关！评分S' }));
    advance(2_000);

    // Assert
    const fx = overlay();
    expect(fx.getAttribute('data-playing')).toBe('true');
    expect(fx.getAttribute('data-title')).toBe('御风台通关！评分S');
    expect(fx.querySelector('[data-fx-banner]')?.classList.contains('finale')).toBe(true);
  });

  it('shows only the banner and one soft glow under reduced motion', () => {
    // Arrange
    reduceMotion(true);
    mount(celebration({ seq: 4 }));

    // Act
    mount(celebration({ seq: 5 }));

    // Assert
    const fx = overlay();
    expect(fx.getAttribute('data-playing')).toBe('true');
    expect(fx.querySelector('canvas')).toBeNull();
    expect(fx.querySelector('[data-fx-banner]')?.textContent).toBe('通过第2个检查点（2/4）');
    expect(fx.querySelectorAll('[data-fx-glow]')).toHaveLength(1);
  });

  it('sits between the world overlay and the HUD and never takes a touch', () => {
    // Arrange
    const css = readFileSync(resolve(import.meta.dirname, '../../src/ui/touch.css'), 'utf8');
    const rule = (selector: string) => css.match(new RegExp(`^${selector.replace(/\./g, '\\.')} \\{([^}]*)\\}`, 'm'))?.[1] ?? '';

    // Act
    const [fx, overlayCanvas, hud] = ['.fx-fireworks', '.world canvas.world-overlay', '.hud.touch'].map(rule);

    // Assert
    expect(fx).toContain('pointer-events: none');
    expect(overlayCanvas).toContain('z-index: 1');
    expect(fx).toContain('z-index: 1');
    expect(hud).toContain('z-index: 2');
  });
});

/** A recording 2D context: the painter's draws and the state each was made in. */
class RecordingCtx {
  globalAlpha = 1;
  globalCompositeOperation = 'source-over';
  fillStyle: unknown = '#000';
  transform: number[] = [1, 0, 0, 1, 0, 0];
  readonly draws: { op: string; alpha: number; scale: number }[] = [];
  setTransform(...m: number[]) {
    this.transform = m;
  }
  clearRect() {}
  fillRect() {}
  createRadialGradient() {
    return { addColorStop() {} };
  }
  drawImage() {
    this.draws.push({ op: this.globalCompositeOperation, alpha: this.globalAlpha, scale: this.transform[0] });
  }
}

describe('fireworks painter', () => {
  let ctx: RecordingCtx;

  beforeEach(() => {
    vi.useRealTimers();
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'requestAnimationFrame', 'cancelAnimationFrame', 'performance'] });
    ctx = new RecordingCtx();
    reduceMotion(false);
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation((() => ctx) as never);
    vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(915);
    vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(412);
    vi.spyOn(window, 'devicePixelRatio', 'get').mockReturnValue(3);
  });

  /** Mount, then start a show (seq 0 -> 1). */
  const start = () => {
    mount(celebration({ seq: 0, title: '' }));
    mount(celebration({ seq: 1 }));
  };

  it('paints additive glow sprites at a pixel ratio capped at 2', () => {
    // Arrange
    start();

    // Act
    advance(1_400);

    // Assert
    const canvas = root.querySelector<HTMLCanvasElement>('canvas[data-fx-canvas]');
    expect(canvas?.width).toBe(915 * 2);
    expect(canvas?.height).toBe(412 * 2);
    expect(ctx.draws.length).toBeGreaterThan(100);
    expect(new Set(ctx.draws.map((d) => d.op))).toEqual(new Set(['lighter']));
    expect(new Set(ctx.draws.map((d) => d.scale))).toEqual(new Set([2]));
  });

  it('stops its animation loop when the show ends', () => {
    // Arrange
    start();
    advance(2_600);
    const drawn = ctx.draws.length;

    // Act
    advance(1_000);

    // Assert
    expect(drawn).toBeGreaterThan(0);
    expect(ctx.draws.length).toBe(drawn);
    expect(vi.getTimerCount()).toBe(0);
    expect(root.querySelector('canvas')).toBeNull();
  });
});
