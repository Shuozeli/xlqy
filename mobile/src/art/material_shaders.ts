// One pixel of each scene material. Patterns are in source pixels (x, y) so a
// downscaled cache keeps brick and tile sizes; (u, v) is box-relative, h the
// height within this column of the silhouette (0 top, 1 bottom), rim 0..1
// toward the inside (0 = on the outline).

import { fbm, hash2, unit, value } from './noise';
import type { ObjectPaint } from './material';

type Out = [number, number, number, number];

const clamp8 = (v: number) => (v < 0 ? 0 : v > 255 ? 255 : v);

function set(out: Out, r: number, g: number, b: number, k: number, a = 1): void {
  out[0] = clamp8(r * k);
  out[1] = clamp8(g * k);
  out[2] = clamp8(b * k);
  out[3] = a;
}

/** Blend the table colour toward a material's own tone. */
function tone(p: ObjectPaint, r: number, g: number, b: number, t: number): [number, number, number] {
  const [cr, cg, cb] = p.color;
  return [cr + (r - cr) * t, cg + (g - cg) * t, cb + (b - cb) * t];
}

export function shadeMaterial(out: Out, p: ObjectPaint, x: number, y: number, u: number, v: number, h: number, rim: number, _edge: number): void {
  const seed = p.seed & 0xffff;
  const n = fbm(x / 40, y / 40, seed, 0);
  const outline = 0.72 + 0.28 * rim;
  switch (p.material) {
    case 'paving': {
      const row = Math.floor(y / 10);
      const bx = (x + (row & 1) * 10) % 20;
      const by = y % 10;
      const brick = unit(hash2(Math.floor((x + (row & 1) * 10) / 20), row, seed));
      const [r, g, b] = tone(p, 150, 144, 132, 0.3);
      const mortar = bx < 1.3 || by < 1.3 ? 0.74 : 1;
      set(out, r, g, b, (0.9 + 0.14 * brick + 0.12 * (n - 0.5)) * mortar * (0.85 + 0.15 * rim));
      return;
    }
    case 'water': {
      const [r, g, b] = tone(p, 58, 112, 150, 0.35);
      const t = p.frame * 0.55;
      const wave = (Math.sin(x * 0.07 + y * 0.16 + t) + Math.sin(x * 0.11 - y * 0.05 - t * 0.7)) * 0.25 + 0.5;
      const k = 0.88 + 0.22 * wave + 0.1 * (n - 0.5);
      set(out, r, g, b, k, 0.93);
      if (wave > 0.86) mixWhite(out, 0.35);
      if (rim < 0.6) mixWhite(out, 0.3 * (1 - rim));
      return;
    }
    case 'wall': {
      const row = Math.floor(y / 12);
      const bx = (x + (row & 1) * 13) % 26;
      const mortar = bx < 1.5 || y % 12 < 1.5 ? 0.76 : 1;
      const [r, g, b] = tone(p, 140, 132, 120, 0.3);
      const cap = h < 0.1 ? 1.18 : 1;
      set(out, r, g, b, (0.95 - 0.22 * h + 0.14 * (n - 0.5)) * mortar * cap * outline);
      return;
    }
    case 'building': {
      if (h < 0.52) {
        // Roof: tile courses, seams, a darker eave line.
        const [r, g, b] = tone(p, 72, 78, 96, 0.45);
        const course = y % 7 < 1.2 ? 0.7 : 1;
        const seam = x % 11 < 1 ? 0.88 : 1;
        const eave = h > 0.46 ? 0.6 : 1;
        set(out, r, g, b, (0.8 + 0.35 * (1 - h) + 0.1 * (n - 0.5)) * course * seam * eave * outline);
      } else {
        // Walls: plaster between timber posts, lattice windows.
        const bay = x % 30;
        const [r, g, b] = tone(p, 214, 198, 168, 0.5);
        if (bay < 3.5) {
          set(out, 112, 52, 40, outline);
        } else if (bay > 9 && bay < 22 && h > 0.6 && h < 0.82) {
          const lattice = x % 4 < 1 || y % 4 < 1;
          set(out, lattice ? 120 : 58, lattice ? 70 : 44, lattice ? 50 : 36, outline);
        } else {
          set(out, r, g, b, (0.92 - 0.12 * h + 0.08 * (n - 0.5)) * outline);
        }
      }
      return;
    }
    case 'wood': {
      const [r, g, b] = tone(p, 146, 104, 62, 0.45);
      const seam = y % 8 < 1.2 ? 0.7 : 1;
      const grain = 0.9 + 0.2 * value(x / 30, y / 2.5, seed, 0);
      set(out, r, g, b, grain * seam * (0.95 - 0.1 * h) * outline);
      return;
    }
    case 'rock': {
      const [r, g, b] = tone(p, 122, 116, 104, 0.25);
      const crack = Math.abs(value(x / 16, y / 16, seed + 7, 0) - 0.5) < 0.025 ? 0.6 : 1;
      set(out, r, g, b, (1.18 - 0.45 * h + 0.4 * (n - 0.5)) * crack * outline);
      return;
    }
    case 'tree': {
      if (h > 0.8 && Math.abs(u - 0.5) < 0.06) {
        set(out, 96, 66, 42, 0.9 + 0.2 * value(x / 3, y / 20, seed, 0));
        return;
      }
      const [r, g, b] = tone(p, 62, 112, 52, 0.3);
      const leaves = value(x / 8, y / 8, seed + 3, 0);
      set(out, r, g, b, (0.72 + 0.5 * leaves - 0.3 * h + 0.15 * (1 - u)) * outline);
      return;
    }
    case 'plant': {
      const cell = hash2(Math.floor(x / 6), Math.floor(y / 6), seed);
      if (unit(cell) > 0.82) {
        const hue = unit(cell >>> 3);
        set(out, 200 + 55 * Math.cos(hue * 6.28), 150 + 90 * Math.cos(hue * 6.28 + 2), 150 + 90 * Math.cos(hue * 6.28 + 4), 1);
        return;
      }
      const [r, g, b] = tone(p, 70, 132, 60, 0.35);
      set(out, r, g, b, (0.8 + 0.4 * value(x / 5, y / 5, seed, 0) - 0.2 * h) * outline);
      return;
    }
    case 'stone': {
      const [r, g, b] = tone(p, 156, 154, 146, 0.3);
      set(out, r, g, b, (0.78 + 0.42 * (1 - Math.abs(u - 0.42) * 2) - 0.1 * h + 0.08 * (n - 0.5)) * outline);
      return;
    }
    case 'light': {
      const flicker = 0.9 + 0.1 * Math.sin(p.frame * 1.7);
      const core = 1 - Math.min(1, Math.hypot(u - 0.5, v - 0.5) * 2);
      set(out, 255, 190 + 50 * core, 90 + 120 * core, flicker, 0.55 + 0.45 * core);
      return;
    }
    case 'cloud': {
      const [r, g, b] = tone(p, 240, 240, 246, 0.6);
      set(out, r, g, b, 1, 0.35 + 0.35 * n);
      return;
    }
    case 'shadow':
      set(out, 0, 0, 0, 1, 0.32);
      return;
    default: {
      const [r, g, b] = p.color;
      set(out, r, g, b, (1.05 - 0.2 * h + 0.25 * (n - 0.5)) * outline);
    }
  }
}

function mixWhite(out: Out, t: number): void {
  out[0] += (255 - out[0]) * t;
  out[1] += (255 - out[1]) * t;
  out[2] += (255 - out[2]) * t;
}
