// Fine (illustrated) monster painter: picks the species from the monster's
// Chinese name, builds the palette, rig and pose motion, and draws the body
// depth-sorted, with ground shadow, boss aura and crown. Deterministic; all
// detail scales with the drawn height.

import { mix, type Rgb8, type Rgba } from '../../color';
import { seedOf } from '../../noise';
import { canine, feline, bear, rabbit, rat, croc, beast, hoofed } from './beasts';
import { bat, bird } from './flyers';
import { butterfly } from './butterfly';
import { ant, bee, beetle, centipede, mantis, scorpion, spider } from './bugs';
import { dragon, snake } from './serpents';
import { ape, bandit, demon, fairy, golem, guard } from './humanoids';
import { ghost, skeleton, zombie } from './undead';
import { crab, fish, octopus, slime, toad, turtle } from './misc';
import { flower, treant, vine } from './plants';
import { clamp, Layers, Pen, Rig } from './kit';
import { aura, crown, shadow } from './parts';
import { motionOf, type MonsterPose, type Sc } from './scene';
import { isBoss, monsterSpecies, paletteOf, type Pal, type Species } from './species';

export { monsterSpecies, SPECIES_TABLE, type Species } from './species';
export type { MonsterPose } from './scene';

export interface MonsterInput {
  feetX: number;
  feetY: number;
  /** Crown height in px for a normal-sized monster. */
  height: number;
  /** Source facing 0..7 (0 toward the viewer, 2 left, 4 away, 6 right). */
  dir: number;
  pose: MonsterPose;
  /** 0..1 through the pose cycle. */
  phase: number;
  /** The monster's Chinese name (species, colour words, boss titles). */
  name: string;
  boss: boolean;
  /** Mean colour of the original sprite sheet (hue hint). */
  color?: Rgb8;
}

const PAINTERS: Record<Species, (sc: Sc) => void> = {
  canine, feline, bear, hoofed, guard, ape, rabbit, rat, bat, bird, butterfly, ant, beetle, bee,
  scorpion, mantis, centipede, spider, snake, dragon, toad, turtle, fish, octopus, crab, croc,
  ghost, skeleton, zombie, treant, flower, vine, golem, fairy, bandit, demon, slime, beast,
};

/** Ground-shadow radii (local units) by species. */
const SHADOW: Partial<Record<Species, [number, number]>> = {
  bat: [18, 5], bird: [20, 5.5], butterfly: [16, 4.5], bee: [16, 4.5], ghost: [20, 5.5], fish: [22, 6],
  snake: [40, 10], dragon: [52, 12], centipede: [46, 11], croc: [50, 11], spider: [40, 11],
  guard: [24, 7], fairy: [20, 6], bandit: [22, 6.5], demon: [24, 7], skeleton: [20, 6], zombie: [20, 6],
  golem: [32, 9], treant: [30, 9], ape: [24, 7], rabbit: [26, 7], vine: [30, 9],
};

/** Enlargement of species drawn small in creature space, so crowns reach ~0.9 of the height. */
const SCALE: Partial<Record<Species, number>> = {
  hoofed: 1.25, rat: 1.3, ant: 1.25, beetle: 1.6, scorpion: 1.55, centipede: 1.3, spider: 1.2, snake: 1.35,
  dragon: 1.45, toad: 1.75, turtle: 1.8, fish: 1.3, crab: 1.6, croc: 1.3, slime: 1.6, vine: 1.2, bird: 1.15,
  bee: 1.15, butterfly: 1.1, bear: 1.1, ape: 1.1, octopus: 1.1, ghost: 1.1, golem: 1.1, flower: 1.1,
};

const GREY = (c: Rgba): Rgba => {
  const l = c[0] * 0.3 + c[1] * 0.55 + c[2] * 0.15;
  return [l, l, l, c[3]];
};

function mapPal(p: Pal, f: (c: Rgba) => Rgba): Pal {
  return { base: f(p.base), belly: f(p.belly), dark: f(p.dark), accent: f(p.accent), eye: f(p.eye), horn: f(p.horn) };
}

/** Draw a monster standing at (feetX, feetY). */
export function drawMonster(ctx: CanvasRenderingContext2D, m: MonsterInput): void {
  const species = monsterSpecies(m.name);
  const boss = isBoss(m.name, m.boss);
  const h = Math.max(m.height, 8) * (boss ? 1.5 : 1);
  const pen = new Pen(ctx, m.feetX, m.feetY, h / 100, SCALE[species] ?? 1);
  const mo = motionOf(m.pose, m.phase);
  let pal = paletteOf(species, m.name, m.color);
  if (mo.recoil > 0) pal = mapPal(pal, (c) => mix(c, [1, 0.88, 0.86, c[3]], 0.5 * mo.recoil));
  if (mo.dead) pal = mapPal(pal, (c) => mix(c, GREY(c), 0.5));
  const sc: Sc = {
    pen, rig: new Rig(m.dir), L: new Layers(), pal, mo, det: clamp(h / 90, 0.4, 3), boss, name: m.name, species, seed: seedOf(m.name),
  };
  ctx.save();
  if (mo.dead) ctx.globalAlpha *= 0.8;
  const [rx, ry] = SHADOW[species] ?? [36, 9.5];
  if (boss && !mo.dead) aura(sc, -100 / (SCALE[species] ?? 1));
  shadow(pen, rx * (mo.dead ? 1.3 : 1), ry);
  PAINTERS[species](sc);
  sc.L.flush();
  if (boss && !mo.dead && sc.crown) crown(pen, sc.crown.x, sc.crown.y, clamp(sc.crown.r, 4, 9), pal.accent);
  ctx.restore();
}
