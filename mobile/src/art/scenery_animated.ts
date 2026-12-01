// Animated scene objects: lights, smoke, ripples, critters, banners.

import { alpha, hsv, mix, shade, type Rgba } from './color';
import type { Rng } from './noise';
import { capsule, circle, ellipse, polygon, ring, roundedRect, type Ctx2D } from './paint';
import type { Box } from './scenery';

const fract = (v: number): number => v - Math.floor(v);

export function light(c: Ctx2D, a: Box, base: Rgba, phase: number): void {
  const w = a.x1 - a.x0;
  const h = a.y1 - a.y0;
  const cx = (a.x0 + a.x1) * 0.5;
  const flicker = 0.85 + 0.15 * Math.sin(phase * 2.3);
  const r = Math.min(w, h) * 0.5;
  const warm = mix([1, 0.72, 0.3, 1], base, 0.25);
  for (let k = 6; k >= 1; k--) {
    const t = k / 6;
    circle(c, cx, a.y0 + h * 0.5, r * t * flicker, alpha(warm, 0.1 + 0.12 * (1 - t)));
  }
  ellipse(c, cx, a.y0 + h * 0.5, r * 0.28, r * 0.36, [0.85, 0.18, 0.12, 1]);
  ellipse(c, cx, a.y0 + h * 0.48, r * 0.14, r * 0.2, [1, 0.9, 0.55, flicker]);
}

export function smoke(c: Ctx2D, a: Box, rng: Rng, phase: number): void {
  const w = a.x1 - a.x0;
  const h = a.y1 - a.y0;
  const cx = (a.x0 + a.x1) * 0.5;
  for (let k = 0; k < 6; k++) {
    const t = fract(k / 6 + phase * 0.05);
    const x = cx + Math.sin(t * 6 + rng.range(0, 3)) * w * 0.15;
    const y = a.y1 - t * h;
    circle(c, x, y, w * (0.12 + t * 0.2), [0.8, 0.8, 0.82, 0.35 * (1 - t)]);
  }
}

export function ripple(c: Ctx2D, a: Box, base: Rgba, phase: number): void {
  const w = a.x1 - a.x0;
  const h = a.y1 - a.y0;
  const foam = mix(base, [0.9, 0.96, 1, 1], 0.7);
  const cx = (a.x0 + a.x1) * 0.5;
  const cy = a.y0 + h * 0.5;
  for (let k = 0; k < 3; k++) {
    const t = fract(k / 3 + phase * 0.08);
    const s = 0.5 * (0.3 + 0.7 * t);
    ring(c, cx, cy, w * s, h * s, 0.9, alpha(foam, 0.6 * (1 - t)));
  }
}

export function critter(c: Ctx2D, a: Box, base: Rgba, phase: number): void {
  const w = a.x1 - a.x0;
  const h = a.y1 - a.y0;
  const flap = Math.sin(phase) * 0.5 + 0.5;
  const cx = (a.x0 + a.x1) * 0.5;
  const cy = a.y0 + h * 0.5;
  const r = Math.min(w, h) * 0.18;
  const wing = hsv(0.08 + (base[0] - base[2]) * 0.2, 0.6, 0.85);
  ellipse(c, cx - r * 1.1, cy - r * flap * 0.6, r * 1.1, r * (0.4 + flap * 0.6), wing);
  ellipse(c, cx + r * 1.1, cy - r * flap * 0.6, r * 1.1, r * (0.4 + flap * 0.6), wing);
  ellipse(c, cx, cy, r * 0.3, r * 0.9, [0.2, 0.15, 0.1, 1]);
}

export function banner(c: Ctx2D, a: Box, base: Rgba, phase: number): void {
  const w = a.x1 - a.x0;
  const h = a.y1 - a.y0;
  capsule(c, a.x0 + w * 0.1, a.y1, a.x0 + w * 0.1, a.y0, Math.max(w * 0.03, 1), [0.35, 0.24, 0.14, 1]);
  const cloth = mix(base, [0.75, 0.2, 0.15, 1], 0.5);
  const wave = Math.sin(phase) * w * 0.03;
  const l = a.x0 + w * 0.12;
  const r = a.x1 - w * 0.05;
  polygon(c, [l, a.y0 + h * 0.05, r, a.y0 + h * 0.05 + wave, r + wave, a.y0 + h * 0.7, l, a.y0 + h * 0.65], cloth);
  roundedRect(c, l + w * 0.15, a.y0 + h * 0.2, r - w * 0.15, a.y0 + h * 0.5, 2, shade(cloth, 1.35));
}
