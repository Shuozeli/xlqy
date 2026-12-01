// Architecture painter: dispatches a map object by the keywords in its name
// to a building / wall / bridge / paving illustration, drawn inside the
// smoothed silhouette of the source image so neighbouring pieces join.

import { hash2, Rng } from '../../noise';
import type { FineInput, FinePainter } from '../types';
import { paintBridge, paintPier } from './bridge';
import { paintArchway, paintCityGate } from './gate';
import { paintHouse } from './house';
import { paintInn } from './inn';
import { silhouetteOf, silhouettePath } from './silhouette';
import { paintPaving, paintPlatform, paintSteps } from './steps';
import { clampN, grad, hintOf, type Paint } from './style';
import { paintTemple } from './temple';
import { paintPagoda, paintPavilion } from './tower';
import { paintWall } from './wall';

export type ArchKind =
  | 'house' | 'inn' | 'temple' | 'pagoda' | 'pavilion' | 'archway' | 'gate'
  | 'wall' | 'bridge' | 'pier' | 'steps' | 'platform' | 'paving';

/** Keyword -> kind, first match wins. */
const RULES: ReadonlyArray<[RegExp, ArchKind]> = [
  [/桥/, 'bridge'],
  [/码头|栏杆|栅栏|湖拦/, 'pier'],
  [/城门|大门/, 'gate'],
  [/城墙|围墙|墙|迷室/, 'wall'],
  [/牌坊/, 'archway'],
  [/塔/, 'pagoda'],
  [/亭/, 'pavilion'],
  [/寺|庙|门派|主体|天门|老君|黄鹤|衙门|殿|宫/, 'temple'],
  [/客栈|酒楼|店|铺|楼/, 'inn'],
  [/民居|房|屋|茅|棚|马厩|铁匠|水寨|建筑/, 'house'],
  [/台阶|阶梯|梯/, 'steps'],
  [/月台|比武场|台/, 'platform'],
  [/砖地|地面|地表|地形|地块|路|广场|块|地毯|菜地/, 'paving'],
];

export function archKindOf(name: string): ArchKind {
  for (const [pattern, kind] of RULES) if (pattern.test(name)) return kind;
  return 'house';
}

function paintKind(kind: ArchKind, p: Paint, name: string): void {
  switch (kind) {
    case 'house':
      return paintHouse(p, name);
    case 'inn':
      return paintInn(p);
    case 'temple':
      return paintTemple(p, name);
    case 'pagoda':
      return paintPagoda(p);
    case 'pavilion':
      return paintPavilion(p);
    case 'archway':
      return paintArchway(p);
    case 'gate':
      return paintCityGate(p);
    case 'wall':
      return paintWall(p, name);
    case 'bridge':
      return paintBridge(p);
    case 'pier':
      return paintPier(p, name);
    case 'steps':
      return paintSteps(p);
    case 'platform':
      return paintPlatform(p);
    case 'paving':
      return paintPaving(p);
  }
}

export const paintArchitecture: FinePainter = (ctx: CanvasRenderingContext2D, input: FineInput): void => {
  const { box } = input;
  const bw = box.x1 - box.x0;
  const bh = box.y1 - box.y0;
  if (!(bw >= 2 && bh >= 2)) return;
  const sil = silhouetteOf(box, input.mask);
  const w = sil.x1 - sil.x0;
  const h = sil.y1 - sil.y0;
  const small = Math.min(w, h);
  const p: Paint = {
    ctx,
    sil,
    rng: new Rng(hash2(input.seed | 0, 0x51a7e, 0x2545f491)),
    seed: input.seed >>> 0,
    frame: input.frame,
    hint: hintOf(input.color),
    x0: sil.x0,
    y0: sil.y0,
    x1: sil.x1,
    y1: sil.y1,
    w,
    h,
    lw: clampN(small / 160, 0.6, 1.8),
    fine: small >= 48,
  };
  ctx.save();
  silhouettePath(ctx, sil, clampN(Math.min(bw, bh) * 0.02, 1, 2.5));
  ctx.clip();
  ctx.globalAlpha = 1;
  ctx.lineJoin = 'round';
  paintKind(archKindOf(input.name), p, input.name);
  // Unifying light from the upper left over everything just drawn.
  ctx.globalCompositeOperation = 'source-atop';
  ctx.fillStyle = grad(ctx, sil.x0, sil.y0, sil.x1, sil.y1, [[0, 'rgba(255,242,214,0.22)'], [0.5, 'rgba(255,242,214,0)'], [1, 'rgba(16,12,30,0.36)']]);
  ctx.fillRect(sil.x0, sil.y0, w, h);
  ctx.restore();
};
