// Byte-budgeted residency of atlas pages on the GPU (docs/mobile-redesign.md
// §6.2 budgets). The pages live in the slots of one 2D-array texture sized
// to the budget; a page is fetched, decoded off the main thread with
// createImageBitmap, uploaded into a free (or least recently used) slot and
// only then drawn. A page that is not resident yet is simply skipped.
//
// A page is fetched and decoded only when a slot can take it (a free slot or
// one not drawn in the last two frames), requests no frame has repeated for
// STALE_FRAMES are dropped, and a decoded page waits for a slot instead of
// being decoded again (the full atlas's working set can exceed the budget:
// that costs a missing sprite, never a decode loop).

import type { ArtTable } from './art_table';
import { createArrayTexture } from './gl';

export interface PageCacheStats {
  slots: number;
  resident: number;
  bytesResident: number;
  budgetBytes: number;
  loads: number;
  evictions: number;
  /** Decoded pages that had to wait for a slot (every slot drawn that frame). */
  overflow: number;
  /** Requests dropped because no frame wanted the page any more. */
  dropped: number;
  /** Page loads that failed (each retried later). */
  failures: number;
  decodeMs: number;
  uploadMs: number;
  pending: number;
}

/** First retry of a page that failed to load, doubling up to RETRY_MAX_MS. */
export const RETRY_MS = 1_000;
export const RETRY_MAX_MS = 30_000;

/** A queued page nobody asked for in this many frames is dropped. */
const STALE_FRAMES = 30;
/** Uploads per frame at most (texSubImage3D of a 2048² page is several ms on a phone). */
const UPLOADS_PER_FRAME = 1;

export class PageCache {
  readonly texture: WebGLTexture;
  readonly slots: number;
  readonly pageSize: number;
  private readonly slotOfPage: Int16Array;
  private readonly pageOfSlot: Int32Array;
  private readonly lastUse: Float64Array;
  /** The last frame each page was asked for. */
  private readonly wanted: Float64Array;
  /** Queued, in flight or decoded-and-waiting. */
  private readonly loading = new Set<number>();
  /** Pages whose last fetch or decode failed, and when to try again. */
  private readonly failed = new Map<number, { tries: number; retryAt: number }>();
  private readonly queue: number[] = [];
  private readonly ready: { page: number; bitmap: ImageBitmap }[] = [];
  private inflight = 0;
  private frame = 0;
  readonly stats: PageCacheStats;

  constructor(
    private readonly gl: WebGL2RenderingContext,
    private readonly table: ArtTable,
    private readonly baseUrl: string,
    budgetBytes: number,
    private readonly maxInflight = 4,
  ) {
    this.pageSize = table.pages[0]?.width ?? 2048;
    const pageBytes = this.pageSize * this.pageSize * 4;
    this.slots = Math.max(1, Math.min(table.pages.length, Math.floor(budgetBytes / pageBytes)));
    this.texture = createArrayTexture(gl, this.pageSize, this.pageSize, this.slots);
    this.slotOfPage = new Int16Array(table.pages.length).fill(-1);
    this.pageOfSlot = new Int32Array(this.slots).fill(-1);
    this.lastUse = new Float64Array(this.slots).fill(-1);
    this.wanted = new Float64Array(table.pages.length).fill(-1);
    this.stats = {
      slots: this.slots,
      resident: 0,
      bytesResident: 0,
      budgetBytes: this.slots * pageBytes,
      loads: 0,
      evictions: 0,
      overflow: 0,
      dropped: 0,
      failures: 0,
      decodeMs: 0,
      uploadMs: 0,
      pending: 0,
    };
  }

  /** Call once per rendered frame before any `layer()` lookups. */
  beginFrame(): void {
    this.frame += 1;
    let uploads = 0;
    while (uploads < UPLOADS_PER_FRAME && this.ready.length > 0) {
      const slot = this.pickSlot();
      if (slot < 0) break;
      const { page, bitmap } = this.ready.shift()!;
      this.loading.delete(page);
      if (this.frame - this.wanted[page] > STALE_FRAMES) {
        bitmap.close();
        this.stats.dropped += 1;
        continue;
      }
      this.upload(page, bitmap, slot);
      uploads += 1;
    }
    this.pump();
  }

  /** The array layer holding `page`, or -1 (and the page is requested). */
  layer(page: number): number {
    this.wanted[page] = this.frame;
    const slot = this.slotOfPage[page];
    if (slot >= 0) {
      this.lastUse[slot] = this.frame;
      return slot;
    }
    if (!this.loading.has(page) && this.retryDue(page)) {
      this.loading.add(page);
      this.queue.push(page);
    }
    return -1;
  }

  /** Whether `page` may be requested now (never failed, or its retry is due). */
  private retryDue(page: number): boolean {
    const failure = this.failed.get(page);
    return !failure || performance.now() >= failure.retryAt;
  }

  isResident(page: number): boolean {
    return this.slotOfPage[page] >= 0;
  }

  /** Free or evictable slots now (not counting decoded pages already waiting). */
  private room(): number {
    let n = 0;
    for (let s = 0; s < this.slots; s += 1) {
      if (this.pageOfSlot[s] < 0 || this.lastUse[s] < this.frame - 1) n += 1;
    }
    return n - this.ready.length - this.inflight;
  }

  private pump(): void {
    // Drop requests no frame repeated lately (the view moved on).
    for (let i = this.queue.length - 1; i >= 0; i -= 1) {
      const page = this.queue[i];
      if (this.frame - this.wanted[page] > STALE_FRAMES) {
        this.queue.splice(i, 1);
        this.loading.delete(page);
        this.stats.dropped += 1;
      }
    }
    let room = this.room();
    while (this.inflight < this.maxInflight && this.queue.length > 0 && room > 0) {
      const page = this.queue.shift()!;
      this.inflight += 1;
      room -= 1;
      void this.load(page).finally(() => {
        this.inflight -= 1;
      });
    }
    this.stats.pending = this.queue.length + this.inflight + this.ready.length;
  }

  private async load(page: number): Promise<void> {
    const info = this.table.pages[page];
    const t0 = performance.now();
    try {
      const res = await fetch(`${this.baseUrl}/${info.file}`);
      if (!res.ok) throw new Error(String(res.status));
      const bitmap = await createImageBitmap(await res.blob(), { premultiplyAlpha: 'premultiply', colorSpaceConversion: 'none' });
      this.stats.decodeMs += performance.now() - t0;
      this.ready.push({ page, bitmap });
    } catch {
      // A failed fetch or decode (out of memory on a busy phone) is retried
      // later, never given up for the session: every sprite on it would stay
      // invisible (monsters on a field page, found on the device).
      const tries = (this.failed.get(page)?.tries ?? 0) + 1;
      this.failed.set(page, { tries, retryAt: performance.now() + Math.min(RETRY_MAX_MS, RETRY_MS * 2 ** (tries - 1)) });
      this.stats.failures += 1;
      this.loading.delete(page);
    }
  }

  private upload(page: number, bitmap: ImageBitmap, slot: number): void {
    const old = this.pageOfSlot[slot];
    if (old >= 0) {
      this.slotOfPage[old] = -1;
      this.stats.evictions += 1;
      this.stats.resident -= 1;
    }
    const gl = this.gl;
    const t1 = performance.now();
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.texture);
    gl.texSubImage3D(gl.TEXTURE_2D_ARRAY, 0, 0, 0, slot, bitmap.width, bitmap.height, 1, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
    this.stats.uploadMs += performance.now() - t1;
    bitmap.close();
    this.failed.delete(page);
    this.pageOfSlot[slot] = page;
    this.slotOfPage[page] = slot;
    this.lastUse[slot] = this.frame;
    this.stats.loads += 1;
    this.stats.resident += 1;
    this.stats.bytesResident = this.stats.resident * this.pageSize * this.pageSize * 4;
  }

  private pickSlot(): number {
    let best = -1;
    let bestUse = Infinity;
    for (let s = 0; s < this.slots; s += 1) {
      if (this.pageOfSlot[s] < 0) return s;
      // Never evict a page drawn in the current or previous frame.
      if (this.lastUse[s] < this.frame - 1 && this.lastUse[s] < bestUse) {
        bestUse = this.lastUse[s];
        best = s;
      }
    }
    return best;
  }
}
