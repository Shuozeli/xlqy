// Original item and skill icons (see icons.ts), with the name's first
// characters when the package has no icon for it.

import { iconFallback, iconPath, skillIconPath } from './icons';

/** Original icons are 36x36 (items) and 30x30 (skills); keep them crisp. */
const PIXEL_ART = { imageRendering: 'pixelated' } as const;

export function ItemIcon({ iconId, name, size }: { iconId: string; name: string; size?: number }) {
  const src = iconPath(iconId);
  if (src) {
    return <img class="icon" src={src} alt={name} draggable={false} style={size ? { ...PIXEL_ART, width: size, height: size } : PIXEL_ART} />;
  }
  return <span class="icon-text">{iconFallback(name)}</span>;
}

export function SkillIcon({ skillId, name, size }: { skillId: string; name: string; size?: number }) {
  const src = skillIconPath(skillId);
  if (src) {
    return <img class="icon" src={src} alt={name} draggable={false} style={size ? { ...PIXEL_ART, width: size, height: size } : PIXEL_ART} />;
  }
  return <span class="icon-text">{iconFallback(name, 1)}</span>;
}
