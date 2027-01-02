// The phone art tables written by `tools/procedural_art/build_phone_tables.py`:
// per package image only its colour and layout, never pixels. Each table is
// little-endian, sorted by key = low 32 bits of FNV-1a 64 of the
// `assets/`-relative path:
//
//   tiles.bin    "XPT1" u32 n, n x {u32 key, u8 r g b, u8 rough}           (8 B)
//   objects.bin  "XPO2" u32 n, n x {u32 key, u16 w h, i16 x0 y0 x1 y1, u8 r g b,
//                u8 kind, u16 look, 32 B outline} (54 B), written by
//                scripts/pixel/build_atlas.py; kinds below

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
  kind: ObjectKind;
  /** Sprite number (Sprite), or the place in the word list of its kind. */
  look: number;
}

export const enum ObjectKind { Nothing, Sprite, Piece, Floor, Alive, Portal }
export const PIECES = ['rock', 'brick', 'plaster', 'wood', 'roof', 'earth', 'plant', 'ice', 'metal'];
export const FLOORS = ['natural', 'slab', 'plank', 'water', 'carpet', 'steps', 'crop', 'grass', 'plaza', 'road', 'green', 'medallion', 'dirt'];
export const ALIVE = ['鱼', '鸟', '蝴蝶', '气泡', '烟'];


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

  i16(at: number): number {
    return this.view.getInt16(at, true);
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
  private readonly bytes: Uint8Array | null;

  constructor(buffers: { tiles?: ArrayBuffer | null; objects?: ArrayBuffer | null } = {}) {
    this.tiles = new KeyTable(buffers.tiles, 'XPT1', 8);
    this.objects = new KeyTable(buffers.objects, 'XPO2', 54);
    this.bytes = buffers.objects ? new Uint8Array(buffers.objects) : null;
  }

  /** A scene object's 16x16 silhouette over its opaque box (bit per cell, row-major). */
  objectShape(path: string): Uint8Array | undefined {
    const at = this.objects.find(fnvLow(path));
    if (at < 0 || !this.bytes) return undefined;
    return this.bytes.subarray(at + 22, at + 54);
  }

  /** A ground tile's mean colour and roughness (`tiles/<map>/<id>_fNNN.png`). */
  tileColor(path: string): TileMeta | undefined {
    const t = this.tiles;
    const at = t.find(fnvLow(path));
    if (at < 0) return undefined;
    return { color: [t.u8(at + 4), t.u8(at + 5), t.u8(at + 6)], rough: t.u8(at + 7) };
  }

  /** A scene object's canvas size, opaque box, mean colour and use (`img/...`). */
  objectMeta(path: string): ObjectMeta | undefined {
    const t = this.objects;
    const at = t.find(fnvLow(path));
    if (at < 0) return undefined;
    return {
      w: t.u16(at + 4),
      h: t.u16(at + 6),
      x0: t.i16(at + 8),
      y0: t.i16(at + 10),
      x1: t.i16(at + 12),
      y1: t.i16(at + 14),
      color: [t.u8(at + 16), t.u8(at + 17), t.u8(at + 18)],
      kind: t.u8(at + 19),
      look: t.u16(at + 20),
    };
  }
}

let current = new ArtTables();

/** Install the loaded tables used by the module-level lookups. */
export function setTables(tables: ArtTables): void {
  current = tables;
}

export const tileColor = (path: string): TileMeta | undefined => current.tileColor(path);
export const objectMeta = (path: string): ObjectMeta | undefined => current.objectMeta(path);
export const objectShape = (path: string): Uint8Array | undefined => current.objectShape(path);
