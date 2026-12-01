// Bridges (桥: arched stone with balustrade, or wooden plank), piers (码头)
// and fences / railings (栏杆 栅栏 湖拦) following the silhouette.

import { post } from './parts';
import { clampN, cs, grad, INK, lerp, STONE, TIMBER, tone, type Paint, type Rgba } from './style';
import { band, baseShadow, spans, type YFn } from './wall';

/** A smooth hump through the silhouette's end and centre roof heights. */
function hump(p: Paint): YFn {
  const s = p.sil;
  const w = s.x1 - s.x0;
  const ends = (s.top(s.x0 + w * 0.06) + s.top(s.x1 - w * 0.06)) / 2;
  const peak = Math.min(ends, s.top(s.x0 + w * 0.5), s.top(s.x0 + w * 0.42), s.top(s.x0 + w * 0.58));
  return (x) => {
    const t = (x - s.x0) / Math.max(1, w) - 0.5;
    return peak + (ends - peak) * Math.min(1, 4 * t * t);
  };
}

/** Wood grain: thin wavy strokes inside the band. */
function grain(p: Paint, x0: number, x1: number, top: YFn, bottom: YFn, color: Rgba, step: number): void {
  if (!p.fine) return;
  const { ctx } = p;
  ctx.beginPath();
  for (let f = 0.2; f < 1; f += 0.3) {
    ctx.moveTo(x0, lerp(top(x0), bottom(x0), f));
    for (let x = x0 + step; x <= x1; x += step) ctx.lineTo(x, lerp(top(x), bottom(x), f) + Math.sin(x * 0.4 + f * 9) * 0.5);
  }
  ctx.strokeStyle = cs(color, 0.6, 0.45);
  ctx.lineWidth = 0.7;
  ctx.stroke();
}

/** Balusters with caps and two rails between `top` and `top + h`. */
function balustrade(p: Paint, x0: number, x1: number, top: YFn, h: number, color: Rgba, step: number): void {
  const { ctx } = p;
  band(p, x0, x1, (x) => top(x) + h * 0.12, (x) => top(x) + h * 0.3, cs(color, 1.15));
  band(p, x0, x1, (x) => top(x) + h * 0.72, (x) => top(x) + h * 0.9, cs(color, 0.95));
  const n = Math.max(2, Math.round((x1 - x0) / step));
  const pw = clampN(step * 0.28, 1, 10);
  for (let i = 0; i <= n; i++) {
    const x = lerp(x0 + pw, x1 - pw, i / n);
    post(p, x, top(x) + h * 0.05, top(x) + h, pw, color);
    ctx.beginPath();
    ctx.arc(x, top(x) + h * 0.05, pw * 0.7, 0, Math.PI * 2);
    ctx.fillStyle = cs(color, 1.25);
    ctx.fill();
    ctx.strokeStyle = INK;
    ctx.lineWidth = p.lw * 0.7;
    ctx.stroke();
  }
}

export function paintBridge(p: Paint): void {
  const s = p.sil;
  const W = s.x1 - s.x0;
  const top = hump(p);
  const ground = (x: number) => s.ground(x);
  const H = s.y1 - s.y0;
  const brown = p.hint[0] > p.hint[2] + 0.1;
  const wooden = p.rng.next() < (brown ? 0.75 : 0.25);
  const color = tone(p, wooden ? TIMBER.brown : STONE, 0.2);
  const railH = clampN(H * 0.2, 3, 60);
  const deck = (x: number) => top(x) + railH;
  const { ctx } = p;
  const cx = s.x0 + W / 2;
  if (wooden) {
    const deckH = clampN(H * 0.3, 3, 120);
    const beamH = clampN(H * 0.06, 1.5, 20);
    const under = (x: number) => deck(x) + deckH;
    // Water shadow under the deck, piles, the plank surface and its front beam.
    band(p, s.x0, s.x1, under, ground, grad(ctx, 0, s.y0, 0, s.y1, [[0, 'rgba(20,28,36,0.7)'], [1, 'rgba(40,60,76,0.25)']]), false);
    for (let i = 0; i <= 5; i++) {
      const x = lerp(s.x0 + W * 0.08, s.x1 - W * 0.08, i / 5);
      post(p, x, under(x), ground(x), clampN(W * 0.025, 1.5, 12), [color[0] * 0.7, color[1] * 0.7, color[2] * 0.7, 1]);
    }
    band(p, s.x0, s.x1, deck, under, grad(ctx, s.x0, s.y0, s.x1, s.y1, [[0, cs(color, 1.25)], [1, cs(color, 0.85)]]));
    if (p.fine) {
      ctx.beginPath();
      for (let x = s.x0 + 4; x < s.x1; x += clampN(W / 40, 4, 8)) {
        ctx.moveTo(x, deck(x));
        ctx.lineTo(x - deckH * 0.25, under(x) - beamH);
      }
      ctx.strokeStyle = cs(color, 0.45, 0.65);
      ctx.lineWidth = 0.8;
      ctx.stroke();
      grain(p, s.x0, s.x1, deck, (x) => under(x) - beamH, color, 7);
    }
    band(p, s.x0, s.x1, (x) => under(x) - beamH, under, cs(color, 0.62));
    balustrade(p, s.x0, s.x1, top, railH, color, clampN(W / 8, 8, 60));
    return;
  }
  // Stone face with an arch over its water shadow.
  for (const [x0, x1] of spans(p)) band(p, x0, x1, deck, ground, grad(ctx, x0, s.y0, x1, s.y1, [[0, cs(color, 1.12)], [0.6, cs(color, 0.92)], [1, cs(color, 0.68)]]));
  const aw = W * 0.5;
  const base = ground(cx);
  const ah = Math.max(2, Math.min(aw * 0.5, (base - deck(cx)) * 0.72));
  ctx.beginPath();
  ctx.ellipse(cx, base, aw / 2, ah, 0, Math.PI, 0);
  ctx.closePath();
  ctx.fillStyle = grad(ctx, cx, base - ah, cx, base, [[0, 'rgba(18,24,34,0.95)'], [0.7, 'rgba(40,62,80,0.8)'], [1, 'rgba(70,100,120,0.5)']]);
  ctx.fill();
  // Voussoir ring.
  ctx.beginPath();
  ctx.ellipse(cx, base, aw / 2 + 0.5, ah + 0.5, 0, Math.PI, 0);
  ctx.strokeStyle = cs(color, 1.3);
  ctx.lineWidth = clampN(ah * 0.14, 1.2, 14);
  ctx.stroke();
  if (p.fine && ah > 10) {
    const n = Math.min(40, Math.round(ah / 2.5));
    const ring = clampN(ah * 0.14, 1.2, 14);
    ctx.beginPath();
    for (let i = 1; i < n; i++) {
      const a = Math.PI + (Math.PI * i) / n;
      const ex = Math.cos(a);
      const ey = Math.sin(a);
      ctx.moveTo(cx + ex * (aw / 2 - ring * 0.5), base + ey * (ah - ring * 0.5));
      ctx.lineTo(cx + ex * (aw / 2 + ring * 0.6), base + ey * (ah + ring * 0.6));
    }
    ctx.strokeStyle = INK;
    ctx.lineWidth = 0.7;
    ctx.stroke();
    // Ripple highlights in the shadow.
    ctx.beginPath();
    for (let j = 1; j <= 3; j++) {
      const y = base - ah * 0.08 * j;
      ctx.moveTo(cx - aw * 0.25 + j * 3, y);
      ctx.lineTo(cx + aw * 0.12 - j * 2, y);
    }
    ctx.strokeStyle = 'rgba(200,226,236,0.35)';
    ctx.stroke();
  }
  balustrade(p, s.x0, s.x1, top, railH, tone(p, [0.86, 0.84, 0.8, 1], 0.15), clampN(W / 10, 8, 50));
  baseShadow(p, s.x0, s.x1, ground, clampN(H * 0.08, 2, 12));
}

export function paintPier(p: Paint, name: string): void {
  const s = p.sil;
  const top = (x: number) => s.top(x);
  const ground = (x: number) => s.ground(x);
  const H = s.y1 - s.y0;
  const W = s.x1 - s.x0;
  const stone = /栏杆|湖拦/.test(name) && p.rng.next() < 0.5;
  const color = tone(p, stone ? [0.82, 0.8, 0.74, 1] : TIMBER.brown, 0.25);
  const { ctx } = p;
  if (/码头/.test(name)) {
    const front = clampN(H * 0.18, 2, 26);
    for (const [x0, x1] of spans(p)) {
      for (let x = x0 + W * 0.04; x < x1; x += clampN(W / 6, 10, 90)) post(p, x, ground(x) - front, ground(x), clampN(W * 0.02, 1.5, 10), [color[0] * 0.6, color[1] * 0.6, color[2] * 0.6, 1]);
      band(p, x0, x1, top, (x) => ground(x) - front, grad(ctx, x0, s.y0, x1, s.y1, [[0, cs(color, 1.2)], [1, cs(color, 0.85)]]));
      // Planks across the deck.
      if (p.fine) {
        const step = clampN(H / 12, 4, 9);
        ctx.beginPath();
        for (let f = step; f < H; f += step) {
          ctx.moveTo(x0, Math.min(top(x0) + f, ground(x0) - front));
          for (let x = x0; x <= x1; x += 8) ctx.lineTo(x, Math.min(top(x) + f, ground(x) - front));
        }
        ctx.strokeStyle = cs(color, 0.5, 0.6);
        ctx.lineWidth = 0.8;
        ctx.stroke();
      }
      band(p, x0, x1, (x) => ground(x) - front, (x) => ground(x) - front * 0.55, cs(color, 0.75));
      grain(p, x0, x1, top, (x) => ground(x) - front, color, 7);
      baseShadow(p, x0, x1, ground, front * 0.8);
    }
    return;
  }
  const pickets = /栅栏/.test(name);
  const step = clampN(H * (pickets ? 0.22 : 0.4), 4, 60);
  for (const [x0, x1] of spans(p)) {
    const h = (x: number) => ground(x) - top(x);
    const pw = clampN(step * (pickets ? 0.55 : 0.3), 1.2, 14);
    for (let x = x0 + pw; x < x1 - pw * 0.5; x += step) {
      const y0 = top(x) + (pickets ? pw * 0.6 : 0);
      post(p, x, y0, ground(x), pw, color);
      ctx.beginPath();
      if (pickets) {
        ctx.moveTo(x - pw / 2, y0);
        ctx.lineTo(x, top(x));
        ctx.lineTo(x + pw / 2, y0);
        ctx.closePath();
      } else {
        ctx.arc(x, top(x) + pw * 0.4, pw * 0.65, 0, Math.PI * 2);
      }
      ctx.fillStyle = cs(color, 1.25);
      ctx.fill();
      ctx.strokeStyle = INK;
      ctx.lineWidth = p.lw * 0.7;
      ctx.stroke();
    }
    band(p, x0, x1, (x) => top(x) + h(x) * 0.25, (x) => top(x) + h(x) * 0.36, cs(color, 1.1));
    band(p, x0, x1, (x) => top(x) + h(x) * 0.66, (x) => top(x) + h(x) * 0.77, cs(color, 0.95));
    grain(p, x0, x1, (x) => top(x) + h(x) * 0.25, (x) => top(x) + h(x) * 0.36, color, 6);
    baseShadow(p, x0, x1, ground, clampN(H * 0.1, 1.5, 8));
  }
}
