// 过关特效: fireworks and a banner when a dungeon stage is cleared (a 通天塔
// floor, a 灵兽谷 wave, a 御风台 checkpoint; bigger for the whole run). The
// server sends S2cStageCleared; the facade counts them as
// `view.play.celebration.seq`, and a change of `seq` plays the show once for
// `duration_ms`. A `seq` already there when the world mounts does not play.
//
// The overlay is its own full-screen layer between the world canvases and
// the HUD (touch.css `.fx-fireworks`), with `pointer-events: none` so taps
// still reach the world. Its canvas exists only while a show plays and the
// rAF loop stops at the end. The particles come from fireworks_sim.ts (pure,
// seeded); this file only paints them, as additive glow sprites at
// devicePixelRatio (capped at 2). prefers-reduced-motion shows the banner
// with one soft glow and no particles.

import { useEffect, useRef, useState } from 'preact/hooks';
import type { CelebrationView } from '../../generated/facade/xlqy_web_facade.js';
import { PALETTE, planShow, visitShow, type ShowPlan } from './fireworks_sim';

/** The fields of the facade's CelebrationView the overlay reads. */
export type CelebrationLike = Pick<CelebrationView, 'seq' | 'activity' | 'stage' | 'stages' | 'finished' | 'title' | 'duration_ms'>;

const DPR_CAP = 2;
/** Glow sprite size (px); sprites are scaled to each particle. */
const SPRITE_PX = 64;

interface Show {
  seq: number;
  title: string;
  finished: boolean;
  durationMs: number;
  reduced: boolean;
  plan: ShowPlan;
}

export function prefersReducedMotion(): boolean {
  try {
    return typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  } catch {
    return false;
  }
}

export function Fireworks({ celebration }: { celebration?: CelebrationLike }) {
  const seq = celebration?.seq ?? 0;
  // The seq at mount is history: only a later change plays.
  const seen = useRef(seq);
  const [show, setShow] = useState<Show | null>(null);
  const [playing, setPlaying] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    if (seq === seen.current) return;
    seen.current = seq;
    if (seq === 0 || !celebration) return;
    const event = {
      activity: celebration.activity,
      stage: celebration.stage,
      finished: celebration.finished,
      duration_ms: celebration.duration_ms,
    };
    setShow({
      seq,
      title: celebration.title,
      finished: celebration.finished,
      durationMs: celebration.duration_ms,
      reduced: prefersReducedMotion(),
      plan: planShow(event),
    });
    setPlaying(true);
  }, [seq]);

  // The show ends after its duration; a newer show restarts the clock.
  useEffect(() => {
    if (!show) return;
    const timer = setTimeout(() => setPlaying(false), show.durationMs);
    return () => clearTimeout(timer);
  }, [show]);

  // Particles: one rAF loop per show, stopped at the end or on a restart.
  useEffect(() => {
    if (!show || !playing || show.reduced || !canvas.current) return;
    const painter = FireworksPainter.create(canvas.current);
    if (!painter) return;
    const start = performance.now();
    let frame = 0;
    const step = (now: number) => {
      // A frame's timestamp may precede the start by a little.
      const elapsed = Math.max(0, now - start);
      if (elapsed >= show.plan.durationMs) {
        painter.clear();
        return;
      }
      painter.draw(show.plan, elapsed);
      frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => {
      cancelAnimationFrame(frame);
      painter.dispose();
    };
  }, [show, playing]);

  const active = playing && show;
  return (
    <div
      class="fx-fireworks"
      data-fx="fireworks"
      data-playing={active ? 'true' : 'false'}
      data-title={show?.title ?? ''}
      aria-live="polite"
    >
      {active && !show.reduced && <canvas ref={canvas} class="fx-canvas" data-fx-canvas />}
      {active && (
        <div
          key={show.seq}
          class={show.finished ? 'fx-banner finale' : 'fx-banner'}
          data-fx-banner
          style={{ '--fx-ms': `${show.durationMs}ms` }}
        >
          {show.reduced && <i class="fx-glow" data-fx-glow />}
          <span class="fx-ribbon">{show.title}</span>
        </div>
      )}
    </div>
  );
}

/** Paints visited particles as additive glow sprites (one per palette colour). */
class FireworksPainter {
  /** CSS size, measured at the start and after a resize (not per frame: no forced layout). */
  private w = 0;
  private h = 0;
  private readonly measure = () => {
    this.w = this.canvas.clientWidth;
    this.h = this.canvas.clientHeight;
  };

  private constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly ctx: CanvasRenderingContext2D,
    private readonly sprites: HTMLCanvasElement[],
  ) {
    this.measure();
    window.addEventListener('resize', this.measure);
  }

  /** `null` without a 2D context (e.g. a DOM without canvas support): nothing is drawn. */
  static create(canvas: HTMLCanvasElement): FireworksPainter | null {
    const ctx = canvas.getContext('2d');
    if (!ctx) return null;
    const sprites: HTMLCanvasElement[] = [];
    for (const colour of PALETTE) {
      const sprite = document.createElement('canvas');
      sprite.width = sprite.height = SPRITE_PX;
      const g = sprite.getContext('2d');
      if (!g) return null;
      const half = SPRITE_PX / 2;
      const grad = g.createRadialGradient(half, half, 0, half, half, half);
      // Bright white core, the colour around it, then a soft glow.
      grad.addColorStop(0, 'rgba(255,255,255,1)');
      grad.addColorStop(0.16, colour);
      grad.addColorStop(0.4, `${colour}66`);
      grad.addColorStop(1, `${colour}00`);
      g.fillStyle = grad;
      g.fillRect(0, 0, SPRITE_PX, SPRITE_PX);
      sprites.push(sprite);
    }
    return new FireworksPainter(canvas, ctx, sprites);
  }

  draw(plan: ShowPlan, elapsedMs: number): void {
    const { canvas, ctx, sprites } = this;
    const dpr = Math.min(DPR_CAP, window.devicePixelRatio || 1);
    const { w, h } = this;
    const pw = Math.round(w * dpr);
    const ph = Math.round(h * dpr);
    if (canvas.width !== pw || canvas.height !== ph) {
      canvas.width = pw;
      canvas.height = ph;
    }
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
    ctx.clearRect(0, 0, pw, ph);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.globalCompositeOperation = 'lighter';
    visitShow(plan, elapsedMs, w, h, (_kind, x, y, r, alpha, colour) => {
      ctx.globalAlpha = alpha;
      ctx.drawImage(sprites[colour], x - r, y - r, r * 2, r * 2);
    });
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  }

  clear(): void {
    this.ctx.setTransform(1, 0, 0, 1, 0, 0);
    this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
  }

  dispose(): void {
    window.removeEventListener('resize', this.measure);
    this.clear();
  }
}
