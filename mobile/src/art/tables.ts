// The phone art tables written by `tools/procedural_art/build_phone_tables.py`:
// per package image only its colour and layout, never pixels. Each table is
// little-endian, sorted by key = low 32 bits of FNV-1a 64 of the
// `assets/`-relative path:
//
//   tiles.bin    "XPT1" u32 n, n x {u32 key, u8 r g b, u8 rough}           (8 B)
//   objects.bin  "XPO1" u32 n, n x {u32 key, u16 w h x0 y0 x1 y1, u8 r g b, u8 cover} (20 B)
//   actors.bin   "XPA1" u32 n, n x {u32 key, u8 r g b, u8 0}               (8 B)

import type { Rgb8 } from './color';
import { fnvLow } from './noise';

export interface TileMeta {
  color: Rgb8;
  rough: number;
}

export interface ObjectMeta {
  w: number;
  h: number;
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  color: Rgb8;
  cover: number;
}

export type ActorCategory = 'enemies' | 'npcs' | 'pets' | 'summons';

/** One parsed table: a view over its rows plus binary search by key. */
export class KeyTable {
  private readonly view: DataView;
  readonly count: number;

  constructor(
    buffer: ArrayBuffer | null | undefined,
    magic: string,
    readonly row: number,
  ) {
    const ok = !!buffer && buffer.byteLength >= 8 && magicOf(buffer) === magic;
    const view = ok ? new DataView(buffer) : new DataView(new ArrayBuffer(8));
    const declared = ok ? view.getUint32(4, true) : 0;
    this.count = Math.min(declared, Math.floor((view.byteLength - 8) / row));
    this.view = view;
  }

  /** Byte offset of the row for `key`, or -1. */
  find(key: number): number {
    let lo = 0;
    let hi = this.count;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      const at = 8 + mid * this.row;
      const k = this.view.getUint32(at, true);
      if (k < key) lo = mid + 1;
      else if (k > key) hi = mid;
      else return at;
    }
    return -1;
  }

  u8(at: number): number {
    return this.view.getUint8(at);
  }

  u16(at: number): number {
    return this.view.getUint16(at, true);
  }
}

function magicOf(buffer: ArrayBuffer): string {
  const b = new Uint8Array(buffer, 0, 4);
  return String.fromCharCode(b[0], b[1], b[2], b[3]);
}

export class ArtTables {
  readonly tiles: KeyTable;
  readonly objects: KeyTable;
  readonly actors: KeyTable;
  readonly shapes: KeyTable;
  private readonly shapeBytes: Uint8Array | null;

  constructor(buffers: { tiles?: ArrayBuffer | null; objects?: ArrayBuffer | null; actors?: ArrayBuffer | null; shapes?: ArrayBuffer | null } = {}) {
    this.tiles = new KeyTable(buffers.tiles, 'XPT1', 8);
    this.objects = new KeyTable(buffers.objects, 'XPO1', 20);
    this.actors = new KeyTable(buffers.actors, 'XPA1', 8);
    this.shapes = new KeyTable(buffers.shapes, 'XPS1', 36);
    this.shapeBytes = buffers.shapes ? new Uint8Array(buffers.shapes) : null;
  }

  /** A scene object's 16x16 silhouette over its opaque box (bit per cell, row-major). */
  objectShape(path: string): Uint8Array | undefined {
    const at = this.shapes.find(fnvLow(path));
    if (at < 0 || !this.shapeBytes) return undefined;
    return this.shapeBytes.subarray(at + 4, at + 36);
  }

  /** A ground tile's mean colour and roughness (`tiles/<map>/<id>_fNNN.png`). */
  tileColor(path: string): TileMeta | undefined {
    const t = this.tiles;
    const at = t.find(fnvLow(path));
    if (at < 0) return undefined;
    return { color: [t.u8(at + 4), t.u8(at + 5), t.u8(at + 6)], rough: t.u8(at + 7) };
  }

  /** A scene object's canvas size, opaque box, mean colour and coverage (`img/...`). */
  objectMeta(path: string): ObjectMeta | undefined {
    const t = this.objects;
    const at = t.find(fnvLow(path));
    if (at < 0) return undefined;
    return {
      w: t.u16(at + 4),
      h: t.u16(at + 6),
      x0: t.u16(at + 8),
      y0: t.u16(at + 10),
      x1: t.u16(at + 12),
      y1: t.u16(at + 14),
      color: [t.u8(at + 16), t.u8(at + 17), t.u8(at + 18)],
      cover: t.u8(at + 19),
    };
  }

  /** An actor sheet's mean colour (`<category>/sheets/<id>.png`). */
  actorColor(category: ActorCategory, id: string): Rgb8 | undefined {
    const t = this.actors;
    const at = t.find(fnvLow(`${category}/sheets/${id}.png`));
    if (at < 0) return undefined;
    return [t.u8(at + 4), t.u8(at + 5), t.u8(at + 6)];
  }
}

let current = new ArtTables();

/** Install the loaded tables used by the module-level lookups. */
export function setTables(tables: ArtTables): void {
  current = tables;
}

export const tileColor = (path: string): TileMeta | undefined => current.tileColor(path);
export const objectMeta = (path: string): ObjectMeta | undefined => current.objectMeta(path);
export const actorColor = (category: ActorCategory, id: string): Rgb8 | undefined => current.actorColor(category, id);
export const objectShape = (path: string): Uint8Array | undefined => current.objectShape(path);
