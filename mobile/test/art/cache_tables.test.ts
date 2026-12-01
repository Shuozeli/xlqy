import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { fnvLow } from '../../src/art/noise';
import { SpriteCache, type CanvasFactory } from '../../src/art/sprite_cache';
import { ArtTables } from '../../src/art/tables';
import { MockCtx } from './mock_ctx';

interface Fake {
  width: number;
  height: number;
  ctx: MockCtx;
}

const factory: CanvasFactory<Fake> = (w, h) => {
  const ctx = new MockCtx();
  return { canvas: { width: w, height: h, ctx }, ctx };
};

describe('SpriteCache', () => {
  it('draws once per key and returns the cached canvas on a hit', () => {
    // Arrange
    const cache = new SpriteCache({ factory });
    let draws = 0;
    const draw = () => void draws++;

    // Act
    const a = cache.get('k', 10, 10, draw);
    const b = cache.get('k', 10, 10, draw);

    // Assert
    expect(b).toBe(a);
    expect(draws).toBe(1);
    expect(cache.bytes).toBe(400);
  });

  it('evicts the least recently used sprite to stay within its byte budget', () => {
    // Arrange: room for two 10x10 sprites (400 B each).
    const cache = new SpriteCache({ factory, budgetBytes: 800 });
    const noop = () => {};
    cache.get('a', 10, 10, noop);
    cache.get('b', 10, 10, noop);
    cache.get('a', 10, 10, noop); // `a` becomes most recent

    // Act
    cache.get('c', 10, 10, noop);

    // Assert
    expect([cache.has('a'), cache.has('b'), cache.has('c')]).toEqual([true, false, true]);
    expect(cache.bytes).toBe(800);
  });

  it('returns but does not keep a sprite larger than the budget', () => {
    // Arrange
    const cache = new SpriteCache({ factory, budgetBytes: 100 });

    // Act
    const big = cache.get('big', 20, 20, () => {});

    // Assert
    expect(big.width).toBe(20);
    expect(cache.size).toBe(0);
  });

  it('clears every entry', () => {
    // Arrange
    const cache = new SpriteCache({ factory });
    cache.get('a', 4, 4, () => {});

    // Act
    cache.clear();

    // Assert
    expect([cache.size, cache.bytes]).toEqual([0, 0]);
  });
});

function table(magic: string, row: number, rows: number[][], layout: ('u32' | 'u16' | 'u8')[]): ArrayBuffer {
  const buf = new ArrayBuffer(8 + rows.length * row);
  const view = new DataView(buf);
  for (let i = 0; i < 4; i++) view.setUint8(i, magic.charCodeAt(i));
  view.setUint32(4, rows.length, true);
  [...rows].sort((p, q) => p[0] - q[0]).forEach((values, r) => {
    let at = 8 + r * row;
    values.forEach((v, i) => {
      const t = layout[i];
      if (t === 'u32') view.setUint32(at, v, true);
      else if (t === 'u16') view.setUint16(at, v, true);
      else view.setUint8(at, v);
      at += t === 'u32' ? 4 : t === 'u16' ? 2 : 1;
    });
  });
  return buf;
}

describe('ArtTables', () => {
  it('finds tiles, objects and actors by path in synthetic tables', () => {
    // Arrange
    const tilePath = 'tiles/七星洞/0085_f000.png';
    const objPath = 'img/树木/侧柏/001_f000.png';
    const tiles = table('XPT1', 8, [[fnvLow(tilePath), 60, 120, 50, 33], [fnvLow('tiles/x/1_f000.png'), 1, 2, 3, 4]], ['u32', 'u8', 'u8', 'u8', 'u8']);
    const objects = table('XPO1', 20, [[fnvLow(objPath), 200, 300, 10, 20, 190, 290, 40, 90, 30, 180]], ['u32', 'u16', 'u16', 'u16', 'u16', 'u16', 'u16', 'u8', 'u8', 'u8', 'u8']);
    const actors = table('XPA1', 8, [[fnvLow('enemies/sheets/abc.png'), 7, 8, 9, 0]], ['u32', 'u8', 'u8', 'u8', 'u8']);
    const art = new ArtTables({ tiles, objects, actors });

    // Act
    const found = [art.tileColor(tilePath), art.objectMeta(objPath), art.actorColor('enemies', 'abc')];
    const missing = [art.tileColor('tiles/none/9_f000.png'), art.actorColor('pets', 'abc')];

    // Assert
    expect(found).toEqual([
      { color: [60, 120, 50], rough: 33 },
      { w: 200, h: 300, x0: 10, y0: 20, x1: 190, y1: 290, color: [40, 90, 30], cover: 180 },
      [7, 8, 9],
    ]);
    expect(missing).toEqual([undefined, undefined]);
  });

  it('treats a missing or foreign buffer as an empty table', () => {
    // Arrange
    const bogus = table('NOPE', 8, [[1, 1, 1, 1, 1]], ['u32', 'u8', 'u8', 'u8', 'u8']);

    // Act
    const art = new ArtTables({ tiles: bogus });

    // Assert
    expect([art.tiles.count, art.objects.count, art.tileColor('tiles/a.png')]).toEqual([0, 0, undefined]);
  });

  const built = resolve(process.cwd(), 'public/art/tiles.bin');
  it.skipIf(!existsSync(built))('answers a known tile from the built table with a tile-like colour', () => {
    // Arrange
    const bytes = readFileSync(built);
    const art = new ArtTables({ tiles: bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) });

    // Act
    const meta = art.tileColor('tiles/七星洞/0085_f000.png');

    // Assert
    expect(art.tiles.count).toBeGreaterThan(1000);
    expect(meta).toBeDefined();
  });
});
