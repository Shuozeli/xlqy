// Upright monsters: animal-headed armoured guards, horned demons, fairy
// enchantresses, bandits and monks, hunched apes and stone golems.

import { alpha, mix, shade, type Rgba } from '../../color';
import { Rng } from '../../noise';
import { biped, type Biped, type BipedHead, type Look } from './biped';
import { animalHead, backHair, beastKind, humanHead } from './heads';
import { lerp } from './kit';
import { eyes, strokes } from './parts';
import type { Sc } from './scene';
import { wings } from './wings';
import type { Weapon } from './weapons';

const BODY: Biped = { hip: 40, legR: 4.6, torso: 30, chestW: 12, chestD: 8, waistW: 9, armL: 30, armR: 3.6, neck: 3, head: 9.5 };
const b = (o: Partial<Biped>): Biped => ({ ...BODY, ...o });
const SKIN: Rgba = [0.94, 0.8, 0.68, 1];
const IRON: Rgba = [0.42, 0.42, 0.46, 1];
const GOLD: Rgba = [0.88, 0.7, 0.3, 1];

function weaponOf(name: string, dflt: Weapon): Weapon {
  const rules: [RegExp, Weapon][] = [[/斧/, 'axe'], [/锤/, 'hammer'], [/刀|剪/, 'blade'], [/剑/, 'sword'], [/叉|枪|戟/, 'spear'], [/杖|僧|巫|仙/, 'staff']];
  for (const [re, w] of rules) if (re.test(name)) return w;
  return dflt;
}

export function guard(sc: Sc): void {
  const kind = beastKind(sc.name);
  const fur = sc.pal.base;
  const metal = /金/.test(sc.name) ? GOLD : /银/.test(sc.name) ? [0.78, 0.8, 0.86, 1] as Rgba : mix(IRON, sc.pal.accent, 0.15);
  const look: Look = { skin: fur, cloth: metal, trim: mix(GOLD, sc.pal.accent, 0.3), arm: fur, leg: shade(fur, 0.8) };
  const big = kind === 'ox' || kind === 'bear' || kind === 'elephant' || kind === 'boar';
  biped(sc, b({ chestW: big ? 15 : 12.5, chestD: big ? 10 : 8.5, waistW: big ? 11 : 9.5, armR: big ? 4.6 : 3.9, legR: big ? 5.6 : 4.8, head: big ? 10.5 : 9.5, armour: true, robe: 24, weapon: weaponOf(sc.name, kind === 'ox' ? 'axe' : 'spear') }), look,
    (s, g) => {
      animalHead(s, g, kind, fur);
      pauldrons(s, g, look.trim);
    },
    kind === 'turtle' ? (s, g) => shell(s, g) : (s, g) => cape(s, g, mix(sc.pal.accent, [0.6, 0.1, 0.1, 1], 0.5)));
}

export function demon(sc: Sc): void {
  const skin = sc.pal.base;
  const look: Look = { skin, cloth: mix(skin, [0.3, 0.18, 0.16, 1], 0.5), trim: mix(GOLD, sc.pal.accent, 0.4), arm: skin, leg: shade(skin, 0.75) };
  const w = weaponOf(sc.name, /将|兵|卫|士/.test(sc.name) ? 'blade' : 'none');
  biped(sc, b({ chestW: 14, chestD: 9, armR: 4.3, legR: 5.2, torso: 29, claw: w === 'none', robe: 26, armour: /将|甲/.test(sc.name), weapon: w }), look,
    (s, g) => humanHead(s, g, skin, { hair: shade(sc.pal.dark, 0.6), style: 'wild', horns: true, fangs: true, glow: true }),
    (s, g) => (sc.boss || /王|君/.test(sc.name) ? cape(s, g, [0.35, 0.08, 0.1, 1]) : tail(s, g, skin)));
}

export function fairy(sc: Sc): void {
  const cloth = sc.pal.base;
  const look: Look = { skin: SKIN, cloth, trim: mix(sc.pal.accent, [1, 0.9, 0.6, 1], 0.4) };
  const hair: Rgba = /白/.test(sc.name) ? [0.92, 0.92, 0.95, 1] : [0.14, 0.1, 0.14, 1];
  const wing = /蝶|翼|鹰|仙子/.test(sc.name);
  biped(sc, b({ chestW: 9, waistW: 6.5, armR: 2.6, legR: 3.6, head: 9, chestD: 5, robe: 3, weapon: /剑/.test(sc.name) ? 'sword' : 'staff' }), look,
    (s, g) => humanHead(s, g, SKIN, { hair, style: 'bun', ears: /狐/.test(sc.name) }),
    (s, g) => {
      if (wing) wings(s, g.f - 10, 0, g.h - 16, /鹰|翼/.test(sc.name) ? 'feather' : 'butterfly', 30);
      backHair(s, g, hair);
      ribbon(s, g, look.trim);
    });
}

export function bandit(sc: Sc): void {
  const monk = /僧/.test(sc.name);
  const cloth = /红/.test(sc.name) ? sc.pal.base : monk ? [0.78, 0.55, 0.22, 1] as Rgba : mix(sc.pal.base, [0.4, 0.33, 0.26, 1], 0.5);
  const look: Look = { skin: [0.86, 0.66, 0.5, 1], cloth, trim: monk ? [0.5, 0.18, 0.12, 1] : [0.25, 0.2, 0.18, 1] };
  biped(sc, b({ robe: monk ? 6 : 22, weapon: weaponOf(sc.name, monk ? 'staff' : 'blade') }), look,
    (s, g) => humanHead(s, g, look.skin, { hair: [0.12, 0.1, 0.1, 1], style: monk ? 'bald' : /响马|匪/.test(sc.name) ? 'band' : 'topknot', beard: !monk && !/面/.test(sc.name) }));
}

export function ape(sc: Sc): void {
  const fur = sc.pal.base;
  const look: Look = { skin: fur, cloth: fur, trim: shade(fur, 0.6), arm: fur, leg: fur };
  biped(sc, b({ hip: 26, legR: 4.8, torso: 28, chestW: 12, chestD: 10, waistW: 9, armL: 36, armR: 4, head: 10, hunch: 0.5, claw: true }), look,
    (s, g) => {
      const face = mix(fur, [0.95, 0.75, 0.62, 1], 0.6);
      humanHead(s, g, fur, { hair: shade(fur, 0.85), style: 'wild', fangs: true });
      if (s.rig.vis(1, 0, 0) > 0) {
        const m = s.rig.p(g.f + g.r * 0.7, 0, g.h - g.r * 0.25);
        s.pen.begin().ellipse(m.x, m.y, g.r * 0.6, g.r * 0.45).body(face, { lwk: 0.5 });
        eyes(s, g.f, 0, g.h + g.r * 0.15, g.r, g.r * 0.17, { spread: 0.36, brow: true });
      }
    },
    (s, g) => tail(s, g, fur, true));
}

export function golem(sc: Sc): void {
  const stone = sc.pal.base;
  const fx = (s: Sc, sh: { x: number; y: number }, wa: { x: number; y: number }, w: number) => {
    cracks(s, (sh.x + wa.x) / 2, (sh.y + wa.y) / 2, w, 12);
    s.pen.glow((sh.x + wa.x) / 2, (sh.y + wa.y) / 2 - 2, 5, 5, alpha(s.pal.eye, 0.5));
  };
  const look: Look = { skin: stone, cloth: stone, trim: shade(stone, 0.6), arm: shade(stone, 0.95), leg: shade(stone, 0.85), fx };
  biped(sc, b({ hip: 34, legR: 7.5, torso: 30, chestW: 17, chestD: 12, waistW: 12, armL: 32, armR: 6.5, neck: 0, head: 9 }), look, (s, g) => {
    const { pen, rig } = s;
    const p = g.p;
    pen.begin().poly([p.x - 10, p.y + 7, p.x - 11, p.y - 5, p.x - 4, p.y - 10, p.x + 6, p.y - 9, p.x + 11, p.y - 3, p.x + 9, p.y + 8]);
    pen.body(shade(stone, 1.05));
    cracks(s, p.x, p.y, 9, 7);
    if (rig.vis(1, 0, 0) > 0) eyes(s, g.f, 0, g.h, g.r, g.r * 0.22, { glow: true, spread: 0.4, up: 0 });
  });
}

function pauldrons(sc: Sc, g: BipedHead, trim: Rgba): void {
  const { rig, pen } = sc;
  for (const side of [-1, 1]) {
    if (rig.vis(0, side, 0) < -0.4) continue;
    const p = rig.p(g.f - g.r * 0.3, side * g.b.chestW * 0.95, g.h - g.b.neck - g.r * 1.75);
    pen.begin().ellipse(p.x, p.y, g.b.armR * 2.1, g.b.armR * 1.5);
    pen.body(trim, { lit: 1.2 });
    pen.begin().line([p.x - g.b.armR * 1.6, p.y + 1.5, p.x, p.y + 2.6, p.x + g.b.armR * 1.6, p.y + 1.5], true).ink(shade(trim, 0.55), 0.7);
  }
}

function cape(sc: Sc, g: BipedHead, cloth: Rgba): void {
  const { rig, pen, mo } = sc;
  const sw = Math.sin(mo.t) * (mo.gait ? 4 : 1.5);
  const tl = rig.p(g.f - 7, -g.b.chestW * 0.9, g.h - 14);
  const tr = rig.p(g.f - 7, g.b.chestW * 0.9, g.h - 14);
  const bl = rig.p(g.f - 15 - sw, -g.b.chestW * 1.3, 8);
  const br = rig.p(g.f - 15 - sw, g.b.chestW * 1.3, 8);
  pen.begin().poly([tl.x, tl.y, tr.x, tr.y, br.x, br.y, (bl.x + br.x) / 2, (bl.y + br.y) / 2 + 3, bl.x, bl.y], true);
  pen.body(cloth);
}

function shell(sc: Sc, g: BipedHead): void {
  const { rig, pen, pal } = sc;
  const c = rig.p(g.f - 10, 0, g.h - 26);
  pen.begin().ellipse(c.x, c.y, 15, 18);
  pen.body(mix(pal.base, [0.3, 0.45, 0.25, 1], 0.5));
  pen.begin();
  for (let i = -1; i <= 1; i++) pen.ellipse(c.x + i * 7, c.y - 3 + Math.abs(i) * 4, 4.5, 5);
  pen.ink(shade(pal.dark, 0.6), 0.8);
}

function tail(sc: Sc, g: BipedHead, c: Rgba, curl = false): void {
  const { rig, pen, mo } = sc;
  const pts: number[] = [];
  for (let i = 0; i <= 5; i++) {
    const t = i / 5;
    const p = rig.p(-6 - t * 22, Math.sin(mo.t + t * 3) * 4 * t, g.h - g.b.torso - 12 + (curl ? Math.sin(t * Math.PI) * 18 : -t * 10));
    pts.push(p.x, p.y);
  }
  pen.begin().line(pts, true).ink(shade(c, 0.4), 3.6);
  pen.begin().line(pts, true).ink(c, 2.2);
}

function ribbon(sc: Sc, g: BipedHead, c: Rgba): void {
  const { rig, pen, mo } = sc;
  const pts: number[] = [];
  for (let i = 0; i <= 8; i++) {
    const t = i / 8;
    const p = rig.p(g.f - 8 - t * 30, lerp(-12, -4, t), g.h - 20 + Math.sin(mo.t * 1.5 + t * 6) * 4 - t * 26);
    pts.push(p.x, p.y);
  }
  pen.begin().line(pts, true).ink(shade(c, 0.6), 3.4);
  pen.begin().line(pts, true).ink(alpha(c, 0.95), 2.2);
}

function cracks(sc: Sc, x: number, y: number, rx: number, ry: number): void {
  const rng = new Rng(sc.seed ^ 0xc4ac);
  const { pen, pal } = sc;
  pen.begin();
  for (let i = 0; i < 5; i++) {
    const x0 = x + rng.range(-rx, rx) * 0.7;
    const y0 = y + rng.range(-ry, ry) * 0.7;
    pen.line([x0, y0, x0 + rng.range(-4, 4), y0 + rng.range(1, 4), x0 + rng.range(-5, 5), y0 + rng.range(3, 7)]);
  }
  pen.ink(shade(pal.dark, 0.5), 0.7);
  strokes(pen, x, y, rx, ry, 1, 0.3, 4, 2, alpha(pal.eye, 0.6), 0.8, sc.seed);
}
