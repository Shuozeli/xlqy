// Carts, carriages, sedan chairs and boats.

import { GOLD, type Geo, IRON, LACQUER, type Pen, TAU, WOOD, count, cylinder, grain, hinted, mixRgb, rgba, shadow, vertical } from './kit';

const INK_DARK = [60, 20, 18] as const;

/** A spoked wooden wheel with an iron tyre. */
function wheel(pen: Pen, g: Geo, x: number, y: number, r: number): void {
  const wood = hinted(WOOD, g.hint, 0.2);
  pen.begin().ell(x, y, r, r * 0.96).shape(rgba(IRON, 0.9), rgba(IRON, 0.5), g.lw);
  pen.begin().ell(x, y, r * 0.86, r * 0.82).fill(rgba(wood, 0.45, 0.9));
  pen.begin().ell(x, y, r * 0.86, r * 0.82).ell(x, y, r * 0.72, r * 0.69).stroke(rgba(wood, 1.05), r * 0.12);
  const spokes = count(6, g.d, 14);
  const spin = g.rng.next() * TAU;
  pen.begin();
  for (let i = 0; i < spokes; i++) {
    const a = spin + (i / spokes) * TAU;
    pen.move(x + Math.cos(a) * r * 0.14, y + Math.sin(a) * r * 0.14).line(x + Math.cos(a) * r * 0.7, y + Math.sin(a) * r * 0.67);
  }
  pen.stroke(rgba(wood, 0.95), Math.max(0.6, r * 0.08));
  pen.begin().circle(x, y, r * 0.16).shape(rgba(IRON, 1.25), rgba(IRON, 0.5), g.lw * 0.6);
  pen.begin().ell(x, y, r * 0.93, r * 0.9, 1.05 * Math.PI, 1.45 * Math.PI).stroke(rgba(IRON, 2, 0.5), Math.max(0.5, r * 0.05));
}

export function paintCart(pen: Pen, g: Geo, covered: boolean): void {
  const wood = hinted(WOOD, g.hint, 0.25);
  const r = Math.min(g.h * (covered ? 0.24 : 0.34), g.w * 0.2);
  const by = g.y1 - r - 1;
  const bedL = g.x0 + g.w * 0.16;
  const bedR = g.x1 - g.w * 0.04;
  const bedT = by - r * 0.55;
  const bedB = by - r * 0.1;
  shadow(pen, g.cx, g.y1 - 2, g.w * 0.46, Math.max(2, r * 0.25));
  // Shafts to the front (left), then the bed with side rails.
  pen.begin().move(bedL + 2, bedB - 1).line(g.x0 + 1, by + r * 0.4).stroke(rgba(wood, 0.7), Math.max(1, r * 0.12));
  pen.begin().rect(bedL, bedT, bedR, bedB).shape(vertical(pen, bedT, bedB, bedL, wood, 1.15, 0.75), rgba(wood, 0.35), g.lw);
  grain(pen, g, bedL, bedT, bedR, bedB, wood, count(2, g.d, 5));
  const posts = count(4, g.d, 10);
  const railT = bedT - r * 0.6;
  pen.begin();
  for (let i = 0; i <= posts; i++) {
    const x = bedL + ((bedR - bedL) * i) / posts;
    pen.move(x, bedT).line(x, railT);
  }
  pen.move(bedL, railT).line(bedR, railT).stroke(rgba(wood, 0.85), Math.max(0.8, r * 0.09));
  if (covered) {
    // Arched cloth cabin.
    const cloth = hinted([70, 96, 132], g.hint, 0.4);
    const cT = Math.max(g.y0 + 2, bedT - g.h * 0.55);
    pen.begin().move(bedL + 2, bedT).bez(bedL, cT, bedR, cT, bedR - 2, bedT).close()
      .shape(pen.linear(bedL, cT, bedR, bedT, [[0, rgba(cloth, 1.3)], [0.6, rgba(cloth, 1)], [1, rgba(cloth, 0.65)]]), rgba(cloth, 0.4), g.lw);
    const ribs = count(3, g.d, 7);
    pen.begin();
    for (let i = 1; i < ribs; i++) {
      const x = bedL + ((bedR - bedL) * i) / ribs;
      pen.move(x, bedT).quad(x, cT + (bedT - cT) * 0.1, x + (x - g.cx) * 0.1, cT + (bedT - cT) * 0.28);
    }
    pen.stroke(rgba(cloth, 0.6, 0.8), Math.max(0.5, g.lw * 0.6));
    const wx = g.cx - g.w * 0.08;
    pen.begin().rect(wx, bedT - (bedT - cT) * 0.55, wx + g.w * 0.14, bedT - (bedT - cT) * 0.2).shape(rgba(mixRgb(cloth, [20, 16, 14], 0.6)), rgba(wood, 0.6), g.lw * 0.8);
  } else if (g.d > 0.6) {
    // Cargo: tied sacks.
    const sacks = count(2, g.d, 4);
    for (let i = 0; i < sacks; i++) {
      const x = bedL + ((bedR - bedL) * (i + 0.5)) / sacks;
      const sr = ((bedR - bedL) / sacks) * 0.42;
      const sack = hinted([196, 176, 132], g.hint, 0.15);
      pen.begin().ell(x, bedT - sr * 0.6, sr, sr * 0.7).shape(pen.radial(x - sr * 0.3, bedT - sr, 0, sr * 1.3, [[0, rgba(sack, 1.25)], [1, rgba(sack, 0.75)]]), rgba(sack, 0.45), g.lw);
    }
  }
  wheel(pen, g, g.x0 + g.w * 0.36, by, r);
  if (g.w > g.h * 1.6) wheel(pen, g, g.x1 - g.w * 0.22, by, r * 0.92);
}

export function paintSedan(pen: Pen, g: Geo): void {
  const lac = hinted(LACQUER, g.hint, 0.2);
  const bw = Math.min(g.w * 0.62, g.h * 0.62);
  const x0 = g.cx - bw / 2;
  const x1 = g.cx + bw / 2;
  const by = g.y1 - g.h * 0.08;
  const roofB = g.y0 + g.h * 0.3;
  shadow(pen, g.cx, g.y1 - 2, g.w * 0.45, Math.max(2, g.h * 0.06));
  // Carrying poles (behind and in front).
  const poleY = by - g.h * 0.28;
  pen.begin().move(g.x0 + 1, poleY + 2).line(g.x1 - 1, poleY - 2).stroke(rgba(WOOD, 0.6), Math.max(1, g.h * 0.03));
  pen.begin().rect(x0, roofB, x1, by).shape(cylinder(pen, x0, x1, by, lac), rgba(lac, 0.35), g.lw);
  // Curtained door with gold trim.
  const dx0 = g.cx - bw * 0.26;
  const dx1 = g.cx + bw * 0.26;
  const curtain = hinted([212, 168, 60], g.hint, 0.1);
  pen.begin().move(dx0, roofB + g.h * 0.08).line(dx1, roofB + g.h * 0.08).line(dx1, by - g.h * 0.06).quad(g.cx, by - g.h * 0.12, dx0, by - g.h * 0.06).close()
    .shape(vertical(pen, roofB, by, g.cx, curtain, 1.2, 0.75), rgba(GOLD, 0.5), g.lw);
  const folds = count(3, g.d, 8);
  pen.begin();
  for (let i = 1; i < folds; i++) {
    const x = dx0 + ((dx1 - dx0) * i) / folds;
    pen.move(x, roofB + g.h * 0.09).quad(x + 1, (roofB + by) / 2, x, by - g.h * 0.09);
  }
  pen.stroke(rgba(curtain, 0.7, 0.6), Math.max(0.5, g.lw * 0.5));
  pen.begin().rect(x0, roofB, x1, roofB + g.h * 0.04).rect(x0, by - g.h * 0.04, x1, by).fill(rgba(GOLD, 1));
  // Curved roof with upturned eaves and a finial.
  const eave = bw * 0.16;
  const roofT = g.y0 + g.h * 0.12;
  pen.begin().move(x0 - eave, roofB - g.h * 0.04).quad(x0, roofB, g.cx, roofT).quad(x1, roofB, x1 + eave, roofB - g.h * 0.04)
    .line(x1, roofB + 1).line(x0, roofB + 1).close()
    .shape(pen.linear(g.cx, roofT, g.cx, roofB, [[0, rgba(lac, 0.8)], [1, rgba(lac, 0.45)]]), rgba(INK_DARK, 1), g.lw);
  pen.begin().ell(g.cx, roofT - g.h * 0.03, g.h * 0.035, g.h * 0.05).shape(rgba(GOLD, 1.2), rgba(GOLD, 0.5), g.lw * 0.6);
  // Front pole stub over the body.
  pen.begin().move(g.x0 + 1, poleY + 3).line(x0 + 2, poleY + 1).move(x1 - 2, poleY - 1).line(g.x1 - 1, poleY - 3).stroke(rgba(WOOD, 0.85), Math.max(1, g.h * 0.03));
}

export function paintBoat(pen: Pen, g: Geo): void {
  const wood = hinted([128, 90, 56], g.hint, 0.2);
  const hullT = g.y0 + g.h * 0.5;
  const hullB = g.y1 - 2;
  const bowL = g.x0 + 1;
  const bowR = g.x1 - 1;
  // Water ripple under the hull.
  pen.begin().ell(g.cx, hullB - 1, g.w * 0.48, Math.max(1.5, g.h * 0.06)).fill(rgba([60, 110, 130], 1, 0.35));
  const hull = () => pen.begin().move(bowL, hullT - g.h * 0.12).quad(g.x0 + g.w * 0.12, hullB, g.cx, hullB)
    .quad(g.x1 - g.w * 0.12, hullB, bowR, hullT - g.h * 0.14).quad(g.cx, hullT + g.h * 0.08, bowL, hullT - g.h * 0.12).close();
  hull().fill(vertical(pen, hullT, hullB, g.cx, wood, 1.15, 0.6));
  const planks = count(3, g.d, 7);
  pen.begin();
  for (let i = 1; i <= planks; i++) {
    const t = i / (planks + 1);
    const y = hullT + (hullB - hullT) * t;
    pen.move(bowL + g.w * 0.06 * (1 + t), y - g.h * 0.1 * (1 - t)).quad(g.cx, y + g.h * 0.08 * t, bowR - g.w * 0.06 * (1 + t), y - g.h * 0.1 * (1 - t));
  }
  pen.stroke(rgba(wood, 0.55, 0.7), Math.max(0.5, g.lw * 0.6));
  hull().stroke(rgba(wood, 0.3), g.lw);
  if (g.d > 0.6) {
    // Bamboo-mat cabin (arched awning).
    const mat = hinted([176, 148, 96], g.hint, 0.15);
    const aL = g.cx - g.w * 0.2;
    const aR = g.cx + g.w * 0.16;
    const aT = g.y0 + g.h * 0.12;
    const aB = hullT + g.h * 0.02;
    pen.begin().move(aL, aB).bez(aL, aT, aR, aT, aR, aB).close().shape(pen.linear(aL, aT, aR, aB, [[0, rgba(mat, 1.25)], [1, rgba(mat, 0.7)]]), rgba(mat, 0.45), g.lw);
    const weave = count(4, g.d, 10);
    pen.begin();
    for (let i = 1; i < weave; i++) {
      const x = aL + ((aR - aL) * i) / weave;
      pen.move(x, aB).line(x, aT + (aB - aT) * 0.25 * Math.abs((x - (aL + aR) / 2) / ((aR - aL) / 2)) ** 2 + 2);
    }
    pen.stroke(rgba(mat, 0.65, 0.6), Math.max(0.4, g.lw * 0.45));
  }
  // Punt pole leaning on the stern.
  pen.begin().move(g.x1 - g.w * 0.12, hullT - g.h * 0.1).line(g.x1 - g.w * 0.32, g.y0 + 1).stroke(rgba(WOOD, 0.75), Math.max(0.7, g.h * 0.02));
}
