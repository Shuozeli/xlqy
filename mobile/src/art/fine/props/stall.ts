// Market stalls, signboards / banners / notice boards (no text) and carpets.

import { GOLD, type Geo, LACQUER, type Pen, WOOD, count, cylinder, grain, hinted, mixRgb, pick, rgba, shadow, vertical } from './kit';

const CLOTH: ReadonlyArray<readonly [number, number, number]> = [
  [178, 52, 44], [52, 94, 150], [196, 150, 60], [64, 120, 88], [150, 70, 120],
];
const GOODS: ReadonlyArray<readonly [number, number, number]> = [
  [214, 120, 52], [190, 60, 50], [230, 196, 90], [120, 160, 70], [150, 110, 180], [228, 226, 210],
];

export function paintStall(pen: Pen, g: Geo): void {
  const wood = hinted(WOOD, g.hint, 0.2);
  const cloth = hinted(pick(g, CLOTH), g.hint, 0.15);
  const tableT = g.y0 + g.h * 0.55;
  const tableB = g.y1 - g.h * 0.12;
  const l = g.x0 + g.w * 0.06;
  const r = g.x1 - g.w * 0.06;
  shadow(pen, g.cx, g.y1 - 2, g.w * 0.48, Math.max(2, g.h * 0.07));
  // Posts and table.
  const post = Math.max(1, g.w * 0.025);
  const awnB = g.y0 + g.h * 0.26;
  pen.begin().rect(l, awnB, l + post, g.y1 - 2).rect(r - post, awnB, r, g.y1 - 2).shape(cylinder(pen, l, r, awnB, wood), rgba(wood, 0.35), g.lw * 0.6);
  pen.begin().rect(l, tableT, r, tableB).shape(vertical(pen, tableT, tableB, l, wood, 1.15, 0.7), rgba(wood, 0.35), g.lw);
  grain(pen, g, l, tableT, r, tableB, wood, count(2, g.d, 6));
  pen.begin().rect(l, tableT, r, tableT + Math.max(1.5, g.h * 0.03)).fill(rgba(wood, 1.35));
  // Goods on the counter: jars, fruit heaps, cloth bolts.
  const items = count(3, g.d, 10);
  const span = (r - l) / items;
  for (let i = 0; i < items; i++) {
    const x = l + span * (i + 0.5);
    const c = pick(g, GOODS);
    const kind = Math.floor(g.rng.next() * 3);
    const s = Math.min(span * 0.42, g.h * 0.12);
    if (kind === 0) {
      pen.begin().move(x - s * 0.5, tableT).quad(x - s * 1.1, tableT - s * 1.1, x - s * 0.35, tableT - s * 1.6).line(x + s * 0.35, tableT - s * 1.6)
        .quad(x + s * 1.1, tableT - s * 1.1, x + s * 0.5, tableT).close()
        .shape(pen.radial(x - s * 0.4, tableT - s, 0, s * 1.4, [[0, rgba(c, 1.4)], [1, rgba(c, 0.6)]]), rgba(c, 0.4), g.lw * 0.7);
    } else if (kind === 1) {
      const n = g.d > 1 ? 6 : 3;
      for (let k = 0; k < n; k++) {
        const fx = x + (k % 3 - 1) * s * 0.55;
        const fy = tableT - s * 0.4 - Math.floor(k / 3) * s * 0.5;
        pen.begin().circle(fx, fy, s * 0.36).shape(pen.radial(fx - s * 0.12, fy - s * 0.12, 0, s * 0.4, [[0, rgba(c, 1.45)], [1, rgba(c, 0.75)]]), rgba(c, 0.45), g.lw * 0.5);
      }
    } else {
      pen.begin().rect(x - s, tableT - s * 0.8, x + s, tableT).shape(vertical(pen, tableT - s, tableT, x, c, 1.25, 0.8), rgba(c, 0.45), g.lw * 0.6);
      pen.begin().move(x - s * 0.3, tableT - s * 0.8).line(x - s * 0.3, tableT).stroke(rgba(c, 0.6), g.lw * 0.6);
    }
  }
  // Striped awning with a scalloped edge.
  const awnT = g.y0 + 1;
  pen.begin().move(l - post, awnB).line(g.cx - g.w * 0.3, awnT).line(g.cx + g.w * 0.3, awnT).line(r + post, awnB).close()
    .shape(vertical(pen, awnT, awnB, g.cx, cloth, 1.2, 0.85), rgba(cloth, 0.4), g.lw);
  const stripes = count(4, g.d, 10);
  pen.begin();
  for (let i = 0; i < stripes; i += 2) {
    const t0 = i / stripes;
    const t1 = (i + 1) / stripes;
    const top = (t: number) => g.cx - g.w * 0.3 + g.w * 0.6 * t;
    const bot = (t: number) => l - post + (r - l + 2 * post) * t;
    pen.move(top(t0), awnT).line(top(t1), awnT).line(bot(t1), awnB).line(bot(t0), awnB).close();
  }
  pen.fill(rgba(mixRgb(cloth, [245, 236, 214], 0.75), 1, 0.9));
  const scallops = count(5, g.d, 16);
  const sw = (r - l + 2 * post) / scallops;
  pen.begin();
  for (let i = 0; i < scallops; i++) {
    const x = l - post + sw * (i + 0.5);
    pen.ell(x, awnB, sw / 2, Math.max(1, sw * 0.35), 0, Math.PI);
  }
  pen.fill(rgba(cloth, 0.85));
}

export function paintSign(pen: Pen, g: Geo, name: string): void {
  const wood = hinted(WOOD, g.hint, 0.25);
  if (/幌子/.test(name) || (g.h > g.w * 1.6 && !/告示/.test(name))) {
    // Hanging cloth banner on a pole with a gently waving lower edge.
    const cloth = hinted(pick(g, CLOTH), g.hint, 0.35);
    const px = g.x0 + g.w * 0.12;
    pen.begin().move(px, g.y1 - 1).line(px, g.y0 + 1).stroke(cylinder(pen, px - 2, px + 2, g.y0, wood), Math.max(1.2, g.w * 0.06));
    pen.begin().move(px, g.y0 + g.h * 0.06).line(g.x1 - 1, g.y0 + g.h * 0.06).stroke(rgba(wood, 0.8), Math.max(1, g.w * 0.04));
    const bl = px + g.w * 0.08;
    const br = g.x1 - g.w * 0.06;
    const bt = g.y0 + g.h * 0.08;
    const bb = g.y0 + g.h * 0.78;
    const wave = Math.sin(g.frame * 0.5 + g.seed) * g.w * 0.04;
    pen.begin().move(bl, bt).line(br, bt).quad(br + wave, (bt + bb) / 2, br - wave, bb).line((bl + br) / 2, bb - g.h * 0.06).line(bl, bb).close()
      .shape(pen.linear(bl, bt, br, bb, [[0, rgba(cloth, 1.25)], [0.5, rgba(cloth, 1)], [1, rgba(cloth, 0.7)]]), rgba(cloth, 0.4), g.lw);
    pen.begin().rect(bl + (br - bl) * 0.18, bt + g.h * 0.06, br - (br - bl) * 0.18, bb - g.h * 0.14).stroke(rgba(GOLD, 1, 0.8), Math.max(0.6, g.lw * 0.8));
    return;
  }
  if (/告示/.test(name)) {
    // Notice board: plank board on legs under a little roof, blank sheets.
    const bt = g.y0 + g.h * 0.16;
    const bb = g.y0 + g.h * 0.72;
    shadow(pen, g.cx, g.y1 - 2, g.w * 0.42, Math.max(2, g.h * 0.05));
    pen.begin().rect(g.x0 + g.w * 0.14, bt, g.x0 + g.w * 0.2, g.y1 - 2).rect(g.x1 - g.w * 0.2, bt, g.x1 - g.w * 0.14, g.y1 - 2).fill(rgba(wood, 0.75));
    pen.begin().rect(g.x0 + g.w * 0.06, bt, g.x1 - g.w * 0.06, bb).shape(vertical(pen, bt, bb, g.cx, wood, 1.1, 0.75), rgba(wood, 0.35), g.lw);
    grain(pen, g, g.x0 + g.w * 0.06, bt, g.x1 - g.w * 0.06, bb, wood, count(3, g.d, 8));
    const sheets = count(2, g.d, 5);
    for (let i = 0; i < sheets; i++) {
      const sx = g.x0 + g.w * (0.12 + (0.76 * i) / sheets);
      const sw = (g.w * 0.76) / sheets - g.w * 0.03;
      const tilt = (g.rng.next() - 0.5) * g.h * 0.03;
      pen.begin().poly([sx, bt + g.h * 0.05 + tilt, sx + sw, bt + g.h * 0.05 - tilt, sx + sw, bb - g.h * 0.06, sx, bb - g.h * 0.05]).shape(rgba([236, 226, 196]), rgba([150, 130, 100]), g.lw * 0.5);
    }
    pen.begin().move(g.x0 + 1, bt).line(g.cx, g.y0 + 1).line(g.x1 - 1, bt).close().shape(rgba([70, 62, 58]), rgba([40, 34, 30]), g.lw);
    return;
  }
  // Framed plaque: lacquered board, gold frame, blank inner panel.
  const lac = hinted(/招牌/.test(name) ? [44, 36, 32] : LACQUER, g.hint, 0.25);
  const t = g.y0 + g.h * 0.1;
  const b = g.y1 - g.h * 0.1;
  const fr = Math.max(1.5, Math.min(g.w, g.h) * 0.09);
  pen.begin().rect(g.x0 + 1, t, g.x1 - 1, b).shape(pen.linear(g.x0, t, g.x1, b, [[0, rgba(GOLD, 1.3)], [0.5, rgba(GOLD, 1)], [1, rgba(GOLD, 0.6)]]), rgba(GOLD, 0.4), g.lw);
  pen.begin().rect(g.x0 + 1 + fr, t + fr, g.x1 - 1 - fr, b - fr).shape(vertical(pen, t, b, g.cx, lac, 1.25, 0.8), rgba(GOLD, 0.5), g.lw * 0.7);
  if (g.d > 0.8) {
    pen.begin().rect(g.x0 + 1 + fr * 1.6, t + fr * 1.6, g.x1 - 1 - fr * 1.6, b - fr * 1.6).stroke(rgba(GOLD, 0.9, 0.6), Math.max(0.5, g.lw * 0.5));
  }
  pen.begin().move(g.x0 + fr * 2, t + fr * 1.3).line(g.x1 - fr * 3, t + fr * 1.3).stroke(rgba(lac, 1.7, 0.4), Math.max(0.5, g.lw * 0.6));
}

export function paintCarpet(pen: Pen, g: Geo): void {
  const base = hinted([150, 40, 40], g.hint, 0.45);
  const trim = mixRgb(base, [230, 190, 100], 0.6);
  const inset = (k: number) => [g.cx, g.y0 + 1 + g.h * k, g.x1 - 1 - g.w * k, g.y0 + g.h / 2, g.cx, g.y1 - 1 - g.h * k, g.x0 + 1 + g.w * k, g.y0 + g.h / 2];
  pen.begin().poly(inset(0)).shape(pen.linear(g.x0, g.y0, g.x1, g.y1, [[0, rgba(base, 1.2)], [1, rgba(base, 0.75)]]), rgba(base, 0.4), g.lw);
  pen.begin().poly(inset(0.08)).stroke(rgba(trim, 1), Math.max(1, Math.min(g.w, g.h) * 0.03));
  pen.begin().poly(inset(0.16)).stroke(rgba(trim, 0.8, 0.8), Math.max(0.5, g.lw * 0.6));
  pen.begin().poly(inset(0.33)).shape(rgba(mixRgb(base, [40, 50, 90], 0.5)), rgba(trim, 1), g.lw);
  pen.begin().ell(g.cx, g.y0 + g.h / 2, g.w * 0.08, g.h * 0.08).fill(rgba(trim, 1.1));
  if (g.d > 0.8) {
    const dots = count(6, g.d, 20);
    pen.begin();
    for (let i = 0; i < dots; i++) {
      const t = i / dots;
      const k = 0.24;
      const pts = inset(k);
      const side = Math.floor(t * 4);
      const f = t * 4 - side;
      const ax = pts[side * 2];
      const ay = pts[side * 2 + 1];
      const bx = pts[((side + 1) % 4) * 2];
      const by = pts[((side + 1) % 4) * 2 + 1];
      pen.circle(ax + (bx - ax) * f, ay + (by - ay) * f, Math.max(0.6, Math.min(g.w, g.h) * 0.012));
    }
    pen.fill(rgba(trim, 1.2));
  }
}
