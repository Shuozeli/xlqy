// Fine props: small scene objects drawn as detailed vector illustrations,
// chosen by keywords in the object's name (first match wins).

import type { FineInput, FinePainter } from '../types';
import { paintBarrels, paintCrates, paintWoodPile } from './containers';
import { paintBird, paintButterfly, paintFish } from './critters';
import { type Geo, Pen, geoOf } from './kit';
import { paintLantern, paintRays, paintStoneLantern, paintTorch } from './lights';
import { paintDecoration, paintLadder, paintNet } from './misc';
import { paintCarpet, paintSign, paintStall } from './stall';
import { paintPillar, paintStatue, paintStele } from './stone';
import { paintBoat, paintCart, paintSedan } from './vehicles';

export type PropKind =
  | 'lantern' | 'stone-lantern' | 'torch' | 'flame' | 'rays' | 'stall' | 'sedan' | 'carriage' | 'cart'
  | 'net' | 'boat' | 'barrel' | 'crate' | 'woodpile' | 'ladder' | 'sign' | 'carpet'
  | 'dragon-pillar' | 'pillar' | 'turtle-stele' | 'tombstone' | 'stele' | 'statue'
  | 'butterfly' | 'bird' | 'fish' | 'decoration';

const RULES: ReadonlyArray<readonly [RegExp, PropKind]> = [
  [/灯笼/, 'lantern'],
  [/石灯|灯塔/, 'stone-lantern'],
  [/火把/, 'torch'],
  [/火焰|篝火|火堆/, 'flame'],
  [/光线|光柱|光束/, 'rays'],
  [/灯|烛/, 'lantern'],
  [/货摊|地摊|摊/, 'stall'],
  [/轿/, 'sedan'],
  [/马车/, 'carriage'],
  [/车/, 'cart'],
  [/网/, 'net'],
  [/船/, 'boat'],
  [/桶/, 'barrel'],
  [/箱/, 'crate'],
  [/木头|木柴|柴/, 'woodpile'],
  [/梯/, 'ladder'],
  [/招牌|幌子|告示|牌匾|匾/, 'sign'],
  [/地毯/, 'carpet'],
  [/龙柱/, 'dragon-pillar'],
  [/龟碑/, 'turtle-stele'],
  [/墓碑|坟/, 'tombstone'],
  [/碑/, 'stele'],
  [/柱/, 'pillar'],
  [/石像|雕塑|石雕|雕像|像/, 'statue'],
  [/蝴蝶|蝶/, 'butterfly'],
  [/鸟|鹤|雀|鸽/, 'bird'],
  [/鱼/, 'fish'],
];

/** The prop kind for an object name. */
export function propKind(name: string): PropKind {
  for (const [pattern, kind] of RULES) if (pattern.test(name)) return kind;
  return 'decoration';
}

function draw(kind: PropKind, pen: Pen, g: Geo, name: string): void {
  switch (kind) {
    case 'lantern': return paintLantern(pen, g);
    case 'stone-lantern': return paintStoneLantern(pen, g);
    case 'torch': return paintTorch(pen, g, false);
    case 'flame': return paintTorch(pen, g, true);
    case 'rays': return paintRays(pen, g);
    case 'stall': return paintStall(pen, g);
    case 'sedan': return paintSedan(pen, g);
    case 'carriage': return paintCart(pen, g, true);
    case 'cart': return paintCart(pen, g, false);
    case 'net': return paintNet(pen, g);
    case 'boat': return paintBoat(pen, g);
    case 'barrel': return paintBarrels(pen, g);
    case 'crate': return paintCrates(pen, g);
    case 'woodpile': return paintWoodPile(pen, g);
    case 'ladder': return paintLadder(pen, g, /竹/.test(name));
    case 'sign': return paintSign(pen, g, name);
    case 'carpet': return paintCarpet(pen, g);
    case 'dragon-pillar': return paintPillar(pen, g, true);
    case 'pillar': return paintPillar(pen, g, false);
    case 'turtle-stele': return paintStele(pen, g, true, false);
    case 'tombstone': return paintStele(pen, g, false, true);
    case 'stele': return paintStele(pen, g, false, false);
    case 'statue': return paintStatue(pen, g);
    case 'butterfly': return paintButterfly(pen, g);
    case 'bird': return paintBird(pen, g);
    case 'fish': return paintFish(pen, g);
    default: return paintDecoration(pen, g);
  }
}

export const paintProp: FinePainter = (ctx, input: FineInput) => {
  const { x0, y0, x1, y1 } = input.box;
  if (!(x1 - x0 >= 2 && y1 - y0 >= 2)) return;
  const g = geoOf(input);
  const pen = new Pen(ctx, input.box);
  ctx.save();
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  draw(propKind(input.name), pen, g, input.name);
  ctx.restore();
};
