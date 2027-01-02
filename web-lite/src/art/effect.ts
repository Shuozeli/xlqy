// Skill effects and icons; port of `effect.rs`.
//
// A skill clip becomes a burst (rings, rays, sparks) that grows and fades
// through the clip; item and skill icons become an emblem on a bevelled
// tile, its shape and hue chosen by the image key.

import { alpha, hsv, rgb8, shade, type Rgb8, type Rgba } from './color';
import { fnvMod, Rng } from './noise';
import { capsule, circle, polygon, ring, roundedRect, type Ctx2D } from './paint';

const TAU = Math.PI * 2;

/** Frames an effect clip is assumed to cycle through. */
export const CLIP = 10;

/** The burst progress 0..1 for source frame `frame`. */
export function burstPhase(frame: number): number {
  return (((frame | 0) % CLIP) + 0.5) / CLIP;
}

function tint(color: Rgb8, rng: Rng): Rgba {
  if (Math.max(color[0], color[1], color[2]) < 40) return hsv(rng.next(), 0.6, 0.95);
  return shade(rgb8(color), 1.3);
}

const RAY: Rgba = [1, 1, 0.95, 0.7];
const CORE: Rgba = [1, 1, 1, 0.85];

/**
 * A burst centred at (cx, cy) reaching `reach` px, at progress `p` 0..1.
 * `seed` is the clip's seed (`seedOf(stemOf(path))`), shared by its frames.
 */
export function drawBurst(c: Ctx2D, cx: number, cy: number, reach: number, p: number, color: Rgb8, seed: number): void {
  const rng = new Rng(seed);
  const tone = tint(color, rng);
  const r0 = Math.max(reach, 2);
  const fade = Math.pow(Math.max(1 - p, 0), 0.7);
  if (fade <= 0) return;
  const haze = alpha(tone, 0.12 * fade);
  for (let k = 5; k >= 1; k--) circle(c, cx, cy, (r0 * (0.25 + 0.75 * p) * k) / 5, haze);
  const outline = r0 * (0.2 + 0.8 * p);
  ring(c, cx, cy, outline, outline, Math.max(r0 * 0.04, 1), alpha(shade(tone, 1.4), 0.8 * fade));
  const rays = 6 + Math.floor(rng.next() * 6);
  const spin = rng.next() * TAU + p * 0.8;
  const ray = alpha(RAY, fade);
  const rayW = Math.max(r0 * 0.025, 0.8);
  for (let k = 0; k < rays; k++) {
    const a = spin + (k / rays) * TAU;
    const inner = outline * 0.4;
    const outer = outline * (0.9 + 0.25 * rng.next());
    capsule(c, cx + Math.cos(a) * inner, cy + Math.sin(a) * inner, cx + Math.cos(a) * outer, cy + Math.sin(a) * outer, rayW, ray);
  }
  const spark = alpha(shade(tone, 1.6), fade);
  const sparkR = Math.max(r0 * 0.03, 1);
  for (let i = 0; i < 12; i++) {
    const a = rng.next() * TAU;
    const d = outline * rng.range(0.6, 1.15);
    circle(c, cx + Math.cos(a) * d, cy + Math.sin(a) * d, sparkR, spark);
  }
  circle(c, cx, cy, r0 * 0.18 * (1 - p * 0.6), alpha(CORE, fade));
}

const STEEL: Rgba = [0.9, 0.92, 0.96, 1];
const GLASS: Rgba = [0.85, 0.85, 0.9, 1];
const PAPER: Rgba = [0.93, 0.87, 0.7, 1];
const GLINT: Rgba = [1, 1, 1, 0.6];

/** A `size` px square icon for `key` (its package path), optionally tinted. */
export function drawIcon(c: Ctx2D, size: number, key: string, color?: Rgb8 | null): void {
  const rng = Rng.ofText(key);
  const tone = color ? tint(color, rng) : hsv(rng.next(), 0.6, 0.85);
  const s = size;
  const cx = s * 0.5;
  const cy = s * 0.5;
  roundedRect(c, 0.5, 0.5, s - 0.5, s - 0.5, s * 0.18, shade(tone, 0.35));
  roundedRect(c, s * 0.06, s * 0.06, s * 0.94, s * 0.94, s * 0.15, shade(tone, 0.6));
  roundedRect(c, s * 0.1, s * 0.1, s * 0.9, s * 0.55, s * 0.12, [1, 1, 1, 0.1]);
  const bright = shade(tone, 1.35);
  switch (fnvMod(key, 6)) {
    case 0: // sword
      capsule(c, s * 0.28, s * 0.72, s * 0.74, s * 0.26, s * 0.05, STEEL);
      capsule(c, s * 0.22, s * 0.6, s * 0.4, s * 0.78, s * 0.04, bright);
      break;
    case 1: // potion
      circle(c, cx, s * 0.6, s * 0.22, bright);
      roundedRect(c, s * 0.43, s * 0.2, s * 0.57, s * 0.42, s * 0.03, GLASS);
      circle(c, s * 0.43, s * 0.55, s * 0.06, GLINT);
      break;
    case 2: // gem
      polygon(c, [cx, s * 0.18, s * 0.8, s * 0.42, cx, s * 0.84, s * 0.2, s * 0.42], bright);
      polygon(c, [cx, s * 0.18, s * 0.8, s * 0.42, cx, s * 0.5, s * 0.2, s * 0.42], [1, 1, 1, 0.3]);
      break;
    case 3: // scroll
      roundedRect(c, s * 0.25, s * 0.3, s * 0.75, s * 0.72, s * 0.04, PAPER);
      capsule(c, s * 0.22, s * 0.3, s * 0.78, s * 0.3, s * 0.05, bright);
      capsule(c, s * 0.22, s * 0.72, s * 0.78, s * 0.72, s * 0.05, bright);
      break;
    case 4: // star burst (skill)
      for (let k = 0; k < 5; k++) {
        const a = (k / 5) * TAU - TAU / 4;
        capsule(c, cx, cy, cx + Math.cos(a) * s * 0.32, cy + Math.sin(a) * s * 0.32, s * 0.07, bright);
      }
      circle(c, cx, cy, s * 0.12, [1, 1, 0.9, 1]);
      break;
    default: // ring / orb
      circle(c, cx, cy, s * 0.26, bright);
      circle(c, cx, cy, s * 0.14, shade(tone, 0.6));
      circle(c, cx - s * 0.1, cy - s * 0.1, s * 0.06, [1, 1, 1, 0.7]);
  }
}
