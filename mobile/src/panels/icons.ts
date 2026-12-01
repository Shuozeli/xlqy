// Icon lookups for the panels and the HUD. The original item and skill icons
// ship in the APK under /static/icons (tools/mobile_atlas/build_icons.py,
// `pnpm run icons`); they are never downloaded at runtime.
//
// The v0814 client resolved icons through a JSON sprite catalogue and guessed
// original-sheet URLs (sprite_meta.ts, asset_url.ts); neither is copied.

import { SKILL_ICONS } from '../generated/skill_icons';

const ICON_ROOT = '/static/icons';
const ITEM_ICON_ID = /^[0-9a-f]{16}$/;

/** URL of an item icon from the facade's `icon_id` (16 hex), else ''. */
export function iconPath(id: string | undefined | null): string {
  const key = (id ?? '').trim().toLowerCase();
  return ITEM_ICON_ID.test(key) ? `${ICON_ROOT}/items/${key}.png` : '';
}

/** URL of a learned skill's icon from its id (`儒家/冰系/001`), else ''. */
export function skillIconPath(skillId: string | undefined | null): string {
  const name = SKILL_ICONS.get(skillId ?? '');
  return name ? `${ICON_ROOT}/skills/${name}.png` : '';
}

/** The first characters of a name, for an icon slot without an image. */
export function iconFallback(name: string, chars = 2): string {
  return name.slice(0, chars) || '·';
}

const TRAVEL_ITEM_RE = /尺素仙笺|回城符|逆回城符|随机传送|传送|仙笺|神行|驿站|回城/;

/** True when an item name is a map-travel / teleport item (尺素仙笺, 回城符, ...). Display only. */
export function isTravelItemName(name: string): boolean {
  return TRAVEL_ITEM_RE.test(name);
}
