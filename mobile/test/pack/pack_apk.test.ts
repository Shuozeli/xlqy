import { describe, expect, it } from 'vitest';
import { MIME, decodeIndex, encodeIndex, isJsonPath, mimeOf, offOriginUrls } from '../../scripts/pack-apk.mjs';

describe('APK pack index (XLPK v1, read by XlqyAssetPack.kt)', () => {
  it('round-trips entries with their shard, offset, length and mime', () => {
    // Arrange
    const entries = [
      { key: 'static/atlas/art.xlart', shard: 0, offset: 0, length: 9_268_612, mime: MIME.octet },
      { key: 'static/atlas/pages/enemies-000.webp', shard: 3, offset: 2 ** 33, length: 412_345, mime: MIME.webp },
      { key: 'static/audio/music/城镇001.mp3', shard: 1, offset: 77, length: 2_383_122, mime: MIME.mp3 },
    ];

    // Act
    const back = decodeIndex(encodeIndex(entries, 4));

    // Assert
    expect(back).toEqual({ version: 1, shardCount: 4, entries });
  });

  it('starts with the XLPK magic and version 1, little-endian', () => {
    // Arrange
    const entries = [{ key: 'nav/a.fbs', shard: 0, offset: 0, length: 1, mime: 0 }];

    // Act
    const bytes = encodeIndex(entries, 1);

    // Assert
    expect(Array.from(bytes.subarray(0, 8))).toEqual([0x58, 0x4c, 0x50, 0x4b, 1, 0, 0, 0]);
  });
});

describe('APK pack gates', () => {
  it('refuses JSON, manifests and source maps', () => {
    // Arrange
    const paths = ['static/maps/a.json', 'manifest.webmanifest', 'assets/main.js.map', 'static/atlas/art.xlart'];

    // Act
    const json = paths.map(isJsonPath);

    // Assert
    expect(json).toEqual([true, true, true, false]);
  });

  it('finds off-origin URLs in the bundle but allows the app origin and XML namespaces', () => {
    // Arrange
    const text = 'a="http://www.w3.org/2000/svg";b="https://appassets.androidplatform.net/x";c="https://cdn.example.com/a.webp"';

    // Act
    const bad = offOriginUrls(text);

    // Assert
    expect(bad).toEqual(['https://cdn.example.com/a.webp']);
  });

  it('serves images and audio with their own mime codes', () => {
    // Arrange
    const files = ['p.webp', 'p.png', 'm.mp3', 's.wav', 'f.fbs'];

    // Act
    const codes = files.map(mimeOf);

    // Assert
    expect(codes).toEqual([MIME.webp, MIME.png, MIME.mp3, MIME.wav, MIME.octet]);
  });
});
