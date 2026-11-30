import { useState } from 'react';

const ICON_ID = /^[0-9a-f]{16}$/;

export interface ItemIconProps {
  /** Content-derived icon id (16 lowercase hex) from the facade projection. */
  readonly iconId: string | null;
  /** Item name: the `alt` text and the placeholder's first character. */
  readonly name: string;
  readonly size?: 24 | 32 | 48;
}

/** `/icons/i/<16hex>.png` (immutable, public), or `null` for a bad id. */
export function itemIconUrl(iconId: string | null): string | null {
  return iconId !== null && ICON_ID.test(iconId) ? `/icons/i/${iconId}.png` : null;
}

/** First user-visible character of the name (handles astral chars). */
export function placeholderGlyph(name: string): string {
  return Array.from(name.trim())[0] ?? '？';
}

/** Item icon (lazy, ~1 KB each); a missing id or failed load shows the name's first character. */
export function ItemIcon({ iconId, name, size = 32 }: ItemIconProps) {
  const [failed, setFailed] = useState(false);
  const url = itemIconUrl(iconId === '' ? null : iconId);
  if (url === null || failed) {
    return (
      <span className="xl-icon xl-icon-missing" role="img" aria-label={name}>
        {placeholderGlyph(name)}
      </span>
    );
  }
  return (
    <img
      className="xl-icon"
      src={url}
      alt={name}
      width={size}
      height={size}
      loading="lazy"
      decoding="async"
      onError={() => setFailed(true)}
    />
  );
}
