import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { ArtTable, EMPTY_PAGE, FRAME_WORDS, frameIndex } from '../../src/render/art_table';

// Written by tools/mobile_atlas/test_mobile_atlas.py (the Python writer), read here
// with the flatc-rs TypeScript readers: the two sides agree on schema/mobile/art.fbs.
const fixture = new Uint8Array(readFileSync(resolve(import.meta.dirname, '../fixtures/art-tiny.xlart')));

describe('ArtTable', () => {
  it('reads the sprites, frames and anchors the Python tool wrote', () => {
    // Arrange / Act
    const table = ArtTable.parse(fixture);

    // Assert
    const stand = table.sprites.get('enemies/b')!.actions.get('站立')!;
    expect(table.scale).toBeCloseTo(0.84, 5);
    expect([stand.directions, stand.framesPerDirection, stand.frameMs]).toEqual([1, 2, 160]);
    expect(Array.from(stand.frames.subarray(0, FRAME_WORDS))).toEqual([0, 1, 1, 10, 20, -5, -18, 12, 24]);
    expect(stand.frames[FRAME_WORDS]).toBe(EMPTY_PAGE);
  });

  it('resolves composite layers and their paint orders', () => {
    // Arrange / Act
    const comp = ArtTable.parse(fixture).composites.get('player/x/站立')!;

    // Assert
    expect(comp.layers.map((l) => l.key)).toEqual(['enemies/a', 'enemies/b']);
    expect(Array.from(comp.orders)).toEqual([1, 0, 0, 0xff]);
  });

  it('lists the pages', () => {
    // Arrange / Act
    const table = ArtTable.parse(fixture);

    // Assert
    expect(table.pages).toEqual([{ file: 'pages/p-000.webp', width: 2048, height: 2048, bytes: 1234 }]);
  });

  it('rejects a buffer without the XLMA identifier', () => {
    // Arrange
    const broken = fixture.slice();
    broken[4] = 0;

    // Act / Assert
    expect(() => ArtTable.parse(broken)).toThrow(/identifier/);
  });
});

describe('frameIndex', () => {
  it('loops within the direction row', () => {
    // Arrange
    const action = { name: 'a', directions: 8, framesPerDirection: 10, frameMs: 80, frames: new Int32Array(0) };

    // Act
    const index = frameIndex(action, 3, 80 * 12);

    // Assert
    expect(index).toBe(3 * 10 + 2);
  });
});
