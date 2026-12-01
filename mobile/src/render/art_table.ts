// The mobile art table (schema/mobile/art.fbs, written by tools/mobile_atlas):
// where every trimmed frame of the original art sits on the atlas pages.
// Decoded once into typed arrays so the per-frame path never touches the
// FlatBuffers accessors (or allocates).

import { ByteBuffer } from 'flatbuffers';
import { ArtTable as FbArtTable } from './art_fbs/xlqy3/mobile-art/art-table.js';
import { AtlasComposite } from './art_fbs/xlqy3/mobile-art/atlas-composite.js';
import { AtlasFrame } from './art_fbs/xlqy3/mobile-art/atlas-frame.js';

/**
 * `AtlasComposite.layers(i)`. The flatc-rs TypeScript output wraps vector-of-string
 * elements in an extra `__indirect` (ByteBuffer.__string already follows the
 * offset), so it reads the wrong bytes; read the element directly instead.
 */
function compositeLayer(c: AtlasComposite, index: number): string {
  const bb = c.bb!;
  const field = bb.__offset(c.bb_pos, 6);
  return field ? (bb.__string(bb.__vector(c.bb_pos + field) + index * 4) as string) : '';
}

/** Words per frame in `ArtAction.frames`: page, u, v, w, h, dx, dy, sw, sh. */
export const FRAME_WORDS = 9;
export const EMPTY_PAGE = 0xffff;

export interface ArtAction {
  readonly name: string;
  readonly directions: number;
  readonly framesPerDirection: number;
  readonly frameMs: number;
  /** FRAME_WORDS Int32 per frame, direction-major. */
  readonly frames: Int32Array;
}

export interface ArtSprite {
  readonly key: string;
  readonly kind: number;
  readonly actions: ReadonlyMap<string, ArtAction>;
}

export interface ArtComposite {
  readonly key: string;
  readonly layers: readonly ArtSprite[];
  readonly framesPerDirection: number;
  /** layers.length ids per frame, 0xFF = unused. */
  readonly orders: Uint8Array;
}

export interface ArtPage {
  readonly file: string;
  readonly width: number;
  readonly height: number;
  readonly bytes: number;
}

export class ArtTable {
  readonly scale: number;
  readonly pages: readonly ArtPage[];
  readonly sprites = new Map<string, ArtSprite>();
  readonly composites = new Map<string, ArtComposite>();

  private constructor(bytes: Uint8Array) {
    const bb = new ByteBuffer(bytes);
    if (!FbArtTable.bufferHasIdentifier(bb)) throw new Error('art table: missing XLMA identifier');
    const root = FbArtTable.getRootAsArtTable(bb);
    if (root.schemaVersion() !== 1) throw new Error(`art table: unsupported schema ${root.schemaVersion()}`);
    this.scale = root.scale();
    const pages: ArtPage[] = [];
    for (let i = 0; i < root.pagesLength(); i += 1) {
      const p = root.pages(i)!;
      pages.push({ file: p.file() ?? '', width: p.width(), height: p.height(), bytes: p.bytes() });
    }
    this.pages = pages;
    const frame = new AtlasFrame();
    for (let i = 0; i < root.spritesLength(); i += 1) {
      const s = root.sprites(i)!;
      const actions = new Map<string, ArtAction>();
      for (let a = 0; a < s.actionsLength(); a += 1) {
        const act = s.actions(a)!;
        const n = act.framesLength();
        const frames = new Int32Array(n * FRAME_WORDS);
        for (let f = 0; f < n; f += 1) {
          act.frames(f, frame);
          const o = f * FRAME_WORDS;
          frames[o] = frame.page();
          frames[o + 1] = frame.u();
          frames[o + 2] = frame.v();
          frames[o + 3] = frame.w();
          frames[o + 4] = frame.h();
          frames[o + 5] = frame.dx();
          frames[o + 6] = frame.dy();
          frames[o + 7] = frame.sw();
          frames[o + 8] = frame.sh();
        }
        const name = act.name() ?? '';
        actions.set(name, {
          name,
          directions: act.directions(),
          framesPerDirection: act.framesPerDirection(),
          frameMs: act.frameMs() || 160,
          frames,
        });
      }
      const key = s.key() ?? '';
      this.sprites.set(key, { key, kind: s.kind(), actions });
    }
    for (let i = 0; i < root.compositesLength(); i += 1) {
      const c = root.composites(i)!;
      const layers: ArtSprite[] = [];
      for (let l = 0; l < c.layersLength(); l += 1) {
        const sprite = this.sprites.get(compositeLayer(c, l));
        if (sprite) layers.push(sprite);
      }
      if (layers.length !== c.layersLength()) continue; // a layer is missing: fail closed
      const key = c.key() ?? '';
      this.composites.set(key, {
        key,
        layers,
        framesPerDirection: c.framesPerDirection(),
        orders: c.ordersArray() ?? new Uint8Array(0),
      });
    }
  }

  static parse(bytes: Uint8Array): ArtTable {
    return new ArtTable(bytes);
  }

  static async load(url: string): Promise<ArtTable> {
    const res = await fetch(url);
    if (!res.ok) throw new Error(`${url}: ${res.status}`);
    return new ArtTable(new Uint8Array(await res.arrayBuffer()));
  }
}

/** Frame index inside an action for a direction and an animation clock. */
export function frameIndex(action: ArtAction, direction: number, timeMs: number, loop = true): number {
  const fpd = action.framesPerDirection;
  const dir = action.directions > 1 ? ((direction % action.directions) + action.directions) % action.directions : 0;
  const step = Math.floor(timeMs / action.frameMs);
  const f = loop ? step % fpd : Math.min(fpd - 1, step);
  return dir * fpd + f;
}
