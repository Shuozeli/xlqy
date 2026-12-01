// Nets, ladders and the generic decoration fallback (jar / sack / pot).

import { GOLD, type Geo, type Pen, WOOD, count, cylinder, hinted, mixRgb, rgba, shadow } from './kit';

export function paintNet(pen: Pen, g: Geo): void {
  const wood = hinted(WOOD, g.hint, 0.2);
  const twine = hinted([196, 180, 140], g.hint, 0.2);
  const pl = g.x0 + g.w * 0.06;
  const pr = g.x1 - g.w * 0.06;
  const top = g.y0 + g.h * 0.1;
  const pw = Math.max(1.2, g.w * 0.03);
  shadow(pen, g.cx, g.y1 - 2, g.w * 0.45, Math.max(2, g.h * 0.05));
  for (const x of [pl, pr]) pen.begin().move(x, g.y1 - pw - 1).line(x, g.y0 + pw + 1).stroke(cylinder(pen, x - pw, x + pw, g.y0, wood), pw * 2);
  // Sagging diamond mesh hung from a line between the poles.
  const sag = g.h * 0.12;
  const rows = count(4, g.d, 12);
  const cols = count(6, g.d, 18);
  const bottom = g.y1 - g.h * 0.2;
  const at = (u: number, v: number): [number, number] => {
    const x = pl + (pr - pl) * u;
    const y = top + (bottom - top) * v + Math.sin(Math.PI * u) * sag * (0.3 + v);
    return [x, y];
  };
  pen.begin();
  for (let i = -rows; i <= cols; i++) {
    // Two diagonal families.
    for (const dir of [1, -1]) {
      let started = false;
      for (let k = 0; k <= rows; k++) {
        const u = (i + (dir > 0 ? k : rows - k)) / cols;
        if (u < 0 || u > 1) { started = false; continue; }
        const [x, y] = at(u, k / rows);
        if (started) pen.line(x, y);
        else pen.move(x, y);
        started = true;
      }
    }
  }
  pen.stroke(rgba(twine, 0.9, 0.85), Math.max(0.4, g.lw * 0.45));
  pen.begin();
  for (let k = 0; k <= 10; k++) {
    const [x, y] = at(k / 10, 0);
    if (k === 0) pen.move(x, y);
    else pen.line(x, y);
  }
  pen.stroke(rgba(twine, 0.7), Math.max(0.6, g.lw * 0.8));
  // Cork floats along the hem.
  const floats = count(3, g.d, 9);
  pen.begin();
  for (let k = 0; k < floats; k++) {
    const [x, y] = at((k + 0.5) / floats, 1);
    pen.ell(x, y, Math.max(1, g.w * 0.02), Math.max(0.8, g.h * 0.015));
  }
  pen.fill(rgba([200, 150, 80], 1.05));
}

export function paintLadder(pen: Pen, g: Geo, bamboo: boolean): void {
  const wood = hinted(bamboo ? [180, 170, 100] : WOOD, g.hint, 0.25);
  const lean = g.w * 0.18;
  const lw = Math.min(g.w * 0.5, g.h * 0.3);
  const railW = Math.max(1.2, lw * 0.1);
  const bl = g.cx - lw / 2 - lean / 2;
  const br = g.cx + lw / 2 - lean / 2;
  const top = g.y0 + 2;
  const bot = g.y1 - 2;
  shadow(pen, g.cx - lean / 2, bot, lw * 0.8, Math.max(1.5, g.h * 0.03));
  const rungs = Math.max(3, Math.round(((bot - top) / lw) * 2.2 * Math.min(1.5, Math.sqrt(g.d))));
  pen.begin();
  for (let i = 1; i < rungs; i++) {
    const t = i / rungs;
    const y = bot - (bot - top) * t;
    pen.move(bl + lean * t, y).line(br + lean * t, y);
  }
  pen.stroke(rgba(wood, 0.9), Math.max(1, railW * 0.75));
  for (const x of [bl, br]) {
    pen.begin().move(x, bot).line(x + lean, top).stroke(rgba(wood, 0.5), railW + g.lw);
    pen.begin().move(x, bot).line(x + lean, top).stroke(rgba(wood, 1.05), railW);
    pen.begin().move(x - railW * 0.25, bot).line(x + lean - railW * 0.25, top).stroke(rgba(wood, 1.4, 0.7), Math.max(0.4, railW * 0.3));
  }
}

/** Fallback: a glazed jar, a tied sack or a flower pot, by seed. */
export function paintDecoration(pen: Pen, g: Geo): void {
  const kind = g.seed % 3;
  const c = mixRgb(kind === 1 ? [196, 172, 128] : [120, 140, 150], g.hint, 0.5);
  const s = Math.min(g.w * 0.45, g.h * 0.45);
  const by = g.y1 - 2;
  shadow(pen, g.cx + s * 0.2, by, s * 1.1, Math.max(1.5, s * 0.22));
  if (kind === 1) {
    pen.begin().move(g.cx - s * 0.2, by - s * 1.5).quad(g.cx - s * 1.1, by - s * 0.9, g.cx - s * 0.8, by).line(g.cx + s * 0.8, by)
      .quad(g.cx + s * 1.1, by - s * 0.9, g.cx + s * 0.2, by - s * 1.5).close()
      .shape(pen.radial(g.cx - s * 0.35, by - s * 0.9, 0, s * 1.3, [[0, rgba(c, 1.3)], [1, rgba(c, 0.7)]]), rgba(c, 0.4), g.lw);
    pen.begin().move(g.cx - s * 0.3, by - s * 1.45).line(g.cx + s * 0.3, by - s * 1.45).stroke(rgba([120, 80, 50]), Math.max(1, s * 0.1));
    pen.begin().move(g.cx - s * 0.2, by - s * 1.5).line(g.cx - s * 0.3, by - s * 1.9).move(g.cx + s * 0.2, by - s * 1.5).line(g.cx + s * 0.35, by - s * 1.85).stroke(rgba(c, 0.9), Math.max(0.8, s * 0.1));
    return;
  }
  // Jar or pot: rounded body with a glaze highlight.
  const top = by - s * 1.7;
  pen.begin().move(g.cx - s * 0.35, top).quad(g.cx - s * 1.15, by - s * 1.1, g.cx - s * 0.45, by).line(g.cx + s * 0.45, by)
    .quad(g.cx + s * 1.15, by - s * 1.1, g.cx + s * 0.35, top).close()
    .shape(pen.radial(g.cx - s * 0.35, by - s * 1.15, 0, s * 1.4, [[0, rgba(c, 1.45)], [0.5, rgba(c, 1)], [1, rgba(c, 0.6)]]), rgba(c, 0.35), g.lw);
  pen.begin().ell(g.cx, top, s * 0.4, s * 0.12).shape(rgba(c, 0.55), rgba(c, 0.35), g.lw * 0.8);
  pen.begin().ell(g.cx - s * 0.45, by - s * 1.05, s * 0.1, s * 0.28).fill('rgba(255,255,255,0.35)');
  if (kind === 2) {
    // Flowers in the pot.
    const n = Math.max(3, Math.round(3 * Math.sqrt(g.d)));
    for (let i = 0; i < n; i++) {
      const fx = g.cx + (i - (n - 1) / 2) * s * 0.35;
      const fy = top - s * (0.4 + 0.3 * g.rng.next());
      pen.begin().move(g.cx, top).quad(fx, top - s * 0.1, fx, fy).stroke(rgba([70, 120, 60]), Math.max(0.5, s * 0.05));
      pen.begin().circle(fx, fy, s * 0.14).fill(rgba(i % 2 ? [230, 90, 110] : [240, 200, 90]));
      pen.begin().circle(fx, fy, s * 0.05).fill(rgba(GOLD, 1.2));
    }
  } else if (g.d > 0.8) {
    pen.begin().ell(g.cx, by - s * 0.95, s * 0.72, s * 0.08, 0, Math.PI).stroke(rgba(c, 0.6, 0.8), Math.max(0.5, g.lw * 0.6));
  }
}
