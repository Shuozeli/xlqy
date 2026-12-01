// A parametric upright body: jointed legs with a walk cycle, a torso that
// is broad from the front and slim from the side, optional robe skirt and
// armour, swinging arms with an overhead weapon strike, and a pluggable head.

import { alpha, mix, shade, type Rgba } from '../../color';
import { lerp, type Pt } from './kit';
import { claws } from './parts';
import { lieBack, react, swing, type Sc } from './scene';
import { weapon, type Weapon } from './weapons';

export interface Biped {
  hip: number;
  legR: number;
  torso: number;
  chestW: number;
  chestD: number;
  waistW: number;
  armL: number;
  armR: number;
  neck: number;
  head: number;
  /** Forward lean (radians). */
  hunch?: number;
  /** Robe hem height above the ground (undefined = no robe). */
  robe?: number;
  weapon?: Weapon;
  /** Arms reaching forward (zombies). */
  reach?: boolean;
  /** Clawed hands. */
  claw?: boolean;
  armour?: boolean;
}

export interface Look {
  skin: Rgba;
  cloth: Rgba;
  trim: Rgba;
  /** Arm / leg colour (defaults: skin arms, darkened cloth legs). */
  arm?: Rgba;
  leg?: Rgba;
  /** Extra torso detail, clipped to the torso (shoulder centre, waist centre, half width). */
  fx?: (sc: Sc, sh: Pt, wa: Pt, w: number) => void;
}

export interface BipedHead {
  f: number;
  h: number;
  r: number;
  p: Pt;
  b: Biped;
}

export type HeadFn = (sc: Sc, g: BipedHead) => void;

/** The right arm's swing angle (radians above forward-horizontal) through an attack. */
function strikeAngle(ph: number): number {
  const s = (t: number) => t * t * (3 - 2 * t);
  if (ph < 0.35) return lerp(-1.35, 2.3, s(ph / 0.35));
  if (ph < 0.6) return lerp(2.3, -0.55, s((ph - 0.35) / 0.25));
  return lerp(-0.55, -1.35, s((ph - 0.6) / 0.4));
}

export function biped(sc: Sc, b: Biped, look: Look, head: HeadFn, extra?: (sc: Sc, g: BipedHead) => void): void {
  const { pen, mo, L } = sc;
  if (mo.dead) lieBack(sc, b.hip, 6);
  const rig = sc.rig;
  react(sc, 6, 0.22);
  const lean = (b.hunch ?? 0) + Math.max(mo.strike, 0) * 0.18 - Math.max(-mo.strike, 0) * 0.08;
  const shF = b.torso * Math.sin(lean);
  const shH = b.hip + b.torso * Math.cos(lean);
  const hf = shF + b.neck * Math.sin(lean * 1.3) + b.head * 0.15;
  const hh = shH + b.neck + b.head * 0.85;
  const hipP = rig.p(0, 0, b.hip);
  const legC = look.leg ?? shade(look.cloth, 0.7);
  const armC = look.arm ?? look.skin;
  const W = (w: number, d: number) => w * Math.abs(rig.vy) + d * Math.abs(rig.vx);

  // Legs.
  let legD = -Infinity;
  for (const side of [-1, 1]) {
    const [sw, lift] = swing(mo, side > 0 ? 0 : Math.PI);
    const stance = mo.pose === 'attack' ? side * -4 * Math.abs(mo.strike) : 0;
    const l = side * b.waistW * 0.55;
    const ff = sw * b.hip * 0.32 + stance;
    const top = rig.p(0, l, b.hip);
    legD = Math.max(legD, top.d);
    L.add(top.d, () => {
      const knee = rig.p(ff * 0.5 + b.hip * 0.06 + lift * 4, l * 1.05, b.hip * 0.5 + lift * b.hip * 0.12);
      const foot = rig.p(ff, l * 1.08, lift * b.hip * 0.16 + b.legR * 0.55);
      const toe = rig.p(ff + b.legR * 1.3, l * 1.08, b.legR * 0.45 + lift * b.hip * 0.16);
      pen.begin().tube(top.x, top.y, b.legR * 1.15, knee.x, knee.y, b.legR * 0.85).tube(knee.x, knee.y, b.legR * 0.85, foot.x, foot.y, b.legR * 0.65);
      pen.body(rig.vis(0, side, 0) < -0.1 ? shade(legC, 0.8) : legC);
      pen.begin().tube(foot.x, foot.y, b.legR * 0.75, toe.x, toe.y, b.legR * 0.6);
      pen.body(shade(look.trim, 0.55), { lit: 0.7 });
    });
  }

  // Robe skirt over the legs.
  const wa = rig.p(shF * 0.12, 0, b.hip + 3);
  const ww = W(b.waistW, b.chestD * 0.9);
  if (b.robe !== undefined) {
    const hem = rig.p(0, 0, b.robe);
    L.add(legD + 0.01, () => {
      const wb = ww * 1.55;
      const sway = mo.gait ? Math.sin(mo.t) * 3 : Math.sin(mo.t) * 0.6;
      const pts = [wa.x - ww, wa.y, wa.x + ww, wa.y, hem.x + wb + sway, hem.y];
      const n = 6;
      for (let i = 1; i < n; i++) pts.push(lerp(hem.x + wb, hem.x - wb, i / n) + sway, hem.y + (i % 2 ? 2.2 : -0.6));
      pts.push(hem.x - wb + sway, hem.y);
      pen.begin().poly(pts, true);
      pen.body(look.cloth);
      pen.inside(() => {
        pen.begin().line([hem.x - wb + sway, hem.y - 1, hem.x + wb + sway, hem.y - 1]).ink(look.trim, 3.2);
        pen.begin();
        for (let i = 1; i < 4; i++) pen.line([wa.x + lerp(-ww, ww, i / 4), wa.y + 3, hem.x + lerp(-wb, wb, i / 4) + sway, hem.y]);
        pen.ink(alpha(shade(look.cloth, 0.6), 0.6), 0.6);
      });
    });
  }

  // Torso.
  const sh = rig.p(shF, 0, shH);
  L.add(Math.max(hipP.d, legD) + 0.02, () => {
    const ws = W(b.chestW, b.chestD);
    pen.begin().poly([sh.x - ws, sh.y + 3, sh.x - ws * 0.7, sh.y - 2.5, sh.x + ws * 0.7, sh.y - 2.5, sh.x + ws, sh.y + 3, wa.x + ww, wa.y, wa.x + ww * 0.85, wa.y + 5, wa.x - ww * 0.85, wa.y + 5, wa.x - ww, wa.y], true);
    pen.body(look.cloth);
    const front = rig.vis(1, 0, 0);
    pen.inside(() => {
      pen.glow(sh.x - ws * 0.3, sh.y + 4, ws * 0.9, b.torso * 0.4, alpha(mix(look.cloth, [1, 1, 1, 1], 0.4), 0.35));
      pen.begin().line([wa.x - ww * 1.1, wa.y + 0.5, wa.x + ww * 1.1, wa.y + 0.5]).ink(look.trim, 3.4);
      if (front > 0.2) {
        pen.begin().line([sh.x - ws * 0.15, sh.y - 2, (sh.x + wa.x) / 2 + ws * 0.15, (sh.y + wa.y) / 2, wa.x + ww * 0.1, wa.y - 1]).ink(look.trim, 1.6);
        pen.begin().circle(wa.x, wa.y + 0.5, 2.1).paint(shade(look.trim, 1.25));
      }
      look.fx?.(sc, sh, wa, ws);
      if (b.armour) {
        pen.begin();
        for (let i = 1; i < 4; i++) pen.line([sh.x - ws * 0.85, lerp(sh.y, wa.y, i / 4), sh.x + ws * 0.85, lerp(sh.y, wa.y, i / 4) + 1], true);
        pen.ink(alpha(shade(look.cloth, 0.5), 0.8), 0.8);
      }
    });
  });

  // Arms (+ weapon in the right hand).
  for (const side of [-1, 1]) {
    const sl = side * b.chestW * 0.95;
    const s3: [number, number, number] = [shF, sl, shH - 2.5];
    const S = rig.p(...s3);
    L.add(S.d + 0.05, () => {
      const [sw] = swing(mo, side > 0 ? Math.PI : 0);
      let th = -1.42 + sw * 0.45 + (mo.gait ? 0 : Math.sin(mo.t + side) * 0.04);
      if (b.reach) th = -0.15 + Math.sin(mo.t + side) * 0.08;
      if (mo.pose === 'attack') th = side > 0 ? strikeAngle(mo.ph) : -0.9;
      if (mo.pose === 'hurt') th = 0.4 + side * 0.2;
      const ef = s3[0] + Math.cos(th + 0.35) * b.armL * 0.5;
      const eh = s3[2] + Math.sin(th + 0.35) * b.armL * 0.5;
      const hF = ef + Math.cos(th - 0.3) * b.armL * 0.5;
      const hH = eh + Math.sin(th - 0.3) * b.armL * 0.5;
      const E = rig.p(ef, sl + side * 2, eh);
      const H = rig.p(hF, sl + side * 1, hH);
      const far = rig.vis(0, side, 0) < -0.1;
      const wk = b.weapon ?? 'none';
      const wa0 = mo.pose === 'attack' ? th + 1.1 : wk === 'spear' || wk === 'staff' ? 1.45 : -0.75;
      if (side > 0 && wk !== 'none' && th > 1) weapon(sc, wk, H, hF, sl, hH, wa0, look);
      pen.begin().tube(S.x, S.y, b.armR * 1.2, E.x, E.y, b.armR).tube(E.x, E.y, b.armR, H.x, H.y, b.armR * 0.85);
      pen.body(far ? shade(armC, 0.82) : armC);
      if (b.robe !== undefined || b.armour) {
        pen.begin().tube(S.x, S.y, b.armR * 1.55, E.x, E.y, b.armR * 1.25);
        pen.body(b.armour ? shade(look.trim, 0.9) : look.cloth);
      }
      pen.begin().circle(H.x, H.y, b.armR * 1.05);
      pen.body(shade(look.skin, far ? 0.85 : 1));
      if (b.claw && sc.det > 0.6) claws(pen, H.x, H.y + b.armR * 0.6, rig.fwd()[0], 0.6, b.armR * 1.1, [0.95, 0.92, 0.82, 1]);
      if (side > 0 && wk !== 'none' && th <= 1) weapon(sc, wk, H, hF, sl, hH, wa0, look);
    });
  }

  // Head.
  const hp = rig.p(hf, 0, hh);
  const g: BipedHead = { f: hf, h: hh, r: b.head, p: hp, b };
  L.add(Math.max(hp.d, sh.d) + 0.08, () => {
    const nb = rig.p(shF, 0, shH - 1);
    pen.begin().tube(nb.x, nb.y, b.head * 0.45, hp.x, hp.y + b.head * 0.5, b.head * 0.4);
    pen.body(look.skin);
    head(sc, g);
    sc.crown = { x: hp.x, y: hp.y - b.head * 0.95, r: b.head * 0.6, d: hp.d };
  });
  if (extra) L.add(rig.p(shF - b.chestD * 1.2, 0, shH).d - 0.01, () => extra(sc, g));
}
