// Vector detail over the pixel base: grass blades, a few flowers, pebbles.
//
// Placement is a jittered world grid (periodic hashes), and every candidate
// within a margin around the cell is drawn — the canvas clips it — so a
// blade or pebble straddling a border is drawn half by each cell and meets
// itself exactly. Strokes are batched into a few paths per colour.

import { CELL_H, CELL_W, PERIOD_X, PERIOD_Y, gridHash } from './lattice';
import { EARTH, GRASS, SAND, type Hood, dominant, surfaceWeight, weightsAt } from './blend';

type Ctx = CanvasRenderingContext2D;

function css(r: number, g: number, b: number, a = 1): string {
  const c = (v: number) => (v <= 0 ? 0 : v >= 1 ? 255 : Math.round(v * 255));
  return `rgba(${c(r)},${c(g)},${c(b)},${a})`;
}

/** Bucketed polyline/curve batches: key -> flat coordinate list. */
class Batch {
  readonly lists = new Map<string, number[]>();
  add(key: string, ...xs: number[]): void {
    let list = this.lists.get(key);
    if (!list) this.lists.set(key, (list = []));
    for (const x of xs) list.push(x);
  }
}

const BLADE_SHADES = [0.6, 0.92, 1.22] as const;

/** Grid points (spacing sx x sy px) whose jittered sample may touch the cell. */
function forGrid(hood: Hood, sx: number, sy: number, mx: number, my: number, top: number, bottom: number, side: number,
  visit: (gx: number, gy: number, x: number, y: number) => void): void {
  const gx0 = Math.floor((hood.wx - side) / sx) - 1;
  const gx1 = Math.ceil((hood.wx + CELL_W + side) / sx);
  const gy0 = Math.floor((hood.wy - top) / sy) - 1;
  const gy1 = Math.ceil((hood.wy + CELL_H + bottom) / sy);
  for (let gy = gy0; gy <= gy1; gy++) {
    for (let gx = gx0; gx <= gx1; gx++) {
      const x = (gx + gridHash(gx, gy, mx, my, 0x51)) * sx - hood.wx;
      const y = (gy + gridHash(gx, gy, mx, my, 0x93)) * sy - hood.wy;
      if (x < -side || x > CELL_W + side || y < -top || y > CELL_H + bottom) continue;
      visit(gx & mx, gy & my, x, y); // wrapped ids: periodic per-point hashes
    }
  }
}

export function paintStrokes(ctx: Ctx, w: number, h: number, hood: Hood): void {
  const sx = w / CELL_W;
  const sy = h / CELL_H;
  const blades = new Batch();
  const flowers = new Batch();
  const pebbles = new Batch();
  const rgb = hood.rgb;

  // Grass tufts: 2-3 curved blades per grid point where grass dominates.
  forGrid(hood, 8, 8, PERIOD_X / 8 - 1, PERIOD_Y / 8 - 1, 2, 9, 6, (gx, gy, x, y) => {
    weightsAt(hood, x / CELL_W, y / CELL_H);
    const g = surfaceWeight(hood, GRASS);
    if (g < 0.55) return;
    const cell = dominant();
    if (gridHash(gx, gy, 63, 31, 0x13) < 0.25) return;
    const n = 1 + (gridHash(gx, gy, 63, 31, 0x17) > 0.45 ? 1 : 0);
    for (let i = 0; i < n; i++) {
      const r = gridHash(gx * 3 + i, gy, 255, 31, 0x29);
      const len = (3.2 + 3.6 * r) * (0.55 + 0.45 * g);
      const lean = (gridHash(gx, gy * 3 + i, 63, 127, 0x3b) - 0.5) * 5;
      const bx = x + (i - 1) * 1.1;
      const shade = Math.floor(gridHash(gx + i, gy + i, 63, 31, 0x4d) * 3);
      blades.add(`${cell}:${shade}`, bx * sx, y * sy, (bx + lean * 0.25) * sx, (y - len * 0.6) * sy, (bx + lean) * sx, (y - len) * sy);
    }
    // A few flowers in lush grass.
    if (g > 0.85 && gridHash(gx, gy, 63, 31, 0x5f) > 0.93) {
      const kind = Math.floor(gridHash(gx, gy, 63, 31, 0x61) * 4);
      for (let p = 0; p < 3; p++) {
        const fx = x + (gridHash(gx + p, gy, 63, 31, 0x71) - 0.5) * 5;
        const fy = y - 2 - gridHash(gx, gy + p, 63, 31, 0x73) * 3;
        flowers.add(String(kind), fx * sx, fy * sy, 0.9 * Math.min(sx, sy) + 0.4);
      }
    }
  });

  // Pebbles and small stones on soil and sand.
  forGrid(hood, 16, 8, PERIOD_X / 16 - 1, PERIOD_Y / 8 - 1, 3, 3, 3, (gx, gy, x, y) => {
    if (gridHash(gx, gy, 31, 31, 0x83) < 0.62) return;
    weightsAt(hood, x / CELL_W, y / CELL_H);
    const soil = surfaceWeight(hood, EARTH) + surfaceWeight(hood, SAND);
    if (soil < 0.6) return;
    const cell = dominant();
    const rx = (0.8 + 1.6 * gridHash(gx, gy, 31, 31, 0x85)) * sx;
    pebbles.add(String(cell), x * sx, y * sy, rx, rx * 0.58);
  });

  ctx.lineCap = 'butt';
  ctx.lineWidth = Math.max(0.6, 0.85 * sx);
  for (const [key, list] of blades.lists) {
    const [cell, shade] = key.split(':').map(Number);
    const k = BLADE_SHADES[shade];
    const yellow = shade === 2 ? 0.05 : 0;
    ctx.strokeStyle = css(rgb[cell * 3] * k + yellow, rgb[cell * 3 + 1] * k + yellow * 0.6, rgb[cell * 3 + 2] * k * 0.9, 0.9);
    ctx.beginPath();
    for (let i = 0; i < list.length; i += 6) {
      ctx.moveTo(list[i], list[i + 1]);
      ctx.quadraticCurveTo(list[i + 2], list[i + 3], list[i + 4], list[i + 5]);
    }
    ctx.stroke();
  }

  const FLOWER = ['rgba(250,248,236,0.95)', 'rgba(250,224,110,0.95)', 'rgba(242,160,186,0.95)', 'rgba(196,170,236,0.95)'];
  for (const [key, list] of flowers.lists) {
    ctx.fillStyle = FLOWER[Number(key)];
    ctx.beginPath();
    for (let i = 0; i < list.length; i += 3) {
      ctx.moveTo(list[i] + list[i + 2], list[i + 1]);
      ctx.arc(list[i], list[i + 1], list[i + 2], 0, Math.PI * 2);
    }
    ctx.fill();
  }

  // Pebbles: contact shadow (down-right), body, upper-left highlight.
  const LAYERS: ReadonlyArray<[number, number, number, number, number]> = [
    [0.45, 0.35, 0.3, 0.55, 0], // dx, dy (in radii), shade, alpha, scale
    [0, 0, 1.18, 1, 1],
    [-0.3, -0.35, 1.5, 0.85, 0.45],
  ];
  for (const [key, list] of pebbles.lists) {
    const cell = Number(key);
    const r = rgb[cell * 3] * 0.55 + 0.2;
    const g = rgb[cell * 3 + 1] * 0.55 + 0.19;
    const b = rgb[cell * 3 + 2] * 0.55 + 0.18;
    for (const [ox, oy, k, a, s] of LAYERS) {
      ctx.fillStyle = css(r * k, g * k, b * k, a);
      ctx.beginPath();
      for (let i = 0; i < list.length; i += 4) {
        const rx = list[i + 2] * (s || 1.05);
        const ry = list[i + 3] * (s || 1.05);
        const cx = list[i] + ox * list[i + 2];
        const cy = list[i + 1] + oy * list[i + 3];
        ctx.moveTo(cx + rx, cy);
        ctx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2);
      }
      ctx.fill();
    }
  }
}
