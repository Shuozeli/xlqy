// Measurement hooks of the in-world screen on `window.__xlqy`, read by the
// browser and device E2E scripts over CDP (docs/mobile-redesign.md §6.7):
// rAF frame intervals, render JS time, long tasks, renderer and page-cache
// counters, and the facade driver. Bounded buffers; nothing is sent anywhere.

import { ScreenView } from '../generated/facade/xlqy_web_facade.js';
import type { FacadeFrameSource } from '../render/facade_source';
import type { WorldOverlay } from '../render/overlay';
import type { WorldRenderer } from '../render/world_renderer';
import type { GameDriver } from './driver';

/** Samples kept per buffer (about 5.5 min of frames at 60 fps). */
const LIMIT = 20_000;

export interface Perf {
  frames: number[];
  renderMs: number[];
  long: number[];
  reset(): void;
}

function bounded(list: number[], value: number): void {
  if (list.length >= LIMIT) list.splice(0, list.length - LIMIT + 1);
  list.push(value);
}

export function installPerf(driver: GameDriver, renderer: WorldRenderer, frames: FacadeFrameSource, overlay: WorldOverlay): Perf {
  const perf: Perf = {
    frames: [],
    renderMs: [],
    long: [],
    reset() {
      this.frames = [];
      this.renderMs = [];
      this.long = [];
    },
  };
  let last = 0;
  const draw = renderer.onFrame;
  renderer.onFrame = (now) => {
    draw?.(now);
    if (last) bounded(perf.frames, now - last);
    last = now;
    bounded(perf.renderMs, renderer.counters.renderMs);
  };
  try {
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) bounded(perf.long, e.duration);
    }).observe({ type: 'longtask', buffered: true });
  } catch {
    // long tasks unsupported
  }
  Object.assign(window, {
    __xlqy: {
      driver,
      renderer,
      frames,
      perf,
      inWorld: () => driver.snapshot.view.screen === ScreenView.InWorld && Boolean(driver.snapshot.scene),
      stats: () => ({
        counters: { ...renderer.counters },
        pages: { ...renderer.pages.stats },
        ground: { ...renderer.ground.stats },
        camera: { ...renderer.camera },
        labels: overlay.labelCount,
        missing: [...frames.missing].slice(0, 40),
      }),
    },
  });
  return perf;
}
