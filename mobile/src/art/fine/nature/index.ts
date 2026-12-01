// Fine nature painter: trees, rocks / cliffs, water, plants, clouds and
// shadows, chosen by keywords in the object's descriptive name.

import { describedPart, materialOf } from '../../material';
import type { FineInput, FinePainter } from '../types';
import { paintPlant } from './plants';
import { paintRock } from './rocks';
import { paintAir } from './sky';
import { paintTree } from './trees';
import { paintWater } from './water';

/** How far (fraction of the box) a drawing may spill past its box. */
export const MARGIN = 0.06;

export type NatureKind = 'shadow' | 'air' | 'water' | 'tree' | 'plant' | 'rock';

const RULES: ReadonlyArray<[RegExp, NatureKind]> = [
  [/阴影/, 'shadow'],
  [/云|雾|烟/, 'air'],
  [/喷泉|瀑布|护城河|城里河|河沿|河|湖|西湖|水池|水岸|水纹|海/, 'water'],
  [/树|竹|柏|杉|松|柳|枫|红叶|桉/, 'tree'],
  [/盆花|向日葵|菜地|芦苇|荷|花|草/, 'plant'],
  [/桃|果/, 'tree'],
  [/石|岩|悬崖|山体|丘陵|洞/, 'rock'],
];

/** Which nature painter handles `name` (falls back on the colour-guessed material). */
export function natureKind(name: string, input?: Pick<FineInput, 'color'>): NatureKind {
  const described = describedPart(name);
  for (const [pattern, kind] of RULES) if (pattern.test(described)) return kind;
  switch (materialOf(name, input?.color)) {
    case 'water':
      return 'water';
    case 'tree':
      return 'tree';
    case 'plant':
      return 'plant';
    case 'cloud':
      return 'air';
    case 'shadow':
      return 'shadow';
    default:
      return 'rock';
  }
}

export const paintNature: FinePainter = (ctx, input) => {
  const { x0, y0, x1, y1 } = input.box;
  if (!(x1 - x0 >= 1 && y1 - y0 >= 1)) return;
  const named = { ...input, name: describedPart(input.name) };
  ctx.save();
  // Safety clip: the box plus a small margin for sway, strokes and shadows.
  const mx = (x1 - x0) * MARGIN;
  const my = (y1 - y0) * MARGIN;
  ctx.beginPath();
  ctx.rect(x0 - mx, y0 - my, x1 - x0 + 2 * mx, y1 - y0 + 2 * my);
  ctx.clip();
  ctx.lineJoin = 'round';
  ctx.lineCap = 'round';
  switch (natureKind(input.name, input)) {
    case 'shadow':
    case 'air':
      paintAir(ctx, named);
      break;
    case 'water':
      paintWater(ctx, named);
      break;
    case 'tree':
      paintTree(ctx, named);
      break;
    case 'plant':
      paintPlant(ctx, named);
      break;
    default:
      paintRock(ctx, named);
  }
  ctx.restore();
};
