// One item row (背包/装备/仓库/交易栏) copied from the facade.
import type { ItemRowView } from '../generated/facade/xlqy_web_facade.js';
import { take } from './take';

export interface ItemRow {
  readonly guard: string;
  readonly slot: number;
  readonly slotLabel: string;
  readonly name: string;
  readonly iconId: string;
  readonly quantity: number;
  readonly quality: number;
  readonly usable: boolean;
  readonly equippable: boolean;
  /** 物品说明 lines (requirements, stats, flags). */
  readonly detail: readonly string[];
}

export function item(row: ItemRowView): ItemRow {
  return take(row, (r) => ({
    guard: r.discard_guard,
    slot: r.slot,
    slotLabel: r.slot_label,
    name: r.name,
    iconId: r.icon_id,
    quantity: r.quantity,
    quality: r.quality,
    usable: r.usable,
    equippable: r.equippable,
    detail: r.detail,
  }));
}
