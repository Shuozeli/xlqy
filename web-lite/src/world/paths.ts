// Map frame sprite references -> the `assets/`-relative keys of the phone
// art tables (same rules as the PC client's package_assets::reference).

export function packagePath(reference: string): string {
  let path = reference.replace(/^\/+/, '');
  for (const prefix of ['static/', 'assets/']) {
    if (path.startsWith(prefix)) path = path.slice(prefix.length);
  }
  if (path.startsWith('png/source/tile/')) return `tiles/${path.slice('png/source/tile/'.length)}`;
  if (path.startsWith('png/source/image/')) return `img/${path.slice('png/source/image/'.length)}`;
  return path;
}

export function tilePath(tileBase: string, name: string): string {
  return packagePath(`${tileBase.replace(/\/+$/, '')}/${name}.png`);
}

/** The image of frame `frame` of an animated `..._f000.png` sprite. */
export function animatedFrame(path: string, frame: number): string {
  if (frame <= 0) return path;
  return path.replace(/_f000\.png$/, `_f${String(frame).padStart(3, '0')}.png`);
}

/** `art/e/<id>.webp` (facade sprite_asset) -> [category, sheet id]. */
export function actorSheet(spriteAsset: string): [string, string] | null {
  const match = spriteAsset.match(/^art\/(e|n|pet)\/([A-Za-z0-9]+)\.webp$/);
  if (!match) return null;
  const category = match[1] === 'e' ? 'enemies' : match[1] === 'n' ? 'npcs' : 'pets';
  return [category, match[2]];
}
