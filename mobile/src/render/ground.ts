// Ground chunks (docs/mobile-redesign.md §6.2): the 128x64 tiles and the
// static ground objects of a 1024x512 world block are baked once into one
// layer of a 2D-array texture, so the ground costs a handful of quads per
// frame instead of ~120 tile draws. Baking happens at runtime from the atlas
// (an offline bake of 杭州城 alone is 136 MB of WebP; the tile + ground
// object atlas is a few MB). Chunks are cached in a byte-budgeted LRU.

import { type ArtAction, type ArtTable, EMPTY_PAGE, FRAME_WORDS } from './art_table';
import { createArrayTexture, SpriteBatch } from './gl';
import type { MapData } from './frame_source';
import { objectKey } from './frame_source';
import type { PageCache } from './page_cache';

/**
 * Opaque ground tiles sample half a texel inside their atlas frame. The atlas
 * pads every frame with a transparent texel, and the chunk grid puts tile
 * edges on half and quarter texels, so linear filtering at the full rectangle
 * pulled that transparency in and the black chunk clear showed through as
 * lines (the desktop draws each tile as its own clamped texture).
 */
export const TILE_INSET = 0.5;
export const CHUNK_W = 1024;
export const CHUNK_H = 512;

export interface GroundStats {
  layers: number;
  bytes: number;
  baked: number;
  rebakes: number;
  visible: number;
  missingTiles: number;
  /** Visible chunks still waiting for a tile page (baked incomplete). */
  incomplete: number;
}

export class GroundChunks {
  readonly texture: WebGLTexture;
  readonly texW: number;
  readonly texH: number;
  private readonly fbo: WebGLFramebuffer;
  private readonly layers: number;
  private readonly chunkOfLayer: Int32Array;
  private readonly lastUse: Float64Array;
  private layerOfChunk = new Map<number, number>();
  private complete = new Set<number>();
  private map: MapData | null = null;
  private cols = 0;
  private tileActions: (ArtAction | null)[] = [];
  /** Static ground objects bucketed by chunk index. */
  private buckets = new Map<number, number[]>();
  private groundActions: (ArtAction | null)[] = [];
  /** Indices of animated ground objects (drawn per frame, not baked). */
  readonly animated: number[] = [];
  private frame = 0;
  private readonly bakeBatch: SpriteBatch;
  readonly stats: GroundStats;

  constructor(
    private readonly gl: WebGL2RenderingContext,
    private readonly table: ArtTable,
    private readonly pages: PageCache,
    private readonly batch: SpriteBatch,
    budgetBytes: number,
  ) {
    this.texW = Math.round(CHUNK_W * table.scale);
    this.texH = Math.round(CHUNK_H * table.scale);
    this.layers = Math.max(4, Math.floor(budgetBytes / (this.texW * this.texH * 4)));
    this.texture = createArrayTexture(gl, this.texW, this.texH, this.layers);
    this.fbo = gl.createFramebuffer()!;
    this.bakeBatch = new SpriteBatch(gl, 2048);
    this.chunkOfLayer = new Int32Array(this.layers).fill(-1);
    this.lastUse = new Float64Array(this.layers).fill(-1);
    this.stats = { layers: this.layers, bytes: this.layers * this.texW * this.texH * 4, baked: 0, rebakes: 0, visible: 0, missingTiles: 0, incomplete: 0 };
  }

  setMap(map: MapData): void {
    if (this.map === map) return;
    this.map = map;
    this.cols = Math.ceil(map.worldW / CHUNK_W);
    this.layerOfChunk.clear();
    this.complete.clear();
    this.chunkOfLayer.fill(-1);
    this.tileActions = map.tileNames.map((name) => this.table.sprites.get(`${map.tileDir}/${name}`)?.actions.get('static') ?? null);
    this.stats.missingTiles = this.tileActions.filter((a) => !a).length;
    const g = map.ground;
    this.groundActions = g.sprite.map((path) => this.table.sprites.get(objectKey(path))?.actions.get('static') ?? null);
    this.buckets.clear();
    this.animated.length = 0;
    for (let i = 0; i < g.count; i += 1) {
      if (g.frames[i] > 1) {
        this.animated.push(i);
        continue;
      }
      const c0 = Math.floor(Math.max(0, g.x1[i]) / CHUNK_W);
      const c1 = Math.floor(Math.max(0, g.x2[i] - 1) / CHUNK_W);
      const r0 = Math.floor(Math.max(0, g.y1[i]) / CHUNK_H);
      const r1 = Math.floor(Math.max(0, g.y2[i] - 1) / CHUNK_H);
      for (let r = r0; r <= r1; r += 1) {
        for (let c = c0; c <= c1; c += 1) {
          const key = r * this.cols + c;
          let list = this.buckets.get(key);
          if (!list) this.buckets.set(key, (list = []));
          list.push(i);
        }
      }
    }
  }

  groundAction(index: number): ArtAction | null {
    return this.groundActions[index] ?? null;
  }

  /** Bake draw calls (offscreen) since the last reset. */
  get bakeDraws(): number {
    return this.bakeBatch.draws;
  }

  /**
   * Queue the chunks covering the world rectangle on `batch` (one flush by
   * the caller with `this.texture`). Bakes at most `maxBakes` chunks; it
   * changes the framebuffer and viewport, so the caller sets its own after.
   */
  collect(x0: number, y0: number, x1: number, y1: number, maxBakes: number): void {
    const map = this.map;
    if (!map) return;
    this.frame += 1;
    let bakes = 0;
    const c0 = Math.max(0, Math.floor(x0 / CHUNK_W));
    const c1 = Math.min(this.cols - 1, Math.floor(x1 / CHUNK_W));
    const r0 = Math.max(0, Math.floor(y0 / CHUNK_H));
    const r1 = Math.min(Math.ceil(map.worldH / CHUNK_H) - 1, Math.floor(y1 / CHUNK_H));
    const visible: [number, number, number][] = [];
    for (let r = r0; r <= r1; r += 1) {
      for (let c = c0; c <= c1; c += 1) {
        const key = r * this.cols + c;
        let layer = this.layerOfChunk.get(key) ?? -1;
        if ((layer < 0 || !this.complete.has(key)) && bakes < maxBakes) {
          layer = this.bake(key, c, r, layer);
          bakes += 1;
        }
        if (layer >= 0) {
          this.lastUse[layer] = this.frame;
          visible.push([c, r, layer]);
        }
      }
    }
    this.stats.visible = visible.length;
    let incomplete = 0;
    for (const [c, r] of visible) if (!this.complete.has(r * this.cols + c)) incomplete += 1;
    this.stats.incomplete = incomplete;
    for (const [c, r, layer] of visible) {
      this.batch.push(c * CHUNK_W, r * CHUNK_H, CHUNK_W, CHUNK_H, 0, 0, this.texW, this.texH, layer, 1);
    }
  }

  private freeLayer(): number {
    let best = -1;
    let bestUse = Infinity;
    for (let l = 0; l < this.layers; l += 1) {
      if (this.chunkOfLayer[l] < 0) return l;
      if (this.lastUse[l] < this.frame && this.lastUse[l] < bestUse) {
        bestUse = this.lastUse[l];
        best = l;
      }
    }
    return best;
  }

  private bake(key: number, col: number, row: number, current: number): number {
    const map = this.map!;
    let layer = current;
    if (layer < 0) {
      layer = this.freeLayer();
      if (layer < 0) return -1;
      const old = this.chunkOfLayer[layer];
      if (old >= 0) {
        this.layerOfChunk.delete(old);
        this.complete.delete(old);
      }
      this.chunkOfLayer[layer] = key;
      this.layerOfChunk.set(key, layer);
      this.stats.baked += 1;
    } else {
      this.stats.rebakes += 1;
    }
    const gl = this.gl;
    const x0 = col * CHUNK_W;
    const y0 = row * CHUNK_H;
    let ready = true;
    const cellW = map.worldW / map.tileCols;
    const cellH = map.worldH / map.tileRows;
    const tc0 = Math.floor(x0 / cellW);
    const tc1 = Math.min(map.tileCols - 1, Math.ceil((x0 + CHUNK_W) / cellW) - 1);
    const tr0 = Math.floor(y0 / cellH);
    const tr1 = Math.min(map.tileRows - 1, Math.ceil((y0 + CHUNK_H) / cellH) - 1);
    const pushFrame = (action: ArtAction, f: number, ox: number, oy: number, inset = 0) => {
      const o = f * FRAME_WORDS;
      const page = action.frames[o];
      if (page === EMPTY_PAGE) return;
      const slot = this.pages.layer(page);
      if (slot < 0) {
        ready = false;
        return;
      }
      const fr = action.frames;
      this.bakeBatch.push(ox + fr[o + 5], oy + fr[o + 6], fr[o + 7], fr[o + 8],
        fr[o + 1] + inset, fr[o + 2] + inset, fr[o + 3] - 2 * inset, fr[o + 4] - 2 * inset, slot, 1);
    };
    for (let r = tr0; r <= tr1; r += 1) {
      for (let c = tc0; c <= tc1; c += 1) {
        const encoded = map.tileIndices[r * map.tileCols + c];
        const action = encoded > 0 ? this.tileActions[encoded - 1] : null;
        if (action) pushFrame(action, 0, c * cellW, r * cellH, TILE_INSET);
      }
    }
    const g = map.ground;
    for (const i of this.buckets.get(key) ?? []) {
      const action = this.groundActions[i];
      if (action) pushFrame(action, 0, g.x1[i], g.y1[i]);
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.fbo);
    gl.framebufferTextureLayer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, this.texture, 0, layer);
    gl.viewport(0, 0, this.texW, this.texH);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    this.bakeBatch.flush(this.pages.texture, this.pages.pageSize, this.pages.pageSize, { x: x0, y: y0, w: CHUNK_W, h: CHUNK_H, offscreen: true });
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    if (ready) this.complete.add(key);
    else this.complete.delete(key);
    return layer;
  }
}
