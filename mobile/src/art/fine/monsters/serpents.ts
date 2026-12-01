// Snakes (S-coiled body, raised neck, cobra hood, flicking tongue, dorsal
// diamonds) and Chinese dragons / jiao (arching scaled body with belly
// plates, dorsal spines, small clawed legs, antlers, whiskers and mane).

import { alpha, mix, shade, type Rgba } from '../../color';
import type { Pt } from './kit';
import { claws, eyes, horn, scales, teeth } from './parts';
import { lieFlat, react, type Sc } from './scene';

type Node = [number, number, number, number];

/** A body chain (f, l, h, radius) drawn as one outlined, lit tube group with belly band and scales. */
export function chain(sc: Sc, nodes: readonly Node[], color: Rgba, belly: Rgba | null, scale: number): Pt[] {
  const { rig, pen, pal } = sc;
  const P = nodes.map(([f, l, h]) => rig.p(f, l, h));
  pen.begin();
  for (let i = 0; i < P.length - 1; i++) pen.tube(P[i].x, P[i].y, nodes[i][3], P[i + 1].x, P[i + 1].y, nodes[i + 1][3]);
  pen.body(color);
  pen.inside(() => {
    if (belly) {
      pen.begin().line(P.flatMap((p, i) => [p.x, p.y + nodes[i][3] * 0.6]), true).ink(belly, Math.max(1, nodes[Math.floor(nodes.length / 2)][3] * 0.8));
    }
    pen.begin().line(P.flatMap((p, i) => [p.x, p.y - nodes[i][3] * 0.45]), true).ink(alpha(mix(color, [1, 1, 1, 1], 0.45), 0.5), Math.max(0.6, nodes[0][3] * 0.25));
    if (sc.det > 0.5 && scale > 0) {
      let x0 = Infinity;
      let x1 = -Infinity;
      let y0 = Infinity;
      let y1 = -Infinity;
      for (const p of P) {
        x0 = Math.min(x0, p.x);
        x1 = Math.max(x1, p.x);
        y0 = Math.min(y0, p.y);
        y1 = Math.max(y1, p.y);
      }
      const r = nodes[1][3];
      scales(pen, (x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2 + r, (y1 - y0) / 2 + r, scale, alpha(shade(pal.dark, 0.6), 0.45), 0.45);
    }
  });
  return P;
}

export function snake(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieFlat(sc, 0.5, true);
  react(sc, 10);
  const rig = sc.rig;
  const hood = /眼镜|蟒王|王/.test(sc.name);
  const thick = /蟒/.test(sc.name) ? 1.4 : 1;
  const strike = Math.max(mo.strike, 0);
  const n = 16;
  const ground: Node[] = [];
  const neck: Node[] = [];
  for (let i = 0; i < n; i++) {
    const s = i / (n - 1);
    const r = (6.5 - s * 4.5) * thick;
    const wave = Math.sin(s * 9 - mo.t * (mo.gait ? 2 : 0.6)) * 16 * Math.min(1, s * 2.5);
    const f = 18 - s * 70 + strike * 14 * (1 - s);
    if (s < 0.3 && !mo.dead) {
      const up = (0.3 - s) / 0.3;
      neck.push([f + up * 6, wave * 0.3, r + up * (36 - strike * 10) + Math.sin(mo.t) * up * 2, r]);
    } else ground.push([f, wave, r, r]);
  }
  if (neck.length) ground.unshift(neck[neck.length - 1]);
  else neck.push(ground[0], ground[1]);
  const gc = rig.p(-20, 0, 4);
  L.add(gc.d, () => {
    const P = chain(sc, ground, pal.base, pal.belly, 3.2);
    pen.begin();
    for (let i = 1; i < P.length - 1; i += 2) pen.ellipse(P[i].x, P[i].y - ground[i][3] * 0.35, ground[i][3] * 0.55, ground[i][3] * 0.3);
    pen.paint(alpha(shade(pal.dark, 0.45), 0.7));
  });
  const head = neck[0];
  const hp = rig.p(head[0], head[1], head[2]);
  L.add(rig.p(neck[neck.length - 1][0], 0, 4).d + 0.1, () => {
    chain(sc, neck.slice().reverse(), pal.base, pal.belly, 0);
    if (hood && !mo.dead) {
      const hc = rig.p(head[0] - 5, head[1], head[2] - 8);
      pen.begin().ellipse(hc.x, hc.y, 7 + 6 * Math.abs(rig.vy), 11);
      pen.body(shade(pal.base, 0.9));
      if (rig.vis(1, 0, 0) > 0.2) {
        pen.begin().ellipse(hc.x - 3, hc.y - 2, 2, 2.6).ellipse(hc.x + 3, hc.y - 2, 2, 2.6).paint(alpha(pal.belly, 0.9));
      }
    }
  });
  L.add(Math.max(hp.d, rig.p(neck[neck.length - 1][0], 0, 4).d) + 0.2, () => {
    const r = 6.2 * thick;
    const snout = rig.p(head[0] + 8, head[1], head[2] - 1.5);
    const open = strike > 0.2 ? strike : 0;
    if (open) {
      const jaw = rig.p(head[0] + 7, head[1], head[2] - 4 - open * 6);
      pen.begin().tube(hp.x, hp.y + 2, r * 0.6, jaw.x, jaw.y, r * 0.3).body(shade(pal.base, 0.85));
      if (Math.abs(rig.vx) > 0.3) teeth(pen, snout.x - rig.vx * 1.5, snout.y + 1.5, snout.x - rig.vx * 4.5, snout.y + 1.2, 2, 2.6);
    }
    pen.begin().ellipse(hp.x, hp.y, r * (0.9 + 0.2 * Math.abs(rig.vx)), r * 0.8).tube(hp.x, hp.y, r * 0.75, snout.x, snout.y, r * 0.45);
    pen.body(mix(pal.base, pal.belly, 0.1));
    eyes(sc, head[0] + 1, head[1], head[2] + 1.5, r * 0.8, r * 0.27, { slit: true, spread: 0.75, up: 0.4, brow: true });
    if (!mo.dead && (mo.ph < 0.3 || open)) {
      const t0 = rig.p(head[0] + 10, head[1], head[2] - 2);
      const t1 = rig.p(head[0] + 16, head[1] - 1, head[2] - 3);
      const t2 = rig.p(head[0] + 16, head[1] + 1, head[2] - 1);
      pen.begin().line([snout.x, snout.y, t0.x, t0.y, t1.x, t1.y]).line([t0.x, t0.y, t2.x, t2.y]).ink([0.85, 0.12, 0.15, 1], 0.8);
    }
    sc.crown = { x: hp.x, y: hp.y - r, r: 4.5, d: hp.d };
  });
}

export function dragon(sc: Sc): void {
  const { pen, pal, mo, L } = sc;
  if (mo.dead) lieFlat(sc, 0.4, true);
  react(sc, 10, 0.15);
  const rig = sc.rig;
  const jiao = /蛟|蜕|螭/.test(sc.name);
  const n = 18;
  const nodes: Node[] = [];
  for (let i = 0; i < n; i++) {
    const s = i / (n - 1);
    const arch = mo.dead ? 0 : Math.sin(s * Math.PI * 2.2 - mo.t) * 13 * (1 - s * 0.3);
    nodes.push([30 - s * 92, Math.sin(s * 5 + mo.t) * 6 * s, (mo.dead ? 7 : 34 - s * 18) + arch, 8.5 - s * 6.5]);
  }
  const spikes = (P: Pt[]) => {
    pen.begin();
    for (let i = 1; i < P.length - 1; i += 1) {
      const r = nodes[i][3];
      const x = P[i].x;
      const y = P[i].y - r * 0.85;
      pen.poly([x - r * 0.45, y + 1.5, x - rig.vx * r * 0.4, y - r * 0.75, x + r * 0.45, y + 1.5]);
    }
    pen.body(mix(pal.accent, [0.9, 0.3, 0.15, 1], 0.4), { lwk: 0.5 });
  };
  const legAt = [3, 9];
  for (const i of legAt) for (const side of [-1, 1]) {
    const [f, l, h, r] = nodes[i];
    const top = rig.p(f, l + side * r * 0.6, h - r * 0.3);
    L.add(top.d, () => {
      const reach = i === 3 && side > 0 ? Math.max(mo.strike, 0) * 10 : 0;
      const kn = rig.p(f + 4 + reach, l + side * r * 1.2, h - r - 4 + reach * 0.5);
      const ft = rig.p(f + 6 + reach * 1.5, l + side * r * 1.3, Math.max(0.5, h - r - 12 + reach));
      pen.begin().tube(top.x, top.y, 2.8, kn.x, kn.y, 2.2).tube(kn.x, kn.y, 2.2, ft.x, ft.y, 1.6).body(shade(pal.base, rig.vis(0, side, 0) < 0 ? 0.78 : 0.95));
      claws(pen, ft.x, ft.y, rig.fwd()[0] || 0.2, 0.4, 3, pal.horn);
    });
  }
  const body = rig.p(-20, 0, 26);
  L.add(body.d, () => {
    const P = chain(sc, nodes, pal.base, mix(pal.belly, [1, 0.85, 0.45, 1], 0.4), 3.4);
    spikes(P);
    const tail = P[P.length - 1];
    pen.begin().poly([tail.x, tail.y, tail.x - rig.vx * 10 - 3, tail.y - 7, tail.x - rig.vx * 12 + 2, tail.y + 4], true).body(pal.accent, { lwk: 0.6 });
  });
  const [hf0, hl, hh0] = nodes[0];
  const hf = hf0 + 6 + Math.max(mo.strike, 0) * 6;
  const hh = hh0 + 10;
  const hp = rig.p(hf, hl, hh);
  L.add(Math.max(hp.d, body.d) + 0.3, () => {
    const nk = rig.p(hf0, hl, hh0);
    const sn = rig.p(hf + 11, hl, hh - 2);
    const open = Math.max(mo.strike, 0);
    // Mane.
    pen.begin();
    for (let i = 0; i < 7; i++) {
      const a = rig.p(hf - 4 - i * 1.5, hl, hh + 3 - i * 2);
      const t = rig.p(hf - 14 - i * 2, hl + Math.sin(mo.t + i) * 2, hh + 6 - i * 3 + Math.sin(mo.t * 2 + i) * 2);
      pen.line([a.x, a.y, (a.x + t.x) / 2, (a.y + t.y) / 2 - 2, t.x, t.y], true);
    }
    pen.ink(mix(pal.accent, [1, 0.5, 0.2, 1], 0.4), 2.2);
    pen.begin().tube(nk.x, nk.y, 7.5, hp.x, hp.y, 7).body(pal.base);
    if (open > 0.1) {
      const jaw = rig.p(hf + 9, hl, hh - 6 - open * 7);
      pen.begin().tube(hp.x, hp.y + 3, 4, jaw.x, jaw.y, 2.4).body(shade(pal.base, 0.85));
      if (Math.abs(rig.vx) > 0.3) teeth(pen, sn.x - rig.vx * 2, sn.y + 2.2, hp.x + rig.vx * 3, hp.y + 3, 3, 2.4);
    }
    pen.begin().circle(hp.x, hp.y, 7.5).tube(hp.x, hp.y, 6, sn.x, sn.y, 4);
    pen.body(mix(pal.base, pal.belly, 0.12));
    if (!jiao) {
      for (const side of [-1, 1]) {
        const a = rig.p(hf - 2, hl + side * 3.5, hh + 5);
        const m = rig.p(hf - 9, hl + side * 6, hh + 13);
        horn(pen, a, m, 2, pal.horn, -rig.vx * 3, 2);
        const br = rig.p(hf - 13, hl + side * 8, hh + 15);
        pen.begin().line([m.x, m.y, br.x, br.y]).ink(shade(pal.horn, 0.6), 1.2);
      }
    }
    pen.begin();
    for (const side of [-1, 1]) {
      const a = rig.p(hf + 10, hl + side * 2.5, hh - 1);
      const t = rig.p(hf + 2 - Math.sin(mo.t + side) * 3, hl + side * 10, hh - 9 + Math.cos(mo.t) * 2);
      pen.line([a.x, a.y, (a.x + t.x) / 2 + 3, (a.y + t.y) / 2 - 3, t.x, t.y], true);
    }
    pen.ink(mix(pal.horn, [1, 0.9, 0.5, 1], 0.4), 0.8);
    eyes(sc, hf + 2, hl, hh + 2.5, 7.5, 2, { slit: true, glow: sc.boss, spread: 0.7, brow: true });
    sc.crown = { x: hp.x, y: hp.y - 8, r: 5, d: hp.d };
  });
}
