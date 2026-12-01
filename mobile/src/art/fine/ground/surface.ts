// Per-pixel surface detail: each family returns a brightness factor and a
// small additive tint for world point (x, y) in source pixels. Light comes
// from the upper left. All noise is world-space (see lattice.ts).

import { PERIOD_X, PERIOD_Y, cellValue as cellValueF, cob as cobRef, cobble as cobbleF, layer, vn as vnF } from './lattice';

const vn = vnF;
const cellValue = cellValueF;
const cob = cobRef;
const cobble = cobbleF;

// Wave numbers that are whole multiples of the texture period (seamless).
const KX = (2 * Math.PI) / PERIOD_X;
const KY = (2 * Math.PI) / PERIOD_Y;

/** Scratch tint (added after the brightness factor). */
export const tint = { r: 0, g: 0, b: 0 };

const MACRO = layer(64, 32, 11);
const MID = layer(16, 8, 12);
const STREAK = layer(2, 8, 13);
const STREAK2 = layer(4, 16, 14);
const CLUMP = layer(32, 16, 15);
const GRAIN = layer(2, 2, 16);
const GRAIN4 = layer(4, 4, 17);
const RUT = layer(64, 4, 18);
const RUT2 = layer(128, 8, 20);
const SPECK = layer(1, 1, 21);

/**
 * Smooth fields shared by every surface, sampled on the coarse grid by the
 * caller and interpolated per pixel (`coarse` fills them at a node).
 */
export const fld = { macro: 0, mid: 0, clump: 0, rutWarp: 0 };
export const COARSE_FIELDS = 4;

/** The coarse fields at (x, y), written to `out` at offset `o`. */
export function coarse(x: number, y: number, out: Float32Array, o: number): void {
  out[o] = 0.93 + 0.14 * vn(MACRO, x, y);
  out[o + 1] = vn(MID, x, y);
  out[o + 2] = vn(CLUMP, x, y);
  out[o + 3] = 6 * vn(RUT2, x, y);
}

export function grass(x: number, y: number): number {
  const clump = fld.clump;
  const s1 = vn(STREAK, x, y);
  const s2 = vn(STREAK2, x, y);
  const mid = fld.mid;
  // Blades: bright streak tips over darker roots, clumps of yellower grass.
  const blade = s1 * 0.6 + s2 * 0.4;
  const k = 0.74 + 0.2 * mid + 0.42 * blade * blade;
  const dry = clump > 0.62 ? (clump - 0.62) * 2.2 : 0;
  tint.r = 0.06 * dry;
  tint.g = 0.025 * dry - 0.015 * (1 - clump);
  tint.b = -0.04 * dry;
  return k;
}

export function earth(x: number, y: number): number {
  const mid = fld.mid;
  const grain = vn(GRAIN, x, y);
  const grain4 = vn(GRAIN4, x, y);
  // Cart ruts: long horizontal bands of darker, compacted soil.
  const rut = vn(RUT, x, y + fld.rutWarp);
  const band = rut > 0.68 ? Math.min(1, (rut - 0.68) * 5) : 0;
  let k = 0.86 + 0.16 * mid + 0.16 * (grain - 0.5) + 0.1 * (grain4 - 0.5) - 0.16 * band;
  // Tiny lit specks (sand grains / crumbs).
  if (grain > 0.86) k += (grain - 0.86) * 1.4;
  tint.r = 0.02 * (mid - 0.5);
  tint.g = 0;
  tint.b = -0.02 * (mid - 0.5) - 0.02 * band;
  return k;
}

export function stone(x: number, y: number): number {
  cobble(x, y);
  const edge = cob.f2 - cob.f1;
  const radius = 7;
  // Rounded cobble: lit toward the upper left, darker toward the mortar.
  const lightDot = -(cob.ox * 0.7 + cob.oy * 0.7) / radius;
  const body = 0.84 + 0.22 * (cob.id - 0.5) + 0.14 * lightDot;
  const rim = edge < 3.2 ? edge / 3.2 : 1;
  const grain = cellValue(SPECK, x | 0, y | 0);
  let k = body * (0.72 + 0.28 * rim) + 0.08 * (grain - 0.5);
  if (edge < 1.1) k = 0.5 + 0.08 * grain; // mortar joint
  tint.r = 0.02 * (cob.id - 0.5);
  tint.g = 0.01 * (cob.id - 0.5);
  tint.b = -0.015 * (cob.id - 0.5);
  return k;
}

export function sand(x: number, y: number): number {
  const mid = fld.mid;
  const grain = vn(GRAIN, x, y);
  const ripple = Math.sin(x * 9 * KX + y * 17 * KY + mid * 7);
  let k = 0.95 + 0.06 * ripple + 0.1 * (grain - 0.5) + 0.06 * (mid - 0.5);
  if (grain > 0.9) k += 0.12;
  tint.r = 0.01;
  tint.g = 0.005;
  tint.b = -0.01;
  return k;
}

export function water(x: number, y: number, frame: number): number {
  const mid = fld.mid;
  const sheen = Math.sin(x * 6 * KX - y * 8 * KY + frame * 0.8 + mid * 3);
  tint.r = -0.03;
  tint.g = -0.01;
  tint.b = 0.02;
  return 0.8 + 0.06 * mid + (sheen > 0.85 ? 0.08 : 0);
}
