// The WebGL2 world renderer of the mobile client (docs/mobile-redesign.md
// §6.2). Per frame:
//   1. ground: baked 1024x512 chunks (one draw call on the chunk array),
//   2. animated ground objects (one draw call on the page array),
//   3. scene objects + actor layers, Y-sorted on a Uint32Array of
//      (sortY << 16 | instance) keys (one draw call on the page array).
// Nothing is drawn from a page that is not decoded and resident yet.

import { type ArtAction, type ArtComposite, type ArtSprite, type ArtTable, EMPTY_PAGE, FRAME_WORDS, frameIndex } from './art_table';
import { INSTANCE_FLOATS, SpriteBatch, type View } from './gl';
import { GroundChunks } from './ground';
import { PageCache } from './page_cache';
import { ActorAction, type Actor, type FrameSource, type MapData, objectKey } from './frame_source';

export interface RendererOptions {
  /** CSS px per world px (the old APK and the proposal use 0.84). */
  worldScale: number;
  /** Device pixel ratio cap (§6.2: 2). */
  dprCap: number;
  /** Atlas page budget in bytes (§6.2: ~192 MB). */
  pageBudget: number;
  /** Ground chunk budget in bytes. */
  chunkBudget: number;
  /** Ground chunks baked per frame at most. */
  bakesPerFrame: number;
}

export const DEFAULT_OPTIONS: RendererOptions = {
  worldScale: 0.84,
  dprCap: 2,
  pageBudget: 192 * 1024 * 1024,
  chunkBudget: 48 * 1024 * 1024,
  bakesPerFrame: 2,
};

// Each list ends with 死亡: chests and resource nodes (一级宝箱 …) have no
// other action, so they stand in their only pose (as the desktop shows them).
const ACTION_NAMES: Record<number, readonly string[]> = {
  [ActorAction.Stand]: ['站立', '死亡'],
  [ActorAction.Run]: ['跑步', '站立', '死亡'],
  [ActorAction.Attack]: ['攻击', '攻01', '站立', '死亡'],
  [ActorAction.Die]: ['死亡', '站立'],
};
const MOUNT_ACTIONS: Record<number, string> = { [ActorAction.Run]: '骑行' };
const MAX_SORTED = 0xffff;

const JOB_NAMES: Record<string, string> = { warrior: '武士', mage: '法师', taoist: '道士' };

/** `player/warrior-male` -> the rider composite prefix `mount/武士-001-男` (mount look 001). */
export function mountPrefix(look: string): string {
  const m = look.match(/^player\/(warrior|mage|taoist)-(male|female)$/);
  const job = JOB_NAMES[m?.[1] ?? 'warrior'];
  return `mount/${job}-001-${m?.[2] === 'female' ? '女' : '男'}`;
}

export interface FrameCounters {
  /** Draw calls of the on-screen passes (ground, animated ground, Y-sorted layer). */
  draws: number;
  /** Offscreen ground-chunk bake draw calls this frame (amortised; 0 when nothing new is visible). */
  bakeDraws: number;
  instances: number;
  sceneObjects: number;
  actors: number;
  pagesTouched: number;
  /** Sprite frames skipped this frame because their page was not resident yet. */
  framesMissing: number;
  renderMs: number;
}

export class WorldRenderer {
  readonly gl: WebGL2RenderingContext;
  readonly pages: PageCache;
  readonly ground: GroundChunks;
  private readonly batch: SpriteBatch;
  private readonly opts: RendererOptions;
  private map: MapData | null = null;
  private sceneActions: (ArtAction | null)[] = [];
  private staging = new Float32Array(4096 * INSTANCE_FLOATS);
  private keys = new Uint32Array(4096);
  private touched = new Uint8Array(0);
  private raf = 0;
  private bakeDrawsBefore = 0;
  private camX = 0;
  private camY = 0;
  /** The last frame's view in world px (`x`, `y` top-left) and CSS px per world px. */
  readonly camera = { x: 0, y: 0, w: 0, h: 0, scale: 0 };
  /** Smallest world y staged since `topY` was reset (the drawn sprite's top edge). */
  private topY = Infinity;
  private missingFrames = 0;
  /** Player composites with their clothes/weapon layers swapped to the actor's looks. */
  private readonly dressed = new Map<string, ArtComposite | null>();
  readonly counters: FrameCounters = { draws: 0, bakeDraws: 0, instances: 0, sceneObjects: 0, actors: 0, pagesTouched: 0, framesMissing: 0, renderMs: 0 };
  /** Called after every rendered frame with its rAF timestamp. */
  onFrame: ((now: number) => void) | null = null;

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly table: ArtTable,
    private readonly source: FrameSource,
    atlasUrl: string,
    options: Partial<RendererOptions> = {},
  ) {
    this.opts = { ...DEFAULT_OPTIONS, ...options };
    const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, premultipliedAlpha: true, powerPreference: 'high-performance' });
    if (!gl) throw new Error('WebGL2 unavailable');
    this.gl = gl;
    this.batch = new SpriteBatch(gl);
    this.pages = new PageCache(gl, table, atlasUrl, this.opts.pageBudget);
    this.ground = new GroundChunks(gl, table, this.pages, this.batch, this.opts.chunkBudget);
    this.touched = new Uint8Array(table.pages.length);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }

  /** Atlas lookups for frame sources. */
  hasSprite(key: string): boolean {
    return this.table.sprites.has(key);
  }

  hasComposite(prefix: string): boolean {
    return this.table.composites.has(`${prefix}/站立`);
  }

  start(): void {
    const loop = (now: number) => {
      this.raf = requestAnimationFrame(loop);
      this.render(now);
      this.onFrame?.(now);
    };
    this.raf = requestAnimationFrame(loop);
  }

  stop(): void {
    cancelAnimationFrame(this.raf);
  }

  private setMap(map: MapData): void {
    this.map = map;
    this.ground.setMap(map);
    this.sceneActions = map.scene.sprite.map((path) => this.table.sprites.get(objectKey(path))?.actions.get('static') ?? null);
    this.camX = this.camY = 0;
  }

  render(now: number): void {
    const t0 = performance.now();
    const gl = this.gl;
    const dpr = Math.min(this.opts.dprCap, window.devicePixelRatio || 1);
    const cssW = this.canvas.clientWidth;
    const cssH = this.canvas.clientHeight;
    const w = Math.max(1, Math.round(cssW * dpr));
    const h = Math.max(1, Math.round(cssH * dpr));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
    const map = this.source.map();
    if (map && map !== this.map) this.setMap(map);
    this.pages.beginFrame();
    this.batch.resetStats();
    this.bakeDrawsBefore = this.ground.bakeDraws;
    this.touched.fill(0);
    this.missingFrames = 0;
    const actors = this.source.actors(now);
    const hero = this.source.hero();
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, w, h);
    gl.clearColor(0.06, 0.06, 0.08, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    if (!this.map || !hero) {
      this.counters.renderMs = performance.now() - t0;
      return;
    }
    const viewW = cssW / this.opts.worldScale;
    const viewH = cssH / this.opts.worldScale;
    const clamp = (v: number, half: number, size: number) => (size <= 2 * half ? size / 2 : Math.min(Math.max(v, half), size - half));
    this.camX = clamp(hero.x, viewW / 2, this.map.worldW);
    this.camY = clamp(hero.y, viewH / 2, this.map.worldH);
    const view: View = { x: this.camX - viewW / 2, y: this.camY - viewH / 2, w: viewW, h: viewH, offscreen: false };
    this.camera.x = view.x;
    this.camera.y = view.y;
    this.camera.w = viewW;
    this.camera.h = viewH;
    this.camera.scale = this.opts.worldScale;
    const x0 = view.x;
    const y0 = view.y;
    const x1 = x0 + viewW;
    const y1 = y0 + viewH;

    // 1. Ground chunks.
    this.ground.collect(x0, y0, x1, y1, this.opts.bakesPerFrame);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, w, h);
    this.batch.flush(this.ground.texture, this.ground.texW, this.ground.texH, view);

    // 2. Animated ground objects, in map order.
    const g = this.map.ground;
    for (const i of this.ground.animated) {
      if (g.x2[i] < x0 || g.x1[i] > x1 || g.y2[i] < y0 || g.y1[i] > y1) continue;
      const action = this.ground.groundAction(i);
      if (action) this.pushFrame(action, Math.floor(now / g.frameMs[i]) % action.framesPerDirection, g.x1[i], g.y1[i], 1);
    }
    this.batch.flush(this.pages.texture, this.pages.pageSize, this.pages.pageSize, view);

    // 3. Y-sorted scene objects and actor layers.
    let n = 0;
    const s = this.map.scene;
    let objectsDrawn = 0;
    for (let i = 0; i < s.count; i += 1) {
      if (s.x2[i] < x0 || s.x1[i] > x1 || s.y2[i] < y0 || s.y1[i] > y1) continue;
      const action = this.sceneActions[i];
      if (!action) continue;
      const f = s.frames[i] > 1 ? Math.floor(now / s.frameMs[i]) % action.framesPerDirection : 0;
      const before = n;
      n = this.stage(n, action, f, s.x1[i], s.y1[i], s.sortY[i]);
      if (n > before) objectsDrawn += 1;
    }
    let actorsDrawn = 0;
    const margin = 400;
    for (const a of actors) {
      a.top = NaN;
      if (a.x < x0 - margin || a.x > x1 + margin || a.y < y0 - margin || a.y > y1 + margin) continue;
      const before = n;
      this.topY = Infinity;
      n = this.stageActor(n, a, now);
      if (n > before) {
        actorsDrawn += 1;
        a.top = this.topY;
      }
    }
    const count = Math.min(n, MAX_SORTED);
    const keys = this.keys.subarray(0, count);
    keys.sort();
    this.batch.pushOrdered(this.staging, keys, count);
    this.batch.flush(this.pages.texture, this.pages.pageSize, this.pages.pageSize, view);

    let touched = 0;
    for (let p = 0; p < this.touched.length; p += 1) touched += this.touched[p];
    this.counters.draws = this.batch.draws;
    this.counters.bakeDraws = this.ground.bakeDraws - this.bakeDrawsBefore;
    this.counters.instances = this.batch.instances;
    this.counters.sceneObjects = objectsDrawn;
    this.counters.actors = actorsDrawn;
    this.counters.pagesTouched = touched;
    this.counters.framesMissing = this.missingFrames;
    this.counters.renderMs = performance.now() - t0;
  }

  /** Push one frame straight to the batch (unsorted layers). */
  private pushFrame(action: ArtAction, f: number, ax: number, ay: number, alpha: number): void {
    const fr = action.frames;
    const o = f * FRAME_WORDS;
    const page = fr[o];
    if (page === EMPTY_PAGE) return;
    this.touched[page] = 1;
    const slot = this.pages.layer(page);
    if (slot < 0) {
      this.missingFrames += 1;
      return;
    }
    this.batch.push(ax + fr[o + 5], ay + fr[o + 6], fr[o + 7], fr[o + 8], fr[o + 1], fr[o + 2], fr[o + 3], fr[o + 4], slot, alpha);
  }

  /** Stage one frame for the sorted layer; returns the new staged count. */
  private stage(n: number, action: ArtAction, f: number, ax: number, ay: number, sortY: number): number {
    if (n >= MAX_SORTED) return n;
    const fr = action.frames;
    const o = f * FRAME_WORDS;
    const page = fr[o];
    if (page === EMPTY_PAGE) return n;
    this.touched[page] = 1;
    const slot = this.pages.layer(page);
    if (slot < 0) {
      this.missingFrames += 1;
      return n;
    }
    if ((n + 1) * INSTANCE_FLOATS > this.staging.length) {
      const next = new Float32Array(this.staging.length * 2);
      next.set(this.staging);
      this.staging = next;
      const keys = new Uint32Array(this.keys.length * 2);
      keys.set(this.keys);
      this.keys = keys;
    }
    const d = this.staging;
    let k = n * INSTANCE_FLOATS;
    if (ay + fr[o + 6] < this.topY) this.topY = ay + fr[o + 6];
    d[k++] = ax + fr[o + 5];
    d[k++] = ay + fr[o + 6];
    d[k++] = fr[o + 7];
    d[k++] = fr[o + 8];
    d[k++] = fr[o + 1];
    d[k++] = fr[o + 2];
    d[k++] = fr[o + 3];
    d[k++] = fr[o + 4];
    d[k++] = slot;
    d[k] = 1;
    const y16 = Math.min(0xffff, Math.max(0, Math.round(sortY) + 1024));
    this.keys[n] = ((y16 << 16) | n) >>> 0;
    return n + 1;
  }

  /**
   * The composite with its `clothes-NNN` / `weapon-NNN` layers swapped to
   * the actor's looks (the atlas holds one layer sprite per look; a missing
   * look keeps the composite's own layer).
   */
  private dress(comp: ArtComposite, cloth: number, weapon: number): ArtComposite | null {
    const id = `${comp.key}|${cloth}|${weapon}`;
    const cached = this.dressed.get(id);
    if (cached !== undefined) return cached;
    const pad = (v: number) => String(v).padStart(3, '0');
    const layers = comp.layers
      // Bare hands (weapon 0) draw no weapon layer, as on the desktop.
      .filter((layer) => weapon > 0 || !/\/weapon-\d{3}$/.test(layer.key))
      .map((layer) => {
        const swapped = layer.key
          .replace(/\/clothes-\d{3}$/, `/clothes-${pad(cloth)}`)
          .replace(/\/weapon-\d{3}$/, `/weapon-${pad(weapon)}`);
        return swapped === layer.key ? layer : (this.table.sprites.get(swapped) ?? layer);
      });
    const dressed: ArtComposite = { ...comp, layers };
    this.dressed.set(id, dressed);
    return dressed;
  }

  private stageActor(n: number, a: Actor, now: number): number {
    const t = now - a.since;
    const loop = a.action !== ActorAction.Die;
    if (a.composite) {
      const base = a.mounted ? `${mountPrefix(a.look)}/${MOUNT_ACTIONS[a.action] ?? '骑站'}` : '';
      let comp: ArtComposite | undefined | null = base ? this.table.composites.get(base) : undefined;
      if (!comp) {
        for (const name of ACTION_NAMES[a.action]) {
          comp = this.table.composites.get(`${a.look}/${name}`);
          if (comp) break;
        }
      }
      if (!comp) return n;
      comp = this.dress(comp, a.cloth, a.weapon);
      if (!comp) return n;
      const actionName = comp.key.slice(comp.key.lastIndexOf('/') + 1);
      const stride = comp.layers.length;
      const first = comp.layers[0].actions.get(actionName);
      if (!first) return n;
      const f = frameIndex(first, a.direction, t, loop);
      for (let l = 0; l < stride; l += 1) {
        const id = comp.orders[f * stride + l];
        if (id === undefined || id === 0xff) continue;
        const layer: ArtSprite | undefined = comp.layers[id];
        const action = layer?.actions.get(actionName);
        if (action) n = this.stage(n, action, Math.min(f, action.frames.length / FRAME_WORDS - 1), a.x, a.y, a.y);
      }
      return n;
    }
    const sprite = this.table.sprites.get(a.look);
    if (!sprite) return n;
    let action: ArtAction | undefined;
    for (const name of ACTION_NAMES[a.action]) {
      action = sprite.actions.get(name);
      if (action) break;
    }
    if (!action) return n;
    return this.stage(n, action, frameIndex(action, a.direction, t, loop), a.x, a.y, a.y);
  }
}
