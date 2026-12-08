import { existsSync, mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  ANDROID_SHELL,
  MIME,
  decodeIndex,
  encodeIndex,
  isJsonPath,
  mimeOf,
  offOriginUrls,
  packNativeAssets,
  packWebTree,
} from '../../scripts/pack-apk.mjs';

describe('APK pack index (XLPK v1, read by XlqyAssetPack.kt)', () => {
  it('round-trips entries with their shard, offset, length and mime', () => {
    const entries = [
      { key: 'assets/content-index.bin', shard: 0, offset: 0, length: 524_288, mime: MIME.octet },
      { key: 'assets/packs/map-000.bin', shard: 3, offset: 2 ** 33, length: 412_345, mime: MIME.octet },
      { key: 'assets/audio/music/城镇001.mp3', shard: 1, offset: 77, length: 2_383_122, mime: MIME.mp3 },
    ];
    const back = decodeIndex(encodeIndex(entries, 4));
    expect(back).toEqual({ version: 1, shardCount: 4, entries });
  });

  it('starts with the XLPK magic and version 1, little-endian', () => {
    const entries = [{ key: 'assets/content-index.bin', shard: 0, offset: 0, length: 4, mime: 0 }];
    const bytes = encodeIndex(entries, 1);
    expect(Array.from(bytes.subarray(0, 8))).toEqual([0x58, 0x4c, 0x50, 0x4b, 1, 0, 0, 0]);
  });
});

describe('APK pack gates & unified client tree packaging', () => {
  it('refuses JSON, manifests and source maps', () => {
    const paths = ['assets/maps/a.json', 'manifest.webmanifest', 'glue.js.map', 'assets/content-index.bin'];
    expect(paths.map(isJsonPath)).toEqual([true, true, true, false]);
  });

  it('finds off-origin URLs in the bundle but allows the app origin and XML namespaces', () => {
    const text =
      'a="http://www.w3.org/2000/svg";b="https://appassets.androidplatform.net/x";c="https://cdn.example.com/a.webp"';
    expect(offOriginUrls(text, false)).toEqual(['https://cdn.example.com/a.webp']);
  });

  it('serves images and audio with their own mime codes', () => {
    const files = ['p.webp', 'p.png', 'm.mp3', 's.wav', 'f.bin'];
    expect(files.map(mimeOf)).toEqual([MIME.webp, MIME.png, MIME.mp3, MIME.wav, MIME.octet]);
  });

  it('packs a unified client deploy tree into assets/web + XLPK shards', () => {
    const root = mkdtempSync(path.join(tmpdir(), 'xlqy-pack-test-'));
    try {
      const tree = path.join(root, 'tree');
      const out = path.join(root, 'out');
      mkdirSync(path.join(tree, 'assets', 'packs'), { recursive: true });
      mkdirSync(path.join(tree, 'snippets', 'mod'), { recursive: true });

      writeFileSync(
        path.join(tree, 'index.html'),
        '<!doctype html><meta name="xlqy-server-http-base" content="https://appassets.androidplatform.net">',
      );
      writeFileSync(path.join(tree, 'xlqy-bevy.js'), 'export default 1;');
      writeFileSync(path.join(tree, 'xlqy-bevy.part0-deadbeef.wasm'), Buffer.from([0, 97, 115, 109]));
      writeFileSync(path.join(tree, 'snippets', 'mod', 'inline.js'), 'export const ok = true;');
      writeFileSync(path.join(tree, '_headers'), '/*\n  Access-Control-Allow-Origin: *\n');
      writeFileSync(path.join(tree, 'service-worker.js'), '// retire');
      writeFileSync(path.join(tree, 'assets', 'content-index.bin'), Buffer.from([1, 2, 3, 4]));
      writeFileSync(path.join(tree, 'assets', 'packs', 'ui-001.bin'), Buffer.from([9, 8, 7, 6, 5]));

      const summary = packWebTree({
        tree,
        out,
        allowLocal: false,
      });
      expect(summary.webFiles).toBe(4);
      expect(summary.packedFiles).toBe(2);
      expect(existsSync(path.join(out, 'web', 'index.html'))).toBe(true);
      expect(existsSync(path.join(out, 'web', 'xlqy-bevy.part0-deadbeef.wasm'))).toBe(true);
      expect(existsSync(path.join(out, 'web', '_headers'))).toBe(false);
      // The app downloads nothing (docs/mobile-redesign.md §0): no update origins.
      expect(readFileSync(path.join(out, 'xlqy-update.cfg'), 'utf8')).not.toContain('origins=');

      const idx = decodeIndex(readFileSync(path.join(out, 'xlqy-assets.idx')));
      expect(idx.entries.map((e) => e.key)).toEqual([
        'assets/content-index.bin',
        'assets/packs/ui-001.bin',
      ]);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  it('stamps the APK shell and its built-in logic build for the logic updater', () => {
    // Arrange
    const root = mkdtempSync(path.join(tmpdir(), 'xlqy-pack-native-'));
    try {
      const assets = path.join(root, 'assets');
      const out = path.join(root, 'out');
      mkdirSync(assets, { recursive: true });
      writeFileSync(path.join(assets, 'content-index.bin'), Buffer.from([1, 2, 3, 4]));

      // Act
      packNativeAssets({
        assetsRoot: assets,
        out,
        releaseTag: 'xlqy@0.8.30+abc',
        wsUrl: 'wss://game.example.com/ws',
        logicSeq: 7,
      });

      // Assert
      const cfg = readFileSync(path.join(out, 'xlqy-update.cfg'), 'utf8');
      expect(cfg).toContain(`shell=${ANDROID_SHELL}\n`);
      expect(cfg).toContain('logic_seq=7\n');
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });
});
