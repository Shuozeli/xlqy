// Lights: paper lanterns, stone lanterns, torches, bare flames and light
// rays. Each glows with a radial halo whose strength flickers by frame.

import { GOLD, type Geo, LACQUER, type Pen, STONE, WOOD, count, cylinder, hinted, rgba, shadow, vertical } from './kit';

/** Flicker factor ~0.6..1 for this frame (seeded phase). */
export function flicker(g: Geo): number {
  const p = (g.seed % 997) * 0.013;
  return 0.76 + 0.16 * Math.sin(g.frame * 1.7 + p) + 0.08 * Math.sin(g.frame * 3.3 + p * 2.1);
}

/** Soft additive-looking glow (warm), radius `r`, strength `k`. */
export function halo(pen: Pen, x: number, y: number, r: number, k: number, warm: readonly [number, number, number] = [255, 196, 110]): void {
  const c = `${warm[0]},${warm[1]},${warm[2]}`;
  const g = pen.radial(x, y, 0, r, [[0, `rgba(${c},${(0.55 * k).toFixed(3)})`], [0.45, `rgba(${c},${(0.2 * k).toFixed(3)})`], [1, `rgba(${c},0)`]]);
  pen.begin().circle(x, y, r).fill(g);
}

/** A layered teardrop flame standing on (x, by), height fh. */
export function flame(pen: Pen, g: Geo, x: number, by: number, fh: number): void {
  const f = flicker(g);
  const sway = Math.sin(g.frame * 2.1 + g.seed) * fh * 0.08;
  const layers: ReadonlyArray<readonly [number, string]> = [
    [1, `rgba(214,70,30,${(0.85 * f).toFixed(3)})`],
    [0.72, 'rgba(250,150,40,0.95)'],
    [0.45, 'rgba(255,230,140,1)'],
  ];
  for (const [s, color] of layers) {
    const h = fh * s * (0.88 + 0.12 * f);
    const w = fh * 0.32 * s;
    pen.begin().move(x, by).bez(x - w * 1.4, by - h * 0.35, x - w * 0.3 + sway, by - h * 0.8, x + sway * 1.5, by - h)
      .bez(x + w * 0.4 + sway, by - h * 0.75, x + w * 1.4, by - h * 0.35, x, by).fill(color);
  }
}

function paperLantern(pen: Pen, g: Geo, x0: number, y: number, rx: number, ry: number): void {
  const f = flicker(g);
  // A gentle sway in the breeze.
  const x = x0 + Math.sin(g.frame * 0.7 + g.seed) * rx * 0.08;
  const paper = hinted(LACQUER, g.hint, 0.25);
  halo(pen, x, y, Math.min(g.w, g.h) * 0.5, f);
  pen.begin().ell(x, y, rx, ry).fill(pen.radial(x - rx * 0.2, y - ry * 0.1, 0, rx * 1.1, [[0, rgba([255, 214, 140], 1, 0.95 * f + 0.05)], [0.55, rgba(paper, 1.35)], [1, rgba(paper, 0.7)]]));
  const ribs = count(3, g.d, 7);
  pen.begin();
  for (let i = 1; i < ribs; i++) {
    const t = i / ribs;
    const ex = rx * Math.cos(Math.PI * (1 - t));
    pen.move(x + ex * 0.25, y - ry + 1).quad(x + ex * 1.25, y, x + ex * 0.25, y + ry - 1);
  }
  pen.stroke(rgba(paper, 0.55, 0.6), Math.max(0.4, g.lw * 0.5));
  pen.begin().ell(x, y, rx, ry).stroke(rgba(paper, 0.4), g.lw);
  const cap = Math.max(1, ry * 0.16);
  pen.begin().rect(x - rx * 0.42, y - ry - cap * 0.6, x + rx * 0.42, y - ry + cap * 0.6).rect(x - rx * 0.36, y + ry - cap * 0.6, x + rx * 0.36, y + ry + cap * 0.6).fill(rgba(GOLD, 0.95));
  // Tassel.
  pen.begin().move(x, y + ry + cap).line(x, y + ry + ry * 0.55).stroke(rgba(LACQUER, 0.9), Math.max(0.6, rx * 0.12));
}

export function paintLantern(pen: Pen, g: Geo): void {
  const rx = Math.min(g.w * 0.3, g.h * 0.22);
  const ry = rx * 0.82;
  if (g.h > g.w * 1.8) {
    // On a post with a bracket.
    const px = g.cx - rx * 1.2;
    shadow(pen, px, g.y1 - 2, rx, Math.max(1.5, rx * 0.25));
    pen.begin().move(px, g.y1 - 1).line(px, g.y0 + 2).line(g.cx + rx * 0.2, g.y0 + 2).stroke(rgba(WOOD, 0.7), Math.max(1, rx * 0.14));
    pen.begin().move(g.cx, g.y0 + 2).line(g.cx, g.y0 + ry * 0.5 + 2).stroke(rgba([40, 30, 24]), Math.max(0.5, g.lw * 0.5));
    paperLantern(pen, g, g.cx, g.y0 + ry * 1.6 + 2, rx, ry);
    return;
  }
  pen.begin().move(g.cx, g.y0 + 1).line(g.cx, g.y0 + g.h * 0.45 - ry).stroke(rgba([40, 30, 24]), Math.max(0.5, g.lw * 0.5));
  paperLantern(pen, g, g.cx, g.y0 + g.h * 0.45, rx, ry);
}

export function paintStoneLantern(pen: Pen, g: Geo): void {
  const c = hinted(STONE, g.hint, 0.4);
  const f = flicker(g);
  const lw = Math.min(g.w * 0.6, g.h * 0.42);
  const l = g.cx - lw / 2;
  const r = g.cx + lw / 2;
  const fireT = g.y0 + g.h * 0.32;
  const fireB = g.y0 + g.h * 0.52;
  shadow(pen, g.cx, g.y1 - 2, lw * 0.8, Math.max(2, g.h * 0.05));
  halo(pen, g.cx, (fireT + fireB) / 2, Math.min(g.w, g.h) * 0.5, f);
  pen.begin().rect(g.cx - lw * 0.14, fireB, g.cx + lw * 0.14, g.y1 - g.h * 0.1).shape(cylinder(pen, l, r, fireB, c), rgba(c, 0.4), g.lw);
  pen.begin().rect(l + lw * 0.1, g.y1 - g.h * 0.1, r - lw * 0.1, g.y1 - 2).shape(vertical(pen, g.y1 - g.h * 0.1, g.y1, g.cx, c), rgba(c, 0.4), g.lw);
  pen.begin().rect(l + lw * 0.12, fireT, r - lw * 0.12, fireB).shape(cylinder(pen, l, r, fireT, c), rgba(c, 0.4), g.lw);
  pen.begin().rect(g.cx - lw * 0.16, fireT + (fireB - fireT) * 0.2, g.cx + lw * 0.16, fireB - (fireB - fireT) * 0.15)
    .fill(pen.radial(g.cx, (fireT + fireB) / 2, 0, lw * 0.25, [[0, `rgba(255,236,170,${f.toFixed(3)})`], [1, 'rgba(230,130,40,0.9)']]));
  pen.begin().move(l - lw * 0.08, fireT).quad(g.cx, fireT - g.h * 0.1, g.cx, g.y0 + g.h * 0.1).quad(g.cx, fireT - g.h * 0.1, r + lw * 0.08, fireT).close()
    .shape(vertical(pen, g.y0, fireT, g.cx, c, 1.2, 0.75), rgba(c, 0.4), g.lw);
  pen.begin().circle(g.cx, g.y0 + g.h * 0.08, Math.max(1, lw * 0.07)).fill(rgba(c, 1.1));
}

export function paintTorch(pen: Pen, g: Geo, bare: boolean): void {
  const f = flicker(g);
  const fh = bare ? g.h * 0.9 : g.h * 0.4;
  const fireY = bare ? g.y1 - 2 : g.y0 + fh + 2;
  halo(pen, g.cx, fireY - fh * 0.45, Math.min(g.w, g.h) * 0.5, f, [255, 170, 80]);
  if (!bare) {
    const sw = Math.max(1.5, Math.min(g.w * 0.14, g.h * 0.05));
    pen.begin().move(g.cx - sw, fireY).line(g.cx + sw, fireY).line(g.cx + sw * 0.6, g.y1 - 1).line(g.cx - sw * 0.6, g.y1 - 1).close()
      .shape(cylinder(pen, g.cx - sw, g.cx + sw, fireY, WOOD), rgba(WOOD, 0.4), g.lw * 0.7);
    pen.begin().rect(g.cx - sw * 1.2, fireY - sw * 0.2, g.cx + sw * 1.2, fireY + sw * 1.6).fill(rgba([70, 50, 36]));
  }
  flame(pen, g, g.cx, fireY, Math.min(fh, g.w * 1.6));
  // Sparks.
  const sparks = count(2, g.d, 8);
  pen.begin();
  for (let i = 0; i < sparks; i++) {
    const t = ((g.frame * 0.13 + i / sparks + g.rng.next() * 0.2) % 1);
    pen.circle(g.cx + (g.rng.next() - 0.5) * fh * 0.6, fireY - fh * (0.8 + t * 0.5), Math.max(0.5, g.lw * 0.5));
  }
  pen.fill(`rgba(255,220,140,${(0.8 * f).toFixed(3)})`);
}

export function paintRays(pen: Pen, g: Geo): void {
  const f = flicker(g);
  const beams = count(3, g.d, 7);
  for (let i = 0; i < beams; i++) {
    const t = (i + 0.5) / beams;
    const x = g.x0 + g.w * (0.1 + 0.8 * t);
    const wTop = g.w * 0.04;
    const wBot = g.w * (0.08 + 0.06 * g.rng.next());
    const a = (0.16 + 0.1 * Math.sin(g.frame * 0.9 + i * 1.7)) * f;
    const grad = pen.linear(x, g.y0, x, g.y1, [[0, `rgba(255,246,210,${a.toFixed(3)})`], [1, 'rgba(255,246,210,0)']]);
    pen.begin().poly([x - wTop, g.y0 + 1, x + wTop, g.y0 + 1, x + wBot + g.w * 0.06, g.y1 - 1, x - wBot + g.w * 0.06, g.y1 - 1]).fill(grad);
  }
}
