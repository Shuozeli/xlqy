// Stone pieces: pillars (plain and dragon-wound), statues, steles (on a
// turtle for 龟碑) and tombstones. Carved faces stay blank (no text).

import { type Geo, type Pen, STONE, count, cylinder, hinted, mixRgb, rgba, shadow, vertical } from './kit';

function stoneOf(g: Geo): readonly [number, number, number] {
  return hinted(STONE, g.hint, 0.45);
}

/** Speckles and a couple of hairline cracks on a stone face. */
function weathering(pen: Pen, g: Geo, x0: number, y0: number, x1: number, y1: number, c: readonly [number, number, number]): void {
  const n = count(6, g.d, 40);
  pen.begin();
  for (let i = 0; i < n; i++) pen.circle(x0 + (x1 - x0) * g.rng.next(), y0 + (y1 - y0) * g.rng.next(), Math.max(0.4, g.lw * 0.35));
  pen.fill(rgba(c, 0.62, 0.5));
  if (g.d < 0.8) return;
  pen.begin();
  for (let i = 0; i < 2; i++) {
    let x = x0 + (x1 - x0) * (0.2 + 0.6 * g.rng.next());
    let y = y0 + (y1 - y0) * (0.1 + 0.3 * g.rng.next());
    pen.move(x, y);
    for (let k = 0; k < 3; k++) {
      x += (g.rng.next() - 0.5) * (x1 - x0) * 0.2;
      y += (y1 - y0) * 0.1;
      pen.line(x, y);
    }
  }
  pen.stroke(rgba(c, 0.5, 0.6), Math.max(0.4, g.lw * 0.4));
}

export function paintPillar(pen: Pen, g: Geo, dragon: boolean): void {
  const c = stoneOf(g);
  const pw = Math.min(g.w * 0.5, g.h * 0.22);
  const l = g.cx - pw / 2;
  const r = g.cx + pw / 2;
  const capH = Math.max(2, g.h * 0.07);
  const baseH = Math.max(2, g.h * 0.08);
  const top = g.y0 + capH + 1;
  const bot = g.y1 - baseH - 1;
  shadow(pen, g.cx + pw * 0.2, g.y1 - 2, pw * 1.2, Math.max(2, pw * 0.25));
  pen.begin().rect(g.cx - pw * 0.8, bot, g.cx + pw * 0.8, g.y1 - 1).shape(cylinder(pen, g.cx - pw, g.cx + pw, bot, c), rgba(c, 0.4), g.lw);
  pen.begin().rect(l, top, r, bot).shape(cylinder(pen, l, r, top, c), rgba(c, 0.4), g.lw);
  // Flutes.
  const flutes = count(3, g.d, 8);
  pen.begin();
  for (let i = 1; i < flutes; i++) {
    const x = l + (pw * i) / flutes;
    pen.move(x, top + 2).line(x, bot - 2);
  }
  pen.stroke(rgba(c, 0.7, 0.5), Math.max(0.4, g.lw * 0.5));
  weathering(pen, g, l, top, r, bot, c);
  if (dragon) {
    // A scaled body coiling round the shaft: front loops drawn as bands.
    const body = hinted([186, 160, 96], g.hint, 0.2);
    const turns = 2 + Math.floor(g.d);
    const thick = pw * 0.28;
    for (let i = 0; i < turns; i++) {
      const y = top + ((bot - top) * (i + 0.5)) / turns;
      const dy = ((bot - top) / turns) * 0.35;
      pen.begin().move(l - thick * 0.3, y + dy).bez(g.cx - pw * 0.2, y + dy * 1.6, g.cx + pw * 0.2, y - dy * 0.4, r + thick * 0.3, y - dy)
        .stroke(pen.linear(g.cx, y - thick, g.cx, y + thick, [[0, rgba(body, 1.3)], [1, rgba(body, 0.6)]]), thick);
      if (g.d > 1) {
        pen.begin();
        const n = count(4, g.d, 10);
        for (let k = 1; k < n; k++) {
          const t = k / n;
          pen.circle(l + pw * t, y + dy - dy * 2 * t + Math.sin(t * Math.PI) * dy * 0.2, thick * 0.12);
        }
        pen.fill(rgba(body, 0.6, 0.7));
      }
    }
    // Head near the top with an open jaw and a pearl.
    const hy = top + (bot - top) * 0.08;
    pen.begin().ell(r - pw * 0.05, hy, pw * 0.34, pw * 0.22).shape(rgba(body, 1.05), rgba(body, 0.4), g.lw);
    pen.begin().circle(r + pw * 0.15, hy - pw * 0.05, pw * 0.07).fill(rgba([30, 20, 10]));
    pen.begin().circle(l - pw * 0.1, hy - pw * 0.15, pw * 0.14).fill(pen.radial(l - pw * 0.13, hy - pw * 0.2, 0, pw * 0.16, [[0, 'rgba(255,250,230,1)'], [1, 'rgba(230,200,120,1)']]));
  }
  pen.begin().rect(g.cx - pw * 0.7, g.y0 + 1, g.cx + pw * 0.7, top).shape(vertical(pen, g.y0, top, g.cx, c, 1.25, 0.8), rgba(c, 0.4), g.lw);
}

export function paintStele(pen: Pen, g: Geo, turtle: boolean, tomb: boolean): void {
  const c = stoneOf(g);
  const sw = Math.min(g.w * (turtle ? 0.42 : 0.6), g.h * 0.5);
  const l = g.cx - sw / 2;
  const r = g.cx + sw / 2;
  const baseT = turtle ? g.y1 - g.h * 0.3 : g.y1 - g.h * 0.12;
  const top = g.y0 + (tomb ? g.h * 0.3 : 1);
  shadow(pen, g.cx + sw * 0.15, g.y1 - 2, Math.max(sw, g.w * 0.45), Math.max(2, g.h * 0.06));
  if (tomb) {
    // Earth mound behind the headstone.
    const soil = hinted([116, 98, 70], g.hint, 0.3);
    pen.begin().ell(g.cx, g.y1 - g.h * 0.2, g.w * 0.48, g.h * 0.24, Math.PI, 2 * Math.PI).close().fill(vertical(pen, g.y1 - g.h * 0.44, g.y1, g.cx, soil, 1.2, 0.7));
  }
  if (turtle) {
    // Bixi: domed shell with hex plates, head forward (left), feet.
    const shellC = mixRgb(c, [110, 120, 100], 0.25);
    const sx = g.cx;
    const sy = g.y1 - g.h * 0.16;
    pen.begin().ell(sx - g.w * 0.4, sy + g.h * 0.02, g.w * 0.1, g.h * 0.07).shape(rgba(shellC, 1.05), rgba(shellC, 0.4), g.lw);
    pen.begin().ell(sx, sy, g.w * 0.36, g.h * 0.15).shape(pen.radial(sx - g.w * 0.12, sy - g.h * 0.08, 0, g.w * 0.4, [[0, rgba(shellC, 1.3)], [1, rgba(shellC, 0.65)]]), rgba(shellC, 0.4), g.lw);
    const plates = count(4, g.d, 9);
    pen.begin();
    for (let i = 0; i < plates; i++) {
      const t = (i + 0.5) / plates;
      pen.ell(sx - g.w * 0.3 + g.w * 0.6 * t, sy - g.h * 0.02 * Math.sin(t * Math.PI), g.w * 0.035, g.h * 0.03);
    }
    pen.stroke(rgba(shellC, 0.6, 0.7), Math.max(0.5, g.lw * 0.6));
  } else {
    pen.begin().rect(l - sw * 0.18, baseT, r + sw * 0.18, g.y1 - 2).shape(vertical(pen, baseT, g.y1, g.cx, c, 1.15, 0.7), rgba(c, 0.4), g.lw);
  }
  // Slab with a rounded top and a recessed (blank) panel.
  const slabB = turtle ? g.y1 - g.h * 0.26 : baseT;
  const round = sw * (tomb ? 0.5 : 0.22);
  const slab = () => pen.begin().move(l, slabB).line(l, top + round).quad(l, top, l + round, top).line(r - round, top).quad(r, top, r, top + round).line(r, slabB).close();
  slab().fill(pen.linear(l, top, r, slabB, [[0, rgba(c, 1.22)], [0.6, rgba(c, 0.98)], [1, rgba(c, 0.7)]]));
  slab().stroke(rgba(c, 0.4), g.lw);
  const m = sw * 0.16;
  pen.begin().rect(l + m, top + round + m * 0.5, r - m, slabB - m).shape(rgba(c, 0.86), rgba(c, 0.62), Math.max(0.5, g.lw * 0.7));
  pen.begin().move(l + m, slabB - m).line(r - m, slabB - m).line(r - m, top + round + m * 0.5).stroke(rgba(c, 1.35, 0.7), Math.max(0.5, g.lw * 0.6));
  weathering(pen, g, l, top, r, slabB, c);
}

export function paintStatue(pen: Pen, g: Geo): void {
  const c = stoneOf(g);
  const fw = Math.min(g.w * 0.5, g.h * 0.36);
  const pedT = g.y1 - g.h * 0.2;
  shadow(pen, g.cx + fw * 0.2, g.y1 - 2, fw * 1.1, Math.max(2, g.h * 0.05));
  pen.begin().rect(g.cx - fw * 0.75, pedT, g.cx + fw * 0.75, g.y1 - 2).shape(vertical(pen, pedT, g.y1, g.cx, c, 1.15, 0.7), rgba(c, 0.4), g.lw);
  pen.begin().rect(g.cx - fw * 0.8, pedT, g.cx + fw * 0.8, pedT + Math.max(1.5, g.h * 0.03)).fill(rgba(c, 1.3));
  // Robed figure: flared robe, sleeves, head with topknot.
  const headR = fw * 0.2;
  const headY = g.y0 + headR + 2 + headR * 0.6;
  const shoulder = headY + headR * 1.4;
  const robe = () => pen.begin().move(g.cx - fw * 0.22, shoulder).quad(g.cx - fw * 0.55, shoulder + (pedT - shoulder) * 0.4, g.cx - fw * 0.5, pedT)
    .line(g.cx + fw * 0.5, pedT).quad(g.cx + fw * 0.55, shoulder + (pedT - shoulder) * 0.4, g.cx + fw * 0.22, shoulder).close();
  robe().fill(cylinder(pen, g.cx - fw * 0.55, g.cx + fw * 0.55, shoulder, c));
  robe().stroke(rgba(c, 0.4), g.lw);
  const folds = count(3, g.d, 7);
  pen.begin();
  for (let i = 1; i <= folds; i++) {
    const x = g.cx - fw * 0.4 + (fw * 0.8 * i) / (folds + 1);
    pen.move(x * 0.9 + g.cx * 0.1, shoulder + (pedT - shoulder) * 0.35).quad(x + fw * 0.03, (shoulder + pedT) / 2 + fw * 0.1, x, pedT - 1);
  }
  pen.stroke(rgba(c, 0.66, 0.7), Math.max(0.5, g.lw * 0.6));
  // Joined hands / sleeves across the chest.
  pen.begin().ell(g.cx, shoulder + (pedT - shoulder) * 0.3, fw * 0.3, fw * 0.12).shape(rgba(c, 1.08), rgba(c, 0.45), g.lw * 0.8);
  pen.begin().circle(g.cx, headY, headR).shape(pen.radial(g.cx - headR * 0.4, headY - headR * 0.4, 0, headR * 1.3, [[0, rgba(c, 1.3)], [1, rgba(c, 0.75)]]), rgba(c, 0.4), g.lw);
  pen.begin().ell(g.cx, headY - headR * 1.05, headR * 0.4, headR * 0.35).shape(rgba(c, 1.1), rgba(c, 0.45), g.lw * 0.7);
  weathering(pen, g, g.cx - fw * 0.4, shoulder, g.cx + fw * 0.4, pedT, c);
}
