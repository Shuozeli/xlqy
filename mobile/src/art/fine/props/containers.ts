// Barrels, crates and wood piles.

import { type Geo, IRON, type Pen, WOOD, count, cylinder, grain, hinted, rgba, shadow, vertical } from './kit';

/** One barrel standing on (cx, by) with body width bw and height bh. */
function barrel(pen: Pen, g: Geo, cx: number, by: number, bw: number, bh: number): void {
  const wood = hinted(WOOD, g.hint, 0.25);
  const rx = bw / 2;
  const lidRy = Math.max(1.5, rx * 0.28);
  const top = by - bh + lidRy;
  const bottom = by - lidRy;
  const bulge = rx * 0.14;
  shadow(pen, cx + rx * 0.2, by - lidRy * 0.4, rx * 1.25, lidRy * 1.1);
  // Body: bulging staves.
  const mid = (top + bottom) / 2;
  const body = () => pen.begin().move(cx + rx - bulge, top)
    .quad(cx + rx + bulge, mid, cx + rx - bulge, bottom)
    .ell(cx, bottom, rx - bulge, lidRy, 0, Math.PI)
    .quad(cx - rx - bulge, mid, cx - rx + bulge, top)
    .close();
  const bodyFill = cylinder(pen, cx - rx, cx + rx, top, wood);
  body().fill(bodyFill);
  // Staves.
  const staves = count(5, g.d, 14);
  pen.begin();
  for (let i = 1; i < staves; i++) {
    const t = i / staves;
    const x = cx - rx + bulge + (bw - 2 * bulge) * t;
    const swell = (t - 0.5) * 2 * bulge * 1.6;
    pen.move(x, top + lidRy * Math.sin(Math.PI * t) * 0.9).quad(x + swell, (top + bottom) / 2, x, bottom + lidRy * Math.sin(Math.PI * t) * 0.9);
  }
  pen.stroke(rgba(wood, 0.55, 0.7), Math.max(0.5, g.lw * 0.6));
  // Iron hoops.
  const hoops = g.d > 1.2 ? [0.12, 0.42, 0.62, 0.9] : [0.15, 0.85];
  for (const f of hoops) {
    const y = top + (bottom - top) * f;
    const ex = rx + bulge * Math.sin(Math.PI * f) - bulge;
    const hh = Math.max(1, bh * 0.035);
    pen.begin().ell(cx, y, ex + 0.5, lidRy, 0, Math.PI).ell(cx, y - hh, ex + 0.5, lidRy, Math.PI, 0, true)
      .fill(cylinder(pen, cx - rx, cx + rx, y, IRON));
    pen.begin().ell(cx, y - hh * 0.2, ex, lidRy, 0.15 * Math.PI, 0.85 * Math.PI).stroke(rgba(IRON, 2.1, 0.55), Math.max(0.4, g.lw * 0.4));
  }
  body().stroke(rgba(wood, 0.32), g.lw);
  // Lid with ring grain.
  pen.begin().ell(cx, top, rx - bulge, lidRy).shape(pen.linear(cx - rx, top - lidRy, cx + rx, top + lidRy, [[0, rgba(wood, 1.3)], [1, rgba(wood, 0.8)]]), rgba(wood, 0.35), g.lw);
  const rings = count(2, g.d, 5);
  pen.begin();
  for (let i = 1; i <= rings; i++) pen.ell(cx + rx * 0.05, top, (rx - bulge) * i / (rings + 1.2), lidRy * i / (rings + 1.2));
  pen.stroke(rgba(wood, 0.7, 0.45), Math.max(0.4, g.lw * 0.4));
}

export function paintBarrels(pen: Pen, g: Geo): void {
  const wide = g.w > g.h * 1.3;
  const n = wide ? Math.min(3, Math.floor(g.w / (g.h * 0.7))) : 1;
  const bw = Math.min(g.w / n * 0.9, g.h * 0.78);
  for (let i = 0; i < n; i++) {
    const cx = g.x0 + (g.w / n) * (i + 0.5);
    barrel(pen, g, cx, g.y1 - 1 - (i % 2) * g.h * 0.04, bw * (0.92 + 0.08 * g.rng.next()), Math.min(g.h * 0.96, bw * 1.3));
  }
}

/** An isometric crate: front face (w x h), side face depth `dp`. */
function crate(pen: Pen, g: Geo, x: number, by: number, w: number, h: number, dp: number): void {
  const wood = hinted([164, 122, 74], g.hint, 0.25);
  const ty = by - h;
  const sx = dp;
  const sy = dp * 0.55;
  const front = [x, ty, x + w, ty, x + w, by, x, by];
  const side = [x + w, ty, x + w + sx, ty - sy, x + w + sx, by - sy, x + w, by];
  const topF = [x, ty, x + sx, ty - sy, x + w + sx, ty - sy, x + w, ty];
  pen.begin().poly(front).shape(vertical(pen, ty, by, x, wood, 1.08, 0.82), rgba(wood, 0.35), g.lw);
  pen.begin().poly(side).shape(vertical(pen, ty, by, x, wood, 0.8, 0.55), rgba(wood, 0.3), g.lw);
  pen.begin().poly(topF).shape(rgba(wood, 1.28), rgba(wood, 0.4), g.lw);
  // Planks on the front, battens on the edges, a diagonal brace.
  const planks = count(3, g.d, 7);
  pen.begin();
  for (let i = 1; i < planks; i++) pen.move(x, ty + (h * i) / planks).line(x + w, ty + (h * i) / planks);
  pen.stroke(rgba(wood, 0.58, 0.8), Math.max(0.5, g.lw * 0.6));
  grain(pen, g, x + w * 0.08, ty, x + w * 0.92, by, wood, count(3, g.d, 10));
  const bt = Math.max(1.5, w * 0.08);
  for (const bx of [x, x + w - bt]) pen.begin().rect(bx, ty, bx + bt, by).shape(rgba(wood, 0.9), rgba(wood, 0.35), g.lw * 0.7);
  pen.begin().move(x + bt, by - bt * 0.6).line(x + w - bt, ty + bt * 0.6).stroke(rgba(wood, 0.8), bt * 0.8);
  if (g.d > 1) {
    pen.begin();
    for (const [nx, ny] of [[x + bt / 2, ty + bt], [x + w - bt / 2, ty + bt], [x + bt / 2, by - bt], [x + w - bt / 2, by - bt]]) pen.circle(nx, ny, Math.max(0.6, bt * 0.18));
    pen.fill(rgba(IRON, 1.2));
  }
}

export function paintCrates(pen: Pen, g: Geo): void {
  const stack = g.h > g.w * 0.9 && g.d > 0.7;
  const n = g.w > g.h * 1.5 ? 2 : 1;
  const dp = Math.min(g.w, g.h) * 0.22;
  const cw = (g.w - dp - 2) / n;
  const ch = stack ? (g.h - dp * 0.55 - 2) / 2 : Math.min(g.h - dp * 0.55 - 2, cw * 0.9);
  shadow(pen, g.cx, g.y1 - 2, g.w * 0.5, Math.max(2, g.h * 0.06));
  for (let i = 0; i < n; i++) crate(pen, g, g.x0 + 1 + i * cw, g.y1 - 1, cw * 0.97, ch, i === n - 1 ? dp : dp * 0.3);
  if (stack) crate(pen, g, g.x0 + 1 + cw * 0.12, g.y1 - 1 - ch, cw * 0.8, ch * 0.92, dp * 0.85);
}

export function paintWoodPile(pen: Pen, g: Geo): void {
  const wood = hinted([150, 104, 62], g.hint, 0.2);
  const bark = hinted([92, 64, 42], g.hint, 0.15);
  const rows = Math.max(2, Math.min(5, Math.round(g.h / Math.max(8, g.w / 5))));
  const r = Math.min(g.h / (rows * 1.85 + 0.4), g.w / (rows * 2.1 + 1));
  shadow(pen, g.cx, g.y1 - r * 0.3, g.w * 0.48, r * 0.6);
  for (let row = 0; row < rows; row++) {
    const n = rows - row;
    const y = g.y1 - r - 1 - row * r * 1.72;
    for (let i = 0; i < n; i++) {
      const x = g.cx - (n - 1) * r * 1.02 + i * r * 2.04 + (g.rng.next() - 0.5) * r * 0.2;
      const rr = r * (0.9 + 0.12 * g.rng.next());
      // Bark side receding up-right, then the cut end.
      const dx = rr * 0.9;
      pen.begin().move(x, y - rr).line(x + dx, y - rr - dx * 0.5).line(x + dx, y + rr - dx * 0.5).line(x, y + rr).close()
        .fill(vertical(pen, y - rr, y + rr, x, bark, 1.1, 0.7));
      pen.begin().circle(x, y, rr).shape(pen.radial(x - rr * 0.3, y - rr * 0.3, 0, rr * 1.2, [[0, rgba(wood, 1.32)], [1, rgba(wood, 0.82)]]), rgba(bark, 0.6), g.lw);
      const rings = count(1.5, g.d, 4);
      pen.begin();
      for (let k = 1; k <= rings; k++) pen.circle(x + rr * 0.05, y + rr * 0.04, (rr * k) / (rings + 1));
      pen.stroke(rgba(wood, 0.66, 0.6), Math.max(0.4, g.lw * 0.4));
    }
  }
}
