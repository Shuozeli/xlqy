// Still scene objects: trees, flowers, buildings, props and rocks.

import { hsv, mix, shade, type Rgba } from './color';
import type { Rng } from './noise';
import { capsule, circle, clamp, ellipse, polygon, roundedRect, type Ctx2D } from './paint';
import type { Box } from './scenery';

const TAU = Math.PI * 2;
const BARK: Rgba = [0.36, 0.25, 0.16, 1];
const STEM: Rgba = [0.25, 0.5, 0.2, 1];
const SHADOW: Rgba = [0, 0, 0, 0.28];

export function shadow(c: Ctx2D, a: Box, width: number): void {
  const h = a.y1 - a.y0;
  const ry = Math.max(h * 0.05, 2);
  ellipse(c, (a.x0 + a.x1) * 0.5, a.y1 - ry - 1, width * 0.5, ry, SHADOW);
}

export function tree(c: Ctx2D, a: Box, base: Rgba, rng: Rng, phase: number): void {
  const w = a.x1 - a.x0;
  const h = a.y1 - a.y0;
  const cx = (a.x0 + a.x1) * 0.5;
  const leaf = base[1] >= base[0] ? base : mix(base, [0.25, 0.45, 0.2, 1], 0.5);
  shadow(c, a, w * 0.7);
  const trunk = Math.max(w * 0.06, 2);
  capsule(c, cx, a.y1 - h * 0.04, cx, a.y0 + h * 0.45, trunk, BARK);
  capsule(c, cx, a.y0 + h * 0.55, cx - w * 0.16, a.y0 + h * 0.38, trunk * 0.5, BARK);
  capsule(c, cx, a.y0 + h * 0.6, cx + w * 0.18, a.y0 + h * 0.42, trunk * 0.5, BARK);
  const sway = Math.sin(phase) * w * 0.004;
  const blobs = 7 + Math.floor(rng.next() * 5);
  const puffs: [number, number, number][] = [];
  for (let i = 0; i < blobs; i++) {
    const x = cx + rng.range(-0.2, 0.2) * w + sway;
    const y = a.y0 + rng.range(0.17, 0.5) * h;
    const r = rng.range(0.18, 0.28) * Math.min(w, h * 0.55);
    puffs.push([x, y, r]);
  }
  puffs.sort((p, q) => q[1] - p[1]);
  const dark = shade(leaf, 0.62);
  const mid = shade(leaf, 0.9);
  const lit = shade(leaf, 1.18);
  for (const [x, y, r] of puffs) circle(c, x, y, r, dark);
  for (const [x, y, r] of puffs) {
    circle(c, x - r * 0.12, y - r * 0.14, r * 0.82, mid);
    circle(c, x - r * 0.3, y - r * 0.34, r * 0.4, lit);
  }
}

export function flowers(c: Ctx2D, a: Box, base: Rgba, rng: Rng, phase: number): void {
  const w = a.x1 - a.x0;
  const h = a.y1 - a.y0;
  const n = 3 + Math.floor(clamp(w / 18, 0, 9));
  const leaf = shade(STEM, 1.2);
  const heart: Rgba = [0.98, 0.85, 0.3, 1];
  for (let i = 0; i < n; i++) {
    const x = a.x0 + ((i + rng.range(0.2, 0.8)) / n) * w;
    const top = a.y0 + rng.range(0.05, 0.45) * h;
    const tip = x + Math.sin(phase + i) * w * 0.01;
    capsule(c, x, a.y1, tip, top, Math.max(w * 0.008, 0.8), STEM);
    ellipse(c, x + w * 0.03, (a.y1 + top) * 0.5, w * 0.03, h * 0.02 + 1, leaf);
    const petal = mix(hsv(rng.range(0, 1), 0.55, 0.95), base, 0.3);
    const r = clamp((w / n) * 0.32, 2, h * 0.12);
    for (let k = 0; k < 5; k++) {
      const ang = (k / 5) * TAU;
      circle(c, tip + Math.cos(ang) * r * 0.8, top + Math.sin(ang) * r * 0.8, r * 0.6, petal);
    }
    circle(c, tip, top, r * 0.45, heart);
  }
}

export function building(c: Ctx2D, a: Box, base: Rgba, rng: Rng): void {
  const w = a.x1 - a.x0;
  const h = a.y1 - a.y0;
  const cx = (a.x0 + a.x1) * 0.5;
  shadow(c, a, w * 0.95);
  const wall = mix(base, [0.85, 0.78, 0.64, 1], 0.55);
  const roof = hsv(rng.range(-0.02, 0.06), 0.55, 0.42);
  const eave = a.y0 + h * 0.42;
  const bx0 = a.x0 + w * 0.12;
  const bx1 = a.x1 - w * 0.12;
  roundedRect(c, bx0, eave - h * 0.02, bx1, a.y1 - h * 0.04, 2, wall);
  const pillar: Rgba = [0.45, 0.16, 0.12, 1];
  for (let k = 0; k < 4; k++) {
    const x = bx0 + (bx1 - bx0) * (0.02 + (k / 3) * 0.96);
    capsule(c, x, eave, x, a.y1 - h * 0.05, Math.max(w * 0.012, 1), pillar);
  }
  const door = (bx1 - bx0) * 0.2;
  roundedRect(c, cx - door * 0.5, a.y1 - h * 0.3, cx + door * 0.5, a.y1 - h * 0.05, 2, [0.3, 0.18, 0.1, 1]);
  // Upturned eaves: a wide lower roof sheet and a ridge on top.
  const lip = h * 0.05;
  const ridge = a.y0 + h * 0.16;
  polygon(
    c,
    [a.x0, eave - lip, a.x0 + w * 0.18, ridge, a.x1 - w * 0.18, ridge, a.x1, eave - lip, a.x1 - w * 0.06, eave + lip * 0.4, a.x0 + w * 0.06, eave + lip * 0.4],
    roof,
  );
  const tiles = shade(roof, 0.75);
  for (let k = 1; k < 6; k++) {
    const y = ridge + ((eave - ridge) * k) / 6;
    capsule(c, a.x0 + w * 0.12, y, a.x1 - w * 0.12, y, 0.8, tiles);
  }
  const dark = shade(roof, 0.6);
  capsule(c, a.x0 + w * 0.16, a.y0 + h * 0.15, a.x1 - w * 0.16, a.y0 + h * 0.15, Math.max(h * 0.025, 1.5), dark);
  circle(c, a.x0 + w * 0.03, eave - lip * 1.3, lip * 0.5, dark);
  circle(c, a.x1 - w * 0.03, eave - lip * 1.3, lip * 0.5, dark);
}

export function prop(c: Ctx2D, a: Box, base: Rgba, rng: Rng): void {
  const w = a.x1 - a.x0;
  const h = a.y1 - a.y0;
  shadow(c, a, w * 0.9);
  const wood = mix(base, [0.55, 0.38, 0.22, 1], 0.4);
  const top = a.y0 + h * rng.range(0.15, 0.35);
  roundedRect(c, a.x0 + w * 0.05, top, a.x1 - w * 0.05, a.y1 - h * 0.04, w * 0.04, shade(wood, 0.8));
  roundedRect(c, a.x0 + w * 0.05, top, a.x1 - w * 0.05, top + h * 0.12, w * 0.04, shade(wood, 1.1));
  const planks = 2 + Math.floor(clamp(w / 40, 0, 5));
  const seam = shade(wood, 0.55);
  for (let k = 1; k < planks; k++) {
    const x = a.x0 + w * (0.05 + (0.9 * k) / planks);
    capsule(c, x, top + h * 0.13, x, a.y1 - h * 0.06, 0.8, seam);
  }
}

export function rock(c: Ctx2D, a: Box, base: Rgba, rng: Rng, cover: number): void {
  const w = a.x1 - a.x0;
  const h = a.y1 - a.y0;
  if (cover < 90) {
    // Sparse art (grass tufts, debris): scattered small clumps.
    const n = 4 + Math.floor(clamp((w * h) / 2500, 0, 20));
    const dark = shade(base, 0.7);
    const lit = shade(base, 1.1);
    for (let i = 0; i < n; i++) {
      const x = rng.range(a.x0, a.x1);
      const y = rng.range(a.y0 + h * 0.2, a.y1);
      const r = rng.range(0.03, 0.07) * Math.max(w, h);
      ellipse(c, x, y, r, r * 0.6, dark);
      ellipse(c, x - r * 0.2, y - r * 0.2, r * 0.6, r * 0.35, lit);
    }
    return;
  }
  shadow(c, a, w * 0.95);
  const lumps = 3 + Math.floor(rng.next() * 3);
  const parts: [number, number, number, number][] = [];
  for (let i = 0; i < lumps; i++) {
    const t = (i + 0.5) / lumps;
    const x = a.x0 + w * (0.12 + 0.76 * t) + rng.range(-0.05, 0.05) * w;
    const rx = w * rng.range(0.2, 0.32);
    const ry = h * rng.range(0.32, 0.48);
    parts.push([x, a.y1 - ry, rx, ry]);
  }
  const dark = shade(base, 0.6);
  const mid = shade(base, 0.9);
  const lit = shade(base, 1.2);
  for (const [x, y, rx, ry] of parts) ellipse(c, x, y, rx, ry, dark);
  for (const [x, y, rx, ry] of parts) {
    ellipse(c, x - rx * 0.12, y - ry * 0.14, rx * 0.85, ry * 0.8, mid);
    ellipse(c, x - rx * 0.35, y - ry * 0.4, rx * 0.35, ry * 0.25, lit);
  }
}
