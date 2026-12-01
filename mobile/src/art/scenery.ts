// Scene objects (`img/<group>/<kind>/<id>_fNNN.png`), port of `scenery/mod.rs`.
//
// The map places each object by its full canvas rect, so the drawing fills
// only the table's opaque box. The folder names the kind (树木 trees, 花草
// flowers, 物件 buildings and props, 动画 lights and critters); region
// folders hold rocks, cliffs and ruins.

import { rgb8, type Rgb8 } from './color';
import { Rng } from './noise';
import type { Ctx2D } from './paint';
import { banner, critter, light, ripple, smoke } from './scenery_animated';
import { building, flowers, prop, rock, tree } from './scenery_static';

export type SceneryKind =
  | 'tree'
  | 'flowers'
  | 'building'
  | 'prop'
  | 'light'
  | 'smoke'
  | 'ripple'
  | 'critter'
  | 'banner'
  | 'rock';

/** The object's opaque box `[x0, x1) x [y0, y1)` in target pixels. */
export interface Box {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export function sceneryKind(spritePath: string): SceneryKind {
  const parts = spritePath.split('/');
  const group = parts[1] ?? '';
  const sub = parts[2] ?? '';
  switch (group) {
    case '树木':
      return 'tree';
    case '花草':
      return 'flowers';
    case '物件':
      if (['亭子', '寺庙', '棚子', '衙门', '铁匠'].includes(sub)) return 'building';
      if (sub === '告示') return 'banner';
      if (sub === '花坛') return 'flowers';
      return 'prop';
    case '动画':
      if (['灯火', '灯笼', '光线'].includes(sub)) return 'light';
      if (sub === '烟') return 'smoke';
      if (['水纹', '水草', '鱼'].includes(sub)) return 'ripple';
      if (sub === '蝴蝶' || sub === '鸟') return 'critter';
      if (['幌子', '招牌', '衣架'].includes(sub)) return 'banner';
      if (sub === '花草' || sub === '荷花') return 'flowers';
      return 'prop';
    default:
      return 'rock';
  }
}

/**
 * Draw one scene object inside `box`. `color` is the table's mean colour,
 * `cover` its coverage 0..255, `seed` the image's seed (`seedOf(stemOf(path))`,
 * shared by its animation frames), `frame` the animation frame.
 */
export function drawScenery(
  ctx: Ctx2D,
  kind: SceneryKind,
  box: Box,
  color: Rgb8,
  cover: number,
  seed: number,
  frame: number,
): void {
  if (box.x1 <= box.x0 || box.y1 <= box.y0) return;
  const base = rgb8(color);
  const rng = new Rng(seed);
  const phase = frame * 0.6;
  switch (kind) {
    case 'tree':
      return tree(ctx, box, base, rng, phase);
    case 'flowers':
      return flowers(ctx, box, base, rng, phase);
    case 'building':
      return building(ctx, box, base, rng);
    case 'prop':
      return prop(ctx, box, base, rng);
    case 'light':
      return light(ctx, box, base, phase);
    case 'smoke':
      return smoke(ctx, box, rng, phase);
    case 'ripple':
      return ripple(ctx, box, base, phase);
    case 'critter':
      return critter(ctx, box, base, phase);
    case 'banner':
      return banner(ctx, box, base, phase);
    case 'rock':
      return rock(ctx, box, base, rng, cover);
  }
}
