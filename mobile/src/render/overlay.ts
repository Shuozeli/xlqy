// The world overlay: names, HP bars, the locked-target ring and the tap
// marker, drawn on a 2D canvas over the WebGL world with the renderer's
// camera (docs/mobile-redesign.md §8.5 item 5). Name labels are rendered
// once into small cached bitmaps; a frame is a few dozen drawImage and
// fillRect calls, no per-frame text layout.

import type { Actor } from './frame_source';

export interface Camera {
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
  /** CSS px per world px. */
  readonly scale: number;
}

export interface OverlayState {
  /** The locked target's entity id (empty: none). */
  lockedTarget: string;
  /** The NPC the 对话 button talks to (empty: none). */
  talkTarget: string;
  /** A tap destination to mark briefly (world px), with the time it was set. */
  marker: { x: number; y: number; at: number } | null;
}

interface Label {
  canvas: HTMLCanvasElement;
  /** CSS px. */
  w: number;
  h: number;
}

const LABEL_FONT = 12;
const LABEL_LIMIT = 400;
const MARKER_MS = 700;
const HP_W = 40;
const HP_H = 4;

/** Name colour by what the entity is (source name colours: NPC green, monster white, boss orange). */
export function nameColor(a: Pick<Actor, 'kind' | 'tap'>): string {
  if (a.kind === 'npc' || a.tap === 'talk') return '#8ee88e';
  if (a.tap === 'pickup' || a.kind === 'item' || a.kind === 'floor_item') return '#ffd75e';
  if (/player/i.test(a.kind)) return '#a8d4ff';
  if (/boss/i.test(a.kind)) return '#ff9a3c';
  return '#f2f2f2';
}

export class WorldOverlay {
  private readonly ctx: CanvasRenderingContext2D;
  private readonly labels = new Map<string, Label>();
  private dpr = 1;

  constructor(private readonly canvas: HTMLCanvasElement, private readonly dprCap = 2) {
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('2D canvas unavailable');
    this.ctx = ctx;
  }

  private label(text: string, color: string): Label {
    const id = `${color}|${text}`;
    let label = this.labels.get(id);
    if (label) {
      // Refresh recency (Map keeps insertion order).
      this.labels.delete(id);
      this.labels.set(id, label);
      return label;
    }
    const canvas = document.createElement('canvas');
    const ctx = canvas.getContext('2d')!;
    const font = `${LABEL_FONT}px system-ui, "Noto Sans CJK SC", sans-serif`;
    ctx.font = font;
    const w = Math.ceil(ctx.measureText(text).width) + 6;
    const h = LABEL_FONT + 6;
    canvas.width = Math.ceil(w * this.dpr);
    canvas.height = Math.ceil(h * this.dpr);
    ctx.scale(this.dpr, this.dpr);
    ctx.font = font;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.lineJoin = 'round';
    ctx.lineWidth = 3;
    ctx.strokeStyle = 'rgba(0,0,0,0.85)';
    ctx.strokeText(text, w / 2, h / 2);
    ctx.fillStyle = color;
    ctx.fillText(text, w / 2, h / 2);
    label = { canvas, w, h };
    this.labels.set(id, label);
    if (this.labels.size > LABEL_LIMIT) {
      const oldest = this.labels.keys().next().value;
      if (oldest !== undefined) this.labels.delete(oldest);
    }
    return label;
  }

  /** Clear and draw one frame. */
  draw(camera: Camera, actors: readonly Actor[], state: OverlayState, now: number): void {
    const dpr = Math.min(this.dprCap, window.devicePixelRatio || 1);
    if (dpr !== this.dpr) {
      this.dpr = dpr;
      this.labels.clear();
    }
    const cssW = this.canvas.clientWidth;
    const cssH = this.canvas.clientHeight;
    const w = Math.max(1, Math.round(cssW * dpr));
    const h = Math.max(1, Math.round(cssH * dpr));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
    const ctx = this.ctx;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
    if (camera.scale <= 0) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const sx = (x: number) => (x - camera.x) * camera.scale;
    const sy = (y: number) => (y - camera.y) * camera.scale;

    if (state.marker && now - state.marker.at < MARKER_MS) {
      const t = (now - state.marker.at) / MARKER_MS;
      ctx.globalAlpha = 1 - t;
      ctx.strokeStyle = '#ffe08a';
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.ellipse(sx(state.marker.x), sy(state.marker.y), 10 + 10 * t, 5 + 5 * t, 0, 0, Math.PI * 2);
      ctx.stroke();
      ctx.globalAlpha = 1;
    }

    for (const a of actors) {
      const x = sx(a.x);
      const y = sy(a.y);
      if (x < -80 || x > cssW + 80 || y < -40 || y > cssH + 160) continue;
      const locked = state.lockedTarget !== '' && a.id === state.lockedTarget;
      if (state.talkTarget !== '' && a.id === state.talkTarget) {
        ctx.strokeStyle = 'rgba(255, 215, 94, 0.95)';
        ctx.lineWidth = 2;
        ctx.setLineDash([6, 4]);
        ctx.beginPath();
        ctx.ellipse(x, y, 30 * camera.scale + 6, 14 * camera.scale + 3, 0, 0, Math.PI * 2);
        ctx.stroke();
        ctx.setLineDash([]);
      }
      if (locked) {
        const pulse = 0.75 + 0.25 * Math.sin(now / 160);
        ctx.strokeStyle = `rgba(255, 92, 72, ${pulse})`;
        ctx.lineWidth = 2.5;
        ctx.beginPath();
        ctx.ellipse(x, y, 30 * camera.scale + 6, 14 * camera.scale + 3, 0, 0, Math.PI * 2);
        ctx.stroke();
      }
      const top = Number.isFinite(a.top) ? sy(a.top) : y - 90 * camera.scale;
      let lineY = top - 4;
      const showHp = a.hpMax > 0 && (a.tap === 'attack' || locked || a.kind === 'hero');
      if (showHp) {
        const ratio = Math.max(0, Math.min(1, a.hp / a.hpMax));
        const bx = Math.round(x - HP_W / 2);
        const by = Math.round(lineY - HP_H);
        ctx.fillStyle = 'rgba(0,0,0,0.65)';
        ctx.fillRect(bx - 1, by - 1, HP_W + 2, HP_H + 2);
        ctx.fillStyle = a.kind === 'hero' ? '#5fd36a' : ratio > 0.3 ? '#e2483d' : '#ff7a3c';
        ctx.fillRect(bx, by, Math.round(HP_W * ratio), HP_H);
        lineY = by - 2;
      }
      if (a.name) {
        const label = this.label(a.name, nameColor(a));
        ctx.drawImage(label.canvas, Math.round(x - label.w / 2), Math.round(lineY - label.h), label.w, label.h);
      }
    }
  }

  /** Cached label bitmaps (diagnostics). */
  get labelCount(): number {
    return this.labels.size;
  }
}

/**
 * The tappable actor under a world point, front-most first: inside the drawn
 * sprite's column (or a 48 px disc around the feet when nothing was drawn).
 */
export function pickActor(actors: readonly Actor[], wx: number, wy: number): Actor | null {
  let best: Actor | null = null;
  for (const a of actors) {
    if (!a.tap || a.kind === 'hero') continue;
    const top = Number.isFinite(a.top) ? Math.min(a.top, a.y - 40) : a.y - 90;
    const inColumn = Math.abs(wx - a.x) <= 42 && wy >= top - 10 && wy <= a.y + 24;
    const nearFeet = Math.hypot(wx - a.x, (wy - a.y) * 2) <= 56;
    if (!inColumn && !nearFeet) continue;
    if (!best || a.y > best.y) best = a;
  }
  return best;
}
