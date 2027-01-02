// Which pixel sprite stands for which thing of the world. The game names every
// figure by the file of its drawing; atlas_data.ts says which look that is.

import type { SceneEntityView } from '../generated/facade/xlqy_web_facade.js';
import { ACTOR_ROWS } from './atlas_data';
import { SPRITE_NAMES, has } from './sprites';

const LETTER: Record<string, string> = { e: 'e', n: 'n', pet: 'p' };
const actors = new Map<string, string>();
for (const row of ACTOR_ROWS.split(';')) {
  const [index, ids] = row.split(':');
  for (let i = 0; ids && i < ids.length; i += 7) actors.set(ids.slice(i, i + 7), SPRITE_NAMES[Number(index)]);
}

const DIG = 5;
const GATHER = 6;

export type ResourceLook = 'stone' | 'ore' | 'herb' | 'spring' | 'wood' | 'chest';

/** Detect gathering/resource nodes (灵石/矿藏/药草/泉水/原木/宝箱) so they never fall back to a human sprite. */
export function resourceLook(
  e: Pick<SceneEntityView, 'name' | 'kind' | 'interaction' | 'sprite_asset'>,
): ResourceLook | null {
  if (e.kind === 'player' || e.kind === 'enemy') return null;
  // Keep dedicated hand-drawn atlas art when an exact named sprite exists (e.g. 莲花, 并蒂莲, 灭寂果, 乱葬岗).
  if (has(e.name)) return null;
  const name = e.name;
  if (e.interaction === DIG || e.interaction === GATHER) {
    if (/灵石|水晶|宝石|玉石/.test(name)) return 'stone';
    if (/泉|露水|无根水/.test(name)) return 'spring';
    if (/原木|梨木|枣木|紫檀木|沉香木|降龙木|金刚木|木材/.test(name)) return 'wood';
    if (e.interaction === DIG || /矿|石/.test(name)) return 'ore';
    return 'herb';
  }
  const m = e.sprite_asset.match(/^art\/(e|n|pet)\/([0-9a-f]{6})/);
  if (m && actors.has(LETTER[m[1]] + m[2])) return null;
  if (/灵石/.test(name)) return 'stone';
  if (/矿藏|灵矿|矿石|矿脉/.test(name)) return 'ore';
  if (/药草|草药|灵草/.test(name)) return 'herb';
  if (/泉水|无根水|晨露水/.test(name)) return 'spring';
  if (/原木|梨木|枣木|紫檀木|沉香木|降龙木|金刚木/.test(name)) return 'wood';
  if (/宝箱|宝盒/.test(name)) return 'chest';
  return null;
}

/** The look of a monster, a townsperson, a pet or a summoned helper. */
export function actorSprite(e: Pick<SceneEntityView, 'sprite_asset' | 'name' | 'kind'>): string {
  const m = e.sprite_asset.match(/^art\/(e|n|pet)\/([0-9a-f]{6})/);
  const known = m && actors.get(LETTER[m[1]] + m[2]);
  if (known) return known;
  if (has(e.name)) return e.name;
  return e.kind === 'enemy' ? '迷宫小妖' : '城镇/路人/家丁01';
}

export const flies = (sprite: string): boolean => /蝶|蜂|蝠|鹦鹉|鹰|隼|噬炎鸟|收魂鸟|雷兽|飞鱼|绝云/.test(sprite) && !/妖女|妖|翼人/.test(sprite);
/** Things that stand still instead of breathing. */
export const still = (sprite: string): boolean => /石$|公告栏|宝箱|宝盒|酒坛|之门|冰阵|火阵|雷阵|坟墓|钥匙孔|农田|塔$|草精|莲|果$|[杨柳桃树桐茶]$|乱葬岗/.test(sprite);

/** Source professions -> sheet letters. */
const PROFESSION: Record<string, string> = { 释家: 'w', 儒家: 'm', 道家: 't' };
export function heroSprite(profession: string, male: boolean): string {
  const name = `${PROFESSION[profession] ?? 'w'}${male ? 'm' : 'f'}`;
  return has(`${name}_f0`) ? name : 'wm';
}
/** Another player: his class is known, his sex only from his figure's file. */
export function otherPlayer(e: Pick<SceneEntityView, 'profession' | 'orig_sheet' | 'name'>): string {
  const male = /female/.test(e.orig_sheet) ? false : /male/.test(e.orig_sheet) ? true : (e.name.codePointAt(0) ?? 0) % 2 === 0;
  return heroSprite(e.profession, male);
}
export const mountSprite = (profession: string): string => `mount_${PROFESSION[profession] ?? 'w'}`;
