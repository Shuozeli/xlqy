// PageCache residency on the device: a working set larger than the budget
// must cost missing sprites, never a fetch/decode loop (found on the Pixel
// 10a with the full atlas: 582 re-decodes and 530 duplicate queue entries
// in a few seconds before this fix).
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../src/render/gl', () => ({ createArrayTexture: () => ({}) }));

import type { ArtTable } from '../../src/render/art_table';
import { PageCache } from '../../src/render/page_cache';

const PAGE = 2048;
const pageBytes = PAGE * PAGE * 4;

function table(pages: number): ArtTable {
  return {
    scale: 0.84,
    pages: Array.from({ length: pages }, (_, i) => ({ file: `pages/p-${i}.webp`, width: PAGE, height: PAGE, bytes: 1 })),
    sprites: new Map(),
    composites: new Map(),
  } as unknown as ArtTable;
}

const gl = { TEXTURE_2D_ARRAY: 0, RGBA: 0, UNSIGNED_BYTE: 0, bindTexture: () => {}, texSubImage3D: () => {} } as unknown as WebGL2RenderingContext;

let fetched: string[] = [];

beforeEach(() => {
  fetched = [];
  vi.stubGlobal('fetch', async (url: string) => {
    fetched.push(url);
    return { ok: true, blob: async () => new Blob() };
  });
  vi.stubGlobal('createImageBitmap', async () => ({ width: PAGE, height: PAGE, close: () => {} }));
});

afterEach(() => {
  vi.unstubAllGlobals();
});

/** One rendered frame that draws `pages`, then lets pending promises settle. */
async function frame(cache: PageCache, pages: number[]): Promise<void> {
  cache.beginFrame();
  for (const p of pages) cache.layer(p);
  for (let i = 0; i < 5; i += 1) await Promise.resolve();
}

describe('PageCache', () => {
  it('fetches each wanted page once even when the view needs more pages than slots', async () => {
    // Arrange
    const cache = new PageCache(gl, table(6), '/atlas', 2 * pageBytes);

    // Act
    for (let f = 0; f < 40; f += 1) await frame(cache, [0, 1, 2, 3]);

    // Assert
    expect(cache.stats.slots).toBe(2);
    expect(new Set(fetched).size).toBe(fetched.length);
    expect(cache.stats.pending).toBeLessThanOrEqual(4);
  });

  it('uploads a decoded page into a free slot and draws it', async () => {
    // Arrange
    const cache = new PageCache(gl, table(3), '/atlas', 3 * pageBytes);

    // Act
    for (let f = 0; f < 6; f += 1) await frame(cache, [1]);

    // Assert
    expect(cache.isResident(1)).toBe(true);
    expect(cache.stats.loads).toBe(1);
  });

  it('retries a page whose decode failed once it is due, instead of giving up for the session', async () => {
    // Arrange: the first decode fails (a busy phone out of memory), later ones work.
    let decodes = 0;
    vi.stubGlobal('createImageBitmap', async () => {
      decodes += 1;
      if (decodes === 1) throw new Error('decode failed');
      return { width: PAGE, height: PAGE, close: () => {} };
    });
    let now = 0;
    vi.spyOn(performance, 'now').mockImplementation(() => now);
    const cache = new PageCache(gl, table(2), '/atlas', 2 * pageBytes);
    for (let f = 0; f < 4; f += 1) await frame(cache, [1]);
    const afterFailure = cache.isResident(1);

    // Act: past the first retry delay.
    now = 1_500;
    for (let f = 0; f < 6; f += 1) await frame(cache, [1]);

    // Assert
    expect(afterFailure).toBe(false);
    expect(cache.stats.failures).toBe(1);
    expect(cache.isResident(1)).toBe(true);
  });

  it('drops a queued page that no frame asks for any more', async () => {
    // Arrange
    const cache = new PageCache(gl, table(8), '/atlas', 1 * pageBytes);
    await frame(cache, [0, 5]);

    // Act
    for (let f = 0; f < 40; f += 1) await frame(cache, [0]);

    // Assert
    expect(fetched).not.toContain('/atlas/pages/p-5.webp');
    expect(cache.stats.dropped).toBe(1);
  });
});
