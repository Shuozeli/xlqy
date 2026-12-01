// Looks for players (profession x gender x cloth x weapon), NPCs and riders;
// port of `figure/player.rs`.

import { hsv, rgb8, shade, type Rgb8, type Rgba } from './color';
import { drawFigure, facing, type Look, type Weapon } from './figure';
import { Rng } from './noise';
import { capsule, circle, ellipse, type Ctx2D } from './paint';

/** Feet height as a share of an actor frame in the Rust client. */
export const FEET = 0.8;

/** Default player height (feet to crown) in pixels. */
export const PLAYER_HEIGHT = 84;

export function playerLook(variant: string, cloth: number, weapon: number, height = PLAYER_HEIGHT): Look {
  const female = variant.endsWith('female');
  let hue: number;
  let sat: number;
  let val: number;
  let trim: Rgba;
  let arms: Weapon;
  if (variant.startsWith('warrior')) {
    [hue, sat, val, trim, arms] = [0, 0.62, 0.58, [0.93, 0.76, 0.32, 1], 'blade'];
  } else if (variant.startsWith('taoist')) {
    [hue, sat, val, trim, arms] = [0.58, 0.38, 0.78, [0.96, 0.96, 0.92, 1], 'sword'];
  } else {
    [hue, sat, val, trim, arms] = [0.76, 0.45, 0.52, [0.78, 0.86, 0.95, 1], 'staff'];
  }
  // Each cloth id is a step around the colour wheel; 0 keeps the profession hue.
  return {
    skin: [0.96, 0.8, 0.66, 1],
    hair: female ? [0.2, 0.12, 0.1, 1] : [0.12, 0.1, 0.1, 1],
    cloth: hsv(hue + cloth * 0.071, sat, val),
    trim,
    robe: female || !variant.startsWith('warrior'),
    longHair: female,
    weapon: weapon === 0 ? 'none' : arms,
    height,
    shadow: true,
  };
}

/** A non-player figure: colours and dress from its sheet id and table colour. */
export function npcLook(id: string, color?: Rgb8 | null, height = 84): Look {
  const rng = Rng.ofText(id);
  const cloth = color ? shade(rgb8(color), 1.15) : hsv(rng.next(), 0.4, 0.65);
  const hair = hsv(0.07, 0.4, rng.range(0.1, 0.5));
  const trim = hsv(rng.next(), 0.3, 0.9);
  const robe = rng.next() > 0.3;
  const longHair = rng.next() > 0.6;
  return { skin: [0.95, 0.79, 0.65, 1], hair, cloth, trim, robe, longHair, weapon: 'none', height, shadow: true };
}

const HOOF: Rgba = [0.15, 0.12, 0.1, 1];
const SHADOW: Rgba = [0, 0, 0, 0.3];
const LEGS: readonly (readonly [number, number])[] = [[-1, -1], [1, -1], [-1, 1], [1, 1]];

/**
 * A rider on a horse-like mount at (feetX, feetY): body, legs in a trot,
 * head toward the facing. `phase` 0..1 runs the 8-frame trot (the rider
 * bobs at twice that rate); sizes scale with `look.height` / 84.
 */
export function drawMount(
  c: Ctx2D,
  feetX: number,
  feetY: number,
  dir: number,
  moving: boolean,
  phase: number,
  look: Look,
  mountId: number,
): void {
  const k = look.height / PLAYER_HEIGHT;
  const v = facing(dir);
  const rng = new Rng(((mountId & 0xff) * 7919 + 3) >>> 0);
  const coat = hsv(rng.range(0.03, 0.11), rng.range(0.25, 0.6), rng.range(0.3, 0.85));
  const t = phase * Math.PI * 2;
  ellipse(c, feetX, feetY, 34 * k, 8 * k, SHADOW);
  // Body axis along the facing, foreshortened when it points at the viewer.
  const ax = v[0] * 26 * k;
  const ay = v[1] * 9 * k;
  const bx = feetX;
  const by = feetY - 36 * k;
  const leg = shade(coat, 0.75);
  LEGS.forEach(([lx, ly], i) => {
    const swing = moving ? Math.sin(t + i * 1.6) * 7 * k : 0;
    const hx = bx + lx * ax * 0.8 + ly * 6 * k * Math.abs(v[1]);
    const hy = by + 6 * k + ly * ay * 0.2;
    const fx = hx + v[0] * swing;
    const fy = feetY - 2 * k + ly * 2 * k;
    capsule(c, hx, hy, fx, fy, 3.2 * k, leg);
    circle(c, fx, fy, 3 * k, HOOF);
  });
  capsule(c, bx - ax, by - ay, bx + ax, by + ay, 13 * k, coat);
  const hx = bx + ax * 1.35;
  const hy = by - 20 * k + ay * 1.3;
  capsule(c, bx + ax * 0.9, by - 4 * k + ay, hx, hy, 6 * k, coat);
  ellipse(c, hx + v[0] * 6 * k, hy + 2 * k, 8 * k, 5.5 * k, shade(coat, 0.95));
  const mane = shade(coat, 0.4);
  capsule(c, bx + ax * 0.9, by - 10 * k, hx, hy, 2.5 * k, mane);
  capsule(c, bx - ax, by - ay - 2 * k, bx - ax * 1.35, by + 12 * k, 2.8 * k, mane);
  // The rider sits on the saddle.
  const rider: Look = { ...look, shadow: false };
  drawFigure(c, bx - v[0] * 4 * k, by + 2 * k, dir, 'sit', (phase * 2) % 1, rider);
}
