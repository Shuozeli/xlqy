import { PAGES, SPRITE_ROWS } from './atlas_data';

type Place = readonly [page: number, x: number, y: number, w: number, h: number, foot: number];
const places = new Map<string, Place>();
/** In the order the map-object table counts them. */
export const SPRITE_NAMES: string[] = [];
for (const row of SPRITE_ROWS.split(';')) {
  const [name, ...n] = row.split(',');
  SPRITE_NAMES.push(name);
  places.set(name, n.map(Number) as unknown as Place);
}

const urls = import.meta.glob<string>('./pages/*.webp', { eager: true, query: '?url&no-inline', import: 'default' });
const pages: (HTMLImageElement | 'loading' | null)[] = PAGES.map(() => null);
const retryAt: number[] = [];

/** A page of the atlas; the first use of anything on it starts its download. */
function page(index: number): HTMLImageElement | null {
  const known = pages[index];
  if (known instanceof HTMLImageElement) return known;
  if (known === null && performance.now() >= (retryAt[index] ?? 0)) void load(index);
  return null;
}

async function load(index: number): Promise<void> {
  pages[index] = 'loading';
  const image = new Image();
  image.src = urls[`./pages/${PAGES[index]}.webp`];
  try {
    await image.decode();
    pages[index] = image;
  } catch (error) {
    // A lost connection: ask again in a moment.
    console.warn('sprite page', PAGES[index], error);
    pages[index] = null;
    retryAt[index] = performance.now() + 3000;
  }
}

/** The page everybody needs: the players, the first town and its fields. */
export async function loadAtlas(): Promise<void> {
  await load(0);
  if (!(pages[0] instanceof HTMLImageElement)) throw new Error('the sprite atlas did not load');
}

export const has = (name: string): boolean => places.has(name);
export const ready = (name: string): boolean => {
  const p = places.get(name);
  return !!p && page(p[0]) !== null;
};
export const sizeOf = (name: string): readonly [number, number] => {
  const p = places.get(name)!;
  return [p[3], p[4]];
};
export const footOf = (name: string): number => places.get(name)![5];

export interface Stamp {
  flip?: boolean;
  /** Rows of the sprite to draw (a walking or breathing body moves in two parts). */
  from?: number;
  to?: number;
  dy?: number;
  /** 0..1 white flash or fade. */
  alpha?: number;
  /** Optional uniform scale to span a capped map footprint (nearest-neighbor). */
  scale?: number;
}

/** Draw a sprite with its feet at whole pixel x, y. */
export function stamp(ctx: CanvasRenderingContext2D, name: string, x: number, y: number, o: Stamp = {}): void {
  const s = places.get(name);
  const atlas = s && page(s[0]);
  if (!s || !atlas) return;
  const [, sx, sy, w, h, foot] = s;
  const from = o.from ?? 0;
  const rows = (o.to ?? h) - from;
  if (rows <= 0) return;
  const k = o.scale ?? 1;
  const dw = k === 1 ? w : Math.round(w * k);
  const dh = k === 1 ? rows : Math.round(rows * k);
  const dfoot = k === 1 ? foot : Math.round(foot * k);
  const left = Math.round(x - (o.flip ? dw - dfoot : dfoot));
  const top = Math.round(y - (k === 1 ? h - from : Math.round((h - from) * k)) + (o.dy ?? 0));
  if (o.alpha !== undefined) ctx.globalAlpha = o.alpha;
  if (o.flip) {
    ctx.save();
    ctx.translate(left * 2 + dw, 0);
    ctx.scale(-1, 1);
  }
  ctx.drawImage(atlas, sx, sy + from, w, rows, left, top, dw, dh);
  if (o.flip) ctx.restore();
  if (o.alpha !== undefined) ctx.globalAlpha = 1;
}
