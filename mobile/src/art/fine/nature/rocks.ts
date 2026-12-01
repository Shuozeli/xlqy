// Rocks (faceted planes lit from the upper left, crevices, moss), cliffs and
// hills (layered strata, grassy caps) and cave mouths (dark gradient arch).

import { alpha, css, hsv, mix, shade, type Rgba } from '../../color';
import { Rng } from '../../noise';
import type { FineInput } from '../types';
import {
  boxH, boxW, budget, clamp, clipSilhouette, fillCss, groundShadow, hinted, loopArea, loopBounds,
  silhouetteLoops, strokeCss, topAt, TAU, tracePath, type Ctx, type Loop, type Pt,
} from './shape';

export function paintRock(ctx: Ctx, input: FineInput): void {
  const loops = silhouetteLoops(input.mask, input.box);
  if (!loops.length) return;
  if (/悬崖|山体|石壁|丘陵|洞/.test(input.name)) {
    paintCliff(ctx, input, loops);
    if (/洞/.test(input.name)) caveMouth(ctx, input);
    return;
  }
  const rng = new Rng(input.seed ^ 0x5701);
  const stone = hinted([0.56, 0.55, 0.52, 1], input.color, 0.45);
  for (const loop of loops) {
    const bb = loopBounds(loop);
    groundShadow(ctx, (bb.x0 + bb.x1) / 2 + (bb.x1 - bb.x0) * 0.06, Math.min(bb.y1, input.box.y1) - (bb.y1 - bb.y0) * 0.06, (bb.x1 - bb.x0) * 0.55, (bb.y1 - bb.y0) * 0.12, 0.28);
  }
  ctx.save();
  clipSilhouette(ctx, input, loops);
  for (const loop of loops) if (loopArea(loop) > 4) facets(ctx, rng, input, loop, stone);
  ctx.restore();
  strokeCss(ctx, shade(stone, 0.3), clamp(Math.min(boxW(input.box), boxH(input.box)) * 0.012, 0.6, 3));
  ctx.beginPath();
  tracePath(ctx, loops);
  ctx.stroke();
}

function facets(ctx: Ctx, rng: Rng, input: FineInput, loop: Loop, stone: Rgba): void {
  const bb = loopBounds(loop);
  const bw = bb.x1 - bb.x0;
  const bh = bb.y1 - bb.y0;
  const size = Math.max(bw, bh);
  const k = clamp(Math.round(Math.sqrt(size) * 1.1), 7, 18);
  const step = Math.max(1, Math.floor(loop.length / k));
  const outer: Pt[] = [];
  for (let i = 0; i < loop.length; i += step) outer.push([loop[i][0] + rng.range(-1, 1) * size * 0.02, loop[i][1] + rng.range(-1, 1) * size * 0.02]);
  const ridge: Pt = [bb.x0 + bw * rng.range(0.36, 0.46), bb.y0 + bh * rng.range(0.3, 0.42)];
  const ring = outer.map(([x, y]): Pt => {
    const t = rng.range(0.45, 0.62);
    return [ridge[0] + (x - ridge[0]) * t, ridge[1] + (y - ridge[1]) * t];
  });
  const n = outer.length;
  const poly = (pts: Pt[], lit: number) => {
    fillCss(ctx, mix(shade(stone, lit), [0.98, 0.92, 0.78, 1], lit > 1 ? 0.12 : 0));
    ctx.beginPath();
    ctx.moveTo(pts[0][0], pts[0][1]);
    for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i][0], pts[i][1]);
    ctx.closePath();
    ctx.fill();
  };
  const light = (pts: Pt[], from: Pt) => {
    let mx = 0;
    let my = 0;
    for (const p of pts) {
      mx += p[0] / pts.length;
      my += p[1] / pts.length;
    }
    const dx = mx - from[0];
    const dy = (my - from[1]) * (bw / Math.max(bh, 1));
    const len = Math.hypot(dx, dy) || 1;
    return -(dx + dy) / len / Math.SQRT2;
  };
  // Base fill so the smoothed rim has no gaps, then outer then top facets.
  poly(outer, 0.7);
  for (let i = 0; i < n; i++) {
    const q: Pt[] = [ring[i], outer[i], outer[(i + 1) % n], ring[(i + 1) % n]];
    poly(q, clamp(0.72 + 0.4 * light(q, ridge) + rng.range(-0.06, 0.06), 0.35, 1.15));
  }
  for (let i = 0; i < n; i++) {
    const t: Pt[] = [ridge, ring[i], ring[(i + 1) % n]];
    poly(t, clamp(1.02 + 0.18 * light(t, ridge) + rng.range(-0.05, 0.05), 0.7, 1.3));
  }
  // Facet edges: light ridges toward the light, dark crevices away from it.
  for (let i = 0; i < n; i++) {
    const dark = light([outer[i]], ridge) < 0.1;
    strokeCss(ctx, dark ? shade(stone, 0.32) : mix(stone, [1, 0.97, 0.88, 1], 0.5), Math.max(0.5, size * (dark ? 0.012 : 0.007)));
    ctx.beginPath();
    ctx.moveTo(ring[i][0], ring[i][1]);
    const mx = (ring[i][0] + outer[i][0]) / 2 + rng.range(-1, 1) * size * 0.02;
    const my = (ring[i][1] + outer[i][1]) / 2 + rng.range(-1, 1) * size * 0.02;
    ctx.lineTo(mx, my);
    ctx.lineTo(outer[i][0], outer[i][1]);
    ctx.stroke();
  }
  // Speckles and moss on the upper planes.
  const dots = budget(input.box, 0.6, 6, 260);
  for (const col of [shade(stone, 0.5), mix(stone, [1, 1, 1, 1], 0.4)]) {
    fillCss(ctx, col);
    ctx.beginPath();
    for (let i = 0; i < dots / 2; i++) {
      const x = bb.x0 + rng.next() * bw;
      const y = bb.y0 + rng.next() * bh;
      const r = Math.max(0.5, size * rng.range(0.004, 0.012));
      ctx.moveTo(x + r, y);
      ctx.arc(x, y, r, 0, TAU);
    }
    ctx.fill();
  }
  const moss = hsv(rng.range(0.22, 0.3), 0.5, 0.48);
  for (const [col, off] of [[shade(moss, 0.7), 0.01], [moss, 0], [mix(moss, [0.95, 1, 0.6, 1], 0.35), -0.012]] as const) {
    fillCss(ctx, col);
    ctx.beginPath();
    const mr = new Rng(input.seed ^ 0x4055);
    for (let i = 0; i < clamp(Math.round(size / 10), 2, 24); i++) {
      const a = Math.PI * mr.range(1.05, 1.75);
      const x = ridge[0] + Math.cos(a) * bw * mr.range(0.2, 0.45) + off * size;
      const y = ridge[1] + Math.sin(a) * bh * mr.range(0.15, 0.5) + off * size;
      const r = size * mr.range(0.03, 0.07) * (off < 0 ? 0.6 : 1);
      ctx.moveTo(x + r, y);
      ctx.ellipse(x, y, r, r * 0.6, mr.range(-0.4, 0.4), 0, TAU);
    }
    ctx.fill();
  }
}

function paintCliff(ctx: Ctx, input: FineInput, loops: Loop[]): void {
  const rng = new Rng(input.seed ^ 0xc11f);
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const hill = /丘陵/.test(input.name);
  const stone = hinted([0.58, 0.5, 0.42, 1], input.color, 0.45);
  ctx.save();
  clipSilhouette(ctx, input, loops);
  const g = ctx.createLinearGradient(b.x0, b.y0, b.x1, b.y1);
  g.addColorStop(0, css(shade(stone, 1.2)));
  g.addColorStop(0.6, css(stone));
  g.addColorStop(1, css(shade(stone, 0.5)));
  ctx.fillStyle = g;
  ctx.fillRect(b.x0, b.y0, w, h);
  const bands = clamp(Math.round(h / 18), 3, 22);
  const cols = clamp(Math.round(w / 24), 4, 30);
  for (let k = 0; k < bands; k++) {
    const y0 = b.y0 + (h * k) / bands;
    const bh = h / bands;
    const tone = (k % 2 ? 0.88 : 1.02) * (1.08 - (k / bands) * 0.3) + rng.range(-0.05, 0.05);
    const edge: Pt[] = [];
    for (let i = 0; i <= cols; i++) edge.push([b.x0 + (w * i) / cols, y0 + rng.range(-0.3, 0.3) * bh + (i / cols) * bh * 0.4]);
    const bg = ctx.createLinearGradient(b.x0, 0, b.x1, 0);
    bg.addColorStop(0, css(shade(stone, tone * 1.15)));
    bg.addColorStop(1, css(shade(stone, tone * 0.7)));
    ctx.fillStyle = bg;
    ctx.beginPath();
    ctx.moveTo(edge[0][0], edge[0][1]);
    for (let i = 1; i < edge.length; i++) ctx.quadraticCurveTo((edge[i - 1][0] + edge[i][0]) / 2, edge[i - 1][1], edge[i][0], edge[i][1]);
    ctx.lineTo(b.x1, y0 + bh * 1.6);
    ctx.lineTo(b.x0, y0 + bh * 1.6);
    ctx.closePath();
    ctx.fill();
    strokeCss(ctx, alpha(shade(stone, 0.25), 0.7), Math.max(0.8, bh * 0.12));
    ctx.beginPath();
    ctx.moveTo(edge[0][0], edge[0][1] - bh * 0.06);
    for (let i = 1; i < edge.length; i++) ctx.quadraticCurveTo((edge[i - 1][0] + edge[i][0]) / 2, edge[i - 1][1] - bh * 0.06, edge[i][0], edge[i][1] - bh * 0.06);
    ctx.stroke();
    strokeCss(ctx, mix(stone, [1, 0.96, 0.85, 1], 0.45), Math.max(0.5, bh * 0.06));
    ctx.beginPath();
    ctx.moveTo(edge[0][0], edge[0][1]);
    for (let i = 1; i < edge.length; i++) ctx.quadraticCurveTo((edge[i - 1][0] + edge[i][0]) / 2, edge[i - 1][1], edge[i][0], edge[i][1]);
    ctx.stroke();
    // Vertical cracks within the band.
    strokeCss(ctx, shade(stone, 0.22), Math.max(0.6, bh * 0.07));
    ctx.beginPath();
    for (let i = 0; i < Math.max(1, cols / 3); i++) {
      const x = b.x0 + rng.next() * w;
      ctx.moveTo(x, y0 + bh * 0.2);
      ctx.lineTo(x + rng.range(-0.15, 0.15) * bh, y0 + bh * 0.7);
      ctx.lineTo(x + rng.range(-0.2, 0.2) * bh, y0 + bh * 1.2);
    }
    ctx.stroke();
  }
  grassCap(ctx, rng, input, hill ? 0.42 : 0.1);
  ctx.restore();
  strokeCss(ctx, shade(stone, 0.28), clamp(Math.min(w, h) * 0.01, 0.6, 3));
  ctx.beginPath();
  tracePath(ctx, loops);
  ctx.stroke();
}

/** A grassy band following the silhouette's top (`depth` of the height). */
function grassCap(ctx: Ctx, rng: Rng, input: FineInput, depth: number): void {
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const grass = hinted(hsv(rng.range(0.22, 0.3), 0.55, 0.55), input.color, 0.15);
  const tops: Pt[] = [];
  for (let i = 0; i <= 32; i++) tops.push([b.x0 + (w * i) / 32, b.y0 + h * topAt(input.mask, Math.min(i / 32, 0.999))]);
  const g = ctx.createLinearGradient(0, b.y0, 0, b.y0 + h * (depth + 0.3));
  g.addColorStop(0, css(mix(grass, [1, 1, 0.6, 1], 0.25)));
  g.addColorStop(1, css(shade(grass, 0.6)));
  ctx.fillStyle = g;
  ctx.beginPath();
  ctx.moveTo(tops[0][0], tops[0][1] - 2);
  for (const [x, y] of tops) ctx.lineTo(x, y - 2);
  for (let i = tops.length - 1; i >= 0; i--) {
    const [x, y] = tops[i];
    ctx.quadraticCurveTo(x + w / 64, y + h * depth * (0.8 + 0.4 * Math.sin(i * 1.7 + input.seed)), x, y + h * depth);
  }
  ctx.closePath();
  ctx.fill();
  strokeCss(ctx, shade(grass, 0.55), Math.max(0.5, w * 0.003));
  ctx.beginPath();
  for (let i = 0; i < budget(b, 0.5, 10, 400); i++) {
    const [x, y] = tops[Math.floor(rng.next() * tops.length)];
    const yy = y + rng.next() * h * depth;
    const bl = Math.max(1.5, h * 0.025);
    ctx.moveTo(x + rng.range(-w / 64, w / 64), yy);
    ctx.lineTo(x + rng.range(-bl, bl) * 0.5, yy + bl);
  }
  ctx.stroke();
}

function caveMouth(ctx: Ctx, input: FineInput): void {
  const b = input.box;
  const w = boxW(b);
  const h = boxH(b);
  const cx = b.x0 + w * 0.5;
  const base = b.y0 + h * 0.92;
  const rx = w * 0.24;
  const ry = h * 0.42;
  const g = ctx.createRadialGradient(cx, base - ry * 0.35, 0, cx, base - ry * 0.35, Math.max(rx, ry));
  g.addColorStop(0, 'rgba(4,3,6,1)');
  g.addColorStop(0.6, 'rgba(18,14,16,0.98)');
  g.addColorStop(1, 'rgba(60,46,38,0.9)');
  ctx.fillStyle = g;
  ctx.beginPath();
  ctx.moveTo(cx - rx, base);
  ctx.bezierCurveTo(cx - rx * 1.05, base - ry * 1.1, cx + rx * 1.05, base - ry * 1.1, cx + rx, base);
  ctx.quadraticCurveTo(cx, base + ry * 0.08, cx - rx, base);
  ctx.fill();
  strokeCss(ctx, [0.85, 0.78, 0.66, 0.7], Math.max(0.8, w * 0.008));
  ctx.beginPath();
  ctx.moveTo(cx - rx, base);
  ctx.bezierCurveTo(cx - rx * 1.05, base - ry * 1.1, cx, base - ry * 0.95, cx + rx * 0.2, base - ry * 0.84);
  ctx.stroke();
}
