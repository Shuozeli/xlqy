// Small animated critters: butterflies, birds, fish (pose by frame).

import { type Geo, type Pen, count, hinted, mixRgb, pick, rgba } from './kit';

const WINGS: ReadonlyArray<readonly [number, number, number]> = [
  [240, 170, 60], [120, 170, 230], [236, 236, 220], [220, 110, 150], [170, 120, 220],
];

export function paintButterfly(pen: Pen, g: Geo): void {
  const wing = hinted(pick(g, WINGS), g.hint, 0.2);
  const s = Math.min(g.w, g.h) * 0.42;
  const phase = g.frame * 1.3 + (g.seed % 101) * 0.1;
  const flap = 0.25 + 0.75 * Math.abs(Math.cos(phase));
  const x = g.cx + Math.sin(phase * 0.5) * g.w * 0.05;
  const y = g.y0 + g.h * 0.5 + Math.sin(phase) * g.h * 0.06;
  for (const side of [-1, 1]) {
    const fx = x + side * s * 0.95 * flap;
    // Fore wing, hind wing.
    pen.begin().move(x, y - s * 0.05).bez(x + side * s * 0.3 * flap, y - s * 0.95, fx, y - s * 0.85, fx, y - s * 0.3).quad(x + side * s * 0.5 * flap, y, x, y).close()
      .shape(pen.radial(x + side * s * 0.4 * flap, y - s * 0.4, 0, s, [[0, rgba(wing, 1.25)], [0.7, rgba(wing, 1)], [1, rgba(wing, 0.55)]]), rgba(wing, 0.35), g.lw * 0.7);
    pen.begin().move(x, y).bez(x + side * s * 0.7 * flap, y + s * 0.1, x + side * s * 0.65 * flap, y + s * 0.7, x + side * s * 0.25 * flap, y + s * 0.6).quad(x + side * s * 0.05, y + s * 0.3, x, y).close()
      .shape(rgba(wing, 0.9), rgba(wing, 0.35), g.lw * 0.7);
    if (g.d > 0.6) {
      pen.begin().circle(x + side * s * 0.55 * flap, y - s * 0.45, s * 0.1).circle(x + side * s * 0.35 * flap, y + s * 0.35, s * 0.07).fill(rgba(mixRgb(wing, [40, 30, 50], 0.6)));
    }
  }
  pen.begin().ell(x, y + s * 0.1, s * 0.07, s * 0.42).fill(rgba([50, 40, 36]));
  pen.begin().move(x, y - s * 0.3).quad(x - s * 0.15, y - s * 0.6, x - s * 0.28, y - s * 0.72).move(x, y - s * 0.3).quad(x + s * 0.15, y - s * 0.6, x + s * 0.28, y - s * 0.72)
    .stroke(rgba([50, 40, 36]), Math.max(0.4, g.lw * 0.4));
}

export function paintBird(pen: Pen, g: Geo): void {
  const body = hinted([120, 96, 76], g.hint, 0.35);
  const s = Math.min(g.w * 0.45, g.h * 0.5);
  const phase = g.frame * 1.1 + (g.seed % 89) * 0.2;
  const flying = g.seed % 3 !== 0;
  const x = g.cx;
  const y = g.y0 + g.h * (flying ? 0.5 : 0.62) + (flying ? Math.sin(phase) * g.h * 0.05 : 0);
  if (!flying) {
    pen.begin().move(x - s * 0.1, y + s * 0.35).line(x - s * 0.12, g.y1 - 2).move(x + s * 0.1, y + s * 0.35).line(x + s * 0.12, g.y1 - 2).stroke(rgba([190, 140, 70]), Math.max(0.5, g.lw * 0.6));
  }
  // Body, tail, head, beak, eye.
  pen.begin().move(x + s * 0.2, y).bez(x + s * 0.3, y + s * 0.45, x - s * 0.5, y + s * 0.4, x - s * 0.95, y + s * 0.1).quad(x - s * 0.3, y - s * 0.2, x + s * 0.2, y).close()
    .shape(pen.linear(x, y - s * 0.3, x, y + s * 0.4, [[0, rgba(body, 1.2)], [1, rgba(mixRgb(body, [230, 220, 200], 0.5), 1)]]), rgba(body, 0.4), g.lw * 0.7);
  // Perched birds bob the head and peck.
  const bob = flying ? 0 : Math.max(0, Math.sin(phase * 1.5)) * s * 0.12;
  pen.begin().circle(x + s * 0.32, y - s * 0.12 + bob, s * 0.2).shape(rgba(body, 0.95), rgba(body, 0.4), g.lw * 0.7);
  pen.begin().poly([x + s * 0.5, y - s * 0.16 + bob, x + s * 0.72, y - s * 0.08 + bob, x + s * 0.5, y - s * 0.04 + bob]).fill(rgba([220, 170, 70]));
  pen.begin().circle(x + s * 0.38, y - s * 0.16 + bob, Math.max(0.5, s * 0.045)).fill(rgba([20, 16, 14]));
  // Wing: flapping when flying, folded when perched.
  const lift = flying ? Math.sin(phase * 2.4) : -0.3 + 0.08 * Math.sin(phase * 0.9);
  const wy = y - s * 0.75 * lift;
  pen.begin().move(x + s * 0.05, y).quad(x - s * 0.2, wy - s * 0.15, x - s * 0.55, wy).quad(x - s * 0.35, y + s * 0.1, x + s * 0.05, y).close()
    .shape(rgba(body, 0.75), rgba(body, 0.35), g.lw * 0.6);
  if (g.d > 0.8) {
    const n = count(3, g.d, 6);
    pen.begin();
    for (let i = 1; i <= n; i++) {
      const t = i / (n + 1);
      pen.move(x + s * 0.05 - s * 0.6 * t, y + s * 0.02 - (y - wy) * t * 0.8).line(x - s * 0.6 * t, y + s * 0.08);
    }
    pen.stroke(rgba(body, 0.5, 0.6), Math.max(0.4, g.lw * 0.4));
  }
}

export function paintFish(pen: Pen, g: Geo): void {
  const scale = hinted([226, 120, 60], g.hint, 0.35);
  const s = Math.min(g.w * 0.42, g.h * 0.8);
  const phase = g.frame * 1.6 + (g.seed % 97) * 0.15;
  const sway = Math.sin(phase) * s * 0.22;
  const x = g.cx + Math.sin(phase * 0.5) * g.w * 0.04;
  const y = g.y0 + g.h * 0.5;
  // Ripple ring.
  pen.begin().ell(x, y + s * 0.1, s * 1.05, s * 0.32).stroke(rgba([220, 236, 240], 1, 0.35 + 0.15 * Math.sin(phase)), Math.max(0.5, g.lw * 0.6));
  // Tail fin swaying.
  pen.begin().move(x - s * 0.6, y).quad(x - s * 0.85, y - s * 0.1 + sway * 0.5, x - s * 1.0, y - s * 0.32 + sway).line(x - s * 0.92, y + sway * 0.5)
    .line(x - s * 1.0, y + s * 0.3 + sway).quad(x - s * 0.85, y + s * 0.1 + sway * 0.5, x - s * 0.6, y).close()
    .shape(rgba(scale, 1.1, 0.9), rgba(scale, 0.5), g.lw * 0.6);
  // Body.
  const body = () => pen.begin().move(x + s * 0.7, y).bez(x + s * 0.5, y - s * 0.38, x - s * 0.3, y - s * 0.36 + sway * 0.2, x - s * 0.62, y)
    .bez(x - s * 0.3, y + s * 0.32 + sway * 0.2, x + s * 0.5, y + s * 0.34, x + s * 0.7, y).close();
  body().fill(pen.linear(x, y - s * 0.35, x, y + s * 0.35, [[0, rgba(scale, 1.25)], [0.6, rgba(scale, 1)], [1, rgba(mixRgb(scale, [250, 240, 220], 0.6))]]));
  if (g.d > 0.7) {
    const n = count(4, g.d, 10);
    pen.begin();
    for (let i = 0; i < n; i++) {
      const t = (i + 0.5) / n;
      const sx = x + s * 0.35 - s * 0.85 * t;
      pen.ell(sx, y - s * 0.02, s * 0.07, s * 0.16 * Math.sin(Math.PI * (0.2 + 0.7 * (1 - t))), -0.5 * Math.PI, 0.5 * Math.PI);
    }
    pen.stroke(rgba(scale, 0.7, 0.55), Math.max(0.4, g.lw * 0.4));
  }
  body().stroke(rgba(scale, 0.45), g.lw * 0.7);
  pen.begin().move(x + s * 0.05, y - s * 0.3).quad(x - s * 0.1, y - s * 0.55, x - s * 0.3, y - s * 0.3).fill(rgba(scale, 0.9, 0.85));
  pen.begin().circle(x + s * 0.48, y - s * 0.06, Math.max(0.5, s * 0.06)).fill(rgba([20, 16, 14]));
  pen.begin().circle(x + s * 0.47, y - s * 0.08, Math.max(0.3, s * 0.02)).fill('rgba(255,255,255,0.9)');
}
