// Four-legged species: proportions for the quadruped body plus their head
// ornaments (manes, horns, antlers, tusks, trunks, spines).

import { alpha, mix, shade } from '../../color';
import { horn, strokes } from './parts';
import { quadruped, type HeadGeo, type Quad } from './quadruped';
import type { Sc } from './scene';

const BASE: Quad = {
  len: 22, chest: 15, hip: 13, leg: 30, legR: 4.2, neck: 10, neckUp: 22, head: 11,
  snout: 11, snoutR: 5, ear: 'point', earS: 11, tail: 'bushy', tailL: 28, coat: 'fur', paw: 'claw',
};

const q = (o: Partial<Quad>): Quad => ({ ...BASE, ...o });

export function canine(sc: Sc): void {
  const fox = /狐|貂/.test(sc.name);
  const nine = /九尾/.test(sc.name);
  quadruped(sc, fox ? q({ len: 20, chest: 13, hip: 11, leg: 28, legR: 3.4, head: 10, snout: 12, snoutR: 4, earS: 14, tailL: 36 }) : q({ coat: /狼/.test(sc.name) ? 'shag' : 'fur' }), (s, g, layer) => {
    if (layer === 'back' && (sc.boss || /神|狼王/.test(sc.name))) mane(s, g, 1.15);
    if (layer === 'back' && nine) fans(s, g);
  });
}

export function feline(sc: Sc): void {
  const lion = /狮/.test(sc.name);
  const coat = /豹/.test(sc.name) ? 'spot' : /虎|斑/.test(sc.name) ? 'stripe' : 'fur';
  quadruped(sc, q({ len: 25, chest: 15, hip: 13, leg: 28, legR: 4.8, neck: 7, neckUp: 18, head: 12, snout: 6, snoutR: 6, ear: 'round', earS: 7, tail: lion ? 'tuft' : 'thin', tailL: 38, coat, slit: true }), (s, g, layer) => {
    if (layer === 'back' && (lion || sc.boss)) mane(s, g, 1.35);
  });
}

export function bear(sc: Sc): void {
  quadruped(sc, q({ len: 24, chest: 22, hip: 20, leg: 24, legR: 7, neck: 5, neckUp: 14, head: 14, snout: 8, snoutR: 6.5, ear: 'round', earS: 6, tail: 'short', tailL: 8, coat: 'shag' }));
}

export function rabbit(sc: Sc): void {
  const r = sc.rig;
  if (!sc.mo.dead && sc.mo.gait) r.dh += Math.max(0, Math.sin(sc.mo.t)) * 10;
  quadruped(sc, q({ len: 13, chest: 15, hip: 18, leg: 16, legR: 4.5, neck: 3, neckUp: 26, head: 13, snout: 4, snoutR: 5, ear: 'long', earS: 30, tail: 'short', tailL: 6, coat: 'fur' }), (s, g, layer) => {
    if (layer === 'front') {
      const p = s.rig.p(g.tf, 0, g.th - 3);
      if (s.rig.vis(1, 0, 0) > 0.2) {
        s.pen.begin().ellipse(p.x - 0.9, p.y + 1.2, 0.8, 1.4).ellipse(p.x + 0.9, p.y + 1.2, 0.8, 1.4);
        s.pen.body([0.98, 0.96, 0.92, 1], { lwk: 0.4 });
      }
    }
  });
}

export function rat(sc: Sc): void {
  const hedgehog = /刺猬/.test(sc.name);
  quadruped(sc, q({ len: 22, chest: 17, hip: 19, leg: 13, legR: 3.4, neck: 2, neckUp: 12, head: 11, snout: 12, snoutR: 4.5, ear: 'round', earS: 7, tail: hedgehog ? 'short' : 'thin', tailL: 40, coat: hedgehog ? 'shag' : 'fur' }), (s, g, layer) => {
    if (layer === 'body' && hedgehog) spines(s, g);
  });
}

export function croc(sc: Sc): void {
  const lizard = /蜥/.test(sc.name);
  quadruped(sc, q({ len: lizard ? 20 : 30, chest: 12, hip: 12, leg: 8, legR: 4, neck: 4, neckUp: 2, head: 9, snout: lizard ? 9 : 24, snoutR: 5, ear: 'none', earS: 0, tail: 'heavy', tailL: lizard ? 40 : 46, coat: 'scale', sprawl: 0.6, slit: true, flat: true }), (s, g, layer) => {
    if (layer === 'body' && sc.det > 0.6) ridge(s, g);
  });
}

export function beast(sc: Sc): void {
  quadruped(sc, q({ len: 26, chest: 18, hip: 16, leg: 28, legR: 5.5, neck: 8, neckUp: 16, head: 13, snout: 9, snoutR: 6.5, ear: 'point', earS: 8, tail: 'tuft', tailL: 34, coat: 'shag' }), (s, g, layer) => {
    if (layer === 'back') mane(s, g, 1.2);
    if (layer === 'front') horns(s, g, 'unicorn');
  });
}

export function hoofed(sc: Sc): void {
  const n = sc.name;
  if (/象/.test(n)) {
    quadruped(sc, q({ len: 26, chest: 24, hip: 22, leg: 30, legR: 8, neck: 2, neckUp: 12, head: 17, snout: 3, snoutR: 6, ear: 'floppy', earS: 16, tail: 'thin', tailL: 18, coat: 'smooth', paw: 'hoof' }), (s, g, layer) => {
      if (layer === 'front') trunk(s, g);
    });
  } else if (/猪/.test(n)) {
    quadruped(sc, q({ len: 24, chest: 19, hip: 18, leg: 20, legR: 4.8, neck: 3, neckUp: 6, head: 13, snout: 10, snoutR: 6.5, ear: 'point', earS: 8, tail: 'thin', tailL: 12, coat: 'shag', paw: 'hoof' }), (s, g, layer) => {
      if (layer === 'front') tusks(s, g);
      if (layer === 'body' && sc.det > 0.6) ridge(s, g);
    });
  } else if (/河马/.test(n)) {
    quadruped(sc, q({ len: 28, chest: 22, hip: 22, leg: 16, legR: 7, neck: 2, neckUp: 6, head: 15, snout: 12, snoutR: 10, ear: 'round', earS: 4, tail: 'short', tailL: 6, coat: 'smooth', paw: 'hoof' }));
  } else {
    const ox = /牛/.test(n);
    const deer = /鹿/.test(n);
    const goat = /羊/.test(n);
    quadruped(sc, q({ len: ox ? 26 : 21, chest: ox ? 19 : 14, hip: ox ? 17 : 12, leg: ox ? 30 : 34, legR: ox ? 5.5 : 3.6, neck: ox ? 6 : 10, neckUp: ox ? 12 : 22, head: ox ? 12 : 10, snout: 9, snoutR: ox ? 7 : 5, ear: 'floppy', earS: 7, tail: ox ? 'tuft' : 'short', tailL: ox ? 30 : 8, coat: deer ? 'spot' : goat ? 'shag' : 'fur', paw: 'hoof' }), (s, g, layer) => {
      if (layer === 'front') horns(s, g, deer ? 'antler' : goat ? 'curl' : /马/.test(n) ? 'none' : 'ox');
      if (layer === 'back' && /马/.test(n)) mane(s, g, 0.9);
    });
  }
}

/** A spiky ruff behind the head. */
function mane(sc: Sc, g: HeadGeo, k: number): void {
  const { pen, pal } = sc;
  const r = g.r * k;
  const pts: number[] = [];
  const n = 14;
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2;
    const rr = i % 2 ? r * 1.1 : r * 1.45;
    pts.push(g.p.x + Math.cos(a) * rr - sc.rig.vx * g.r * 0.35, g.p.y + Math.sin(a) * rr * 0.95 + g.r * 0.15);
  }
  pen.begin().poly(pts, true);
  const c = mix(pal.dark, pal.accent, 0.25);
  pen.body(c);
  pen.inside(() => strokes(pen, g.p.x, g.p.y, r * 1.2, r * 1.2, 0, 1, Math.round(10 * sc.det), r * 0.4, alpha(shade(c, 0.6), 0.7), 0.5, sc.seed + 11));
}

/** Nine fox tails fanned behind the head. */
function fans(sc: Sc, g: HeadGeo): void {
  const { pen, pal, mo } = sc;
  const bx = g.p.x - sc.rig.vx * 34;
  const by = g.p.y + 26;
  for (let i = 0; i < 9; i++) {
    const a = -Math.PI / 2 + (i - 4) * 0.28 + Math.sin(mo.t + i) * 0.05;
    const tx = bx + Math.cos(a) * 40;
    const ty = by + Math.sin(a) * 36;
    pen.begin().tube(bx, by, 2.5, (bx + tx) / 2, (by + ty) / 2, 5).tube((bx + tx) / 2, (by + ty) / 2, 5, tx, ty, 2);
    pen.body(i % 2 ? pal.base : shade(pal.base, 0.9));
    pen.begin().circle(tx, ty, 2.6).paint(pal.belly);
  }
}

type HornKind = 'ox' | 'curl' | 'antler' | 'unicorn' | 'none';

export function horns(sc: Sc, g: HeadGeo, kind: HornKind): void {
  if (kind === 'none') return;
  const { rig, pen, pal } = sc;
  const r = g.r;
  const col = pal.horn;
  if (kind === 'unicorn') {
    horn(pen, rig.p(g.f + r * 0.3, 0, g.h + r * 0.75), rig.p(g.f + r * 0.9, 0, g.h + r * 2.1), r * 0.22, col, 0, 4);
    return;
  }
  for (const side of [-1, 1]) {
    const a = rig.p(g.f - r * 0.1, side * r * 0.55, g.h + r * 0.7);
    if (kind === 'ox') horn(pen, a, rig.p(g.f + r * 0.3, side * r * 1.6, g.h + r * 1.5), r * 0.22, col, side * r * 0.25);
    else if (kind === 'curl') horn(pen, a, rig.p(g.f - r * 0.9, side * r * 1.05, g.h + r * 0.1), r * 0.24, col, -rig.vx * r * 0.6 + side * 2, 5);
    else {
      const top = rig.p(g.f - r * 0.4, side * r * 1.3, g.h + r * 2.4);
      const mid = rig.p(g.f - r * 0.2, side * r * 1.0, g.h + r * 1.5);
      pen.begin().line([a.x, a.y, mid.x, mid.y, top.x, top.y], true);
      const b1 = rig.p(g.f + r * 0.5, side * r * 1.2, g.h + r * 2.0);
      const b2 = rig.p(g.f - r * 0.9, side * r * 1.6, g.h + r * 2.1);
      pen.line([mid.x, mid.y, b1.x, b1.y]).line([(mid.x + top.x) / 2, (mid.y + top.y) / 2, b2.x, b2.y]);
      pen.ink(shade(col, 0.35), r * 0.3);
      pen.begin().line([a.x, a.y, mid.x, mid.y, top.x, top.y], true).line([mid.x, mid.y, b1.x, b1.y]).line([(mid.x + top.x) / 2, (mid.y + top.y) / 2, b2.x, b2.y]);
      pen.ink(mix(col, [0.6, 0.45, 0.3, 1], 0.4), r * 0.18);
    }
  }
}

function tusks(sc: Sc, g: HeadGeo): void {
  const { rig, pen, pal } = sc;
  if (rig.vis(1, 0, 0) < -0.3) return;
  for (const side of [-1, 1]) {
    const a = rig.p(g.tf - 3, side * 3.5, g.th - 2);
    const b = rig.p(g.tf - 1, side * 5, g.th + 6);
    horn(pen, a, b, 1.6, pal.horn, side * 1.5, 0);
  }
}

function trunk(sc: Sc, g: HeadGeo): void {
  const { rig, pen, pal, mo } = sc;
  const sw = Math.sin(mo.t) * 3 + Math.max(mo.strike, 0) * 10;
  const a = rig.p(g.f + g.r * 0.7, 0, g.h - g.r * 0.2);
  const b = rig.p(g.f + g.r * 1.1, sw * 0.3, g.h - g.r * 1.1);
  const c = rig.p(g.f + g.r * 1.0 + sw, sw * 0.5, g.h - g.r * 1.9 + Math.max(mo.strike, 0) * 14);
  pen.begin().tube(a.x, a.y, 4.5, b.x, b.y, 3.4).tube(b.x, b.y, 3.4, c.x, c.y, 2.4);
  pen.body(pal.base);
  for (const side of [-1, 1]) horn(pen, rig.p(g.f + g.r * 0.6, side * 5, g.h - g.r * 0.5), rig.p(g.f + g.r * 1.5, side * 7, g.h - g.r * 0.2), 2, pal.horn, 0, 0);
}

function ridge(sc: Sc, g: HeadGeo): void {
  const { rig, pen, pal } = sc;
  const { q, bodyH } = g;
  pen.begin();
  for (let i = 0; i < 8; i++) {
    const f = q.len * 0.9 - (i / 7) * q.len * 1.9;
    const r = q.chest + (q.hip - q.chest) * (i / 7);
    const b = rig.p(f, 0, bodyH + r * 0.92);
    const t = rig.p(f - 2, 0, bodyH + r * 0.92 + 4.5 - i * 0.25);
    pen.poly([b.x - 2.6, b.y + 0.8, t.x, t.y, b.x + 2.6, b.y + 0.8]);
  }
  pen.body(shade(pal.dark, 0.8), { lwk: 0.5 });
}

function spines(sc: Sc, g: HeadGeo): void {
  const { rig, pen, pal } = sc;
  const { q, bodyH } = g;
  pen.begin();
  for (let i = 0; i < 30; i++) {
    const f = q.len - (i % 10) * q.len * 0.22;
    const a = ((i % 3) - 1) * 0.7 + Math.PI / 2;
    const nl = Math.cos(a);
    const nh = Math.sin(a);
    if (rig.vis(0, nl, nh) < -0.2) continue;
    const b = rig.p(f, nl * q.chest * 0.8, bodyH + nh * q.chest * 0.8);
    const t = rig.p(f - 6, nl * q.chest * 1.25, bodyH + nh * q.chest * 1.25);
    pen.line([b.x, b.y, t.x, t.y]);
  }
  pen.ink(shade(pal.dark, 0.45), 1.1);
}
