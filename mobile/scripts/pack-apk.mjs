// Pack the unified `client/` (`xlqy-bevy` WASM) deploy tree into the Android
// WebView shell's offline APK assets (zero runtime asset downloads):
//
//   web/<path>            page + JS glue + split WASM parts + snippets/**
//   xlqy-assets.idx       XLPK v1 index read by XlqyAssetPack.kt
//   xlqy-assets-<n>.pack  uncompressed shards (<= 200 MiB) holding assets/**
//                         (content-index*.bin, content-addressed packs/shards,
//                         login catalogue, audio, and UI frames)
//
//   node scripts/pack-apk.mjs --tree dist-web --out android/app/src/main/assets
//
// Fails closed on any JSON/sourcemap file or off-origin URL.
import { createHash } from 'node:crypto';
import {
  closeSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  openSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
  writeSync,
} from 'node:fs';
import path from 'node:path';

export const MAGIC = 'XLPK';
export const VERSION = 1;
export const MAX_SHARD_BYTES = 200 * 1024 * 1024;
export const MIME = { octet: 0, webp: 1, png: 2, jpeg: 3, mp3: 5, wav: 6 };

const BASE_ALLOWED_URL = [
  /^http:\/\/www\.w3\.org\//,
  /^https:\/\/docs\.sentry\.io\//,
  /^https:\/\/appassets\.androidplatform\.net(\/|$)/,
];
const LOCAL_E2E_URL = /^http:\/\/127\.0\.0\.1(:\d+)?(\/|$)/;

export function mimeOf(file) {
  const ext = path.extname(file).toLowerCase();
  return (
    {
      '.webp': MIME.webp,
      '.png': MIME.png,
      '.jpg': MIME.jpeg,
      '.jpeg': MIME.jpeg,
      '.mp3': MIME.mp3,
      '.wav': MIME.wav,
    }[ext] ?? MIME.octet
  );
}

export function isJsonPath(file) {
  return /\.(json|jsonp|webmanifest|map)$/i.test(file);
}

function walk(dir, base = dir, out = []) {
  for (const name of readdirSync(dir).sort()) {
    const full = path.join(dir, name);
    if (statSync(full).isDirectory()) walk(full, base, out);
    else out.push(path.relative(base, full).split(path.sep).join('/'));
  }
  return out;
}

/** Absolute URLs in text files that are not on the allowed origin list. */
export function offOriginUrls(text, allowLocal = process.env.XLQY_ALLOW_LOCAL_WS === '1') {
  const allowed = allowLocal ? [...BASE_ALLOWED_URL, LOCAL_E2E_URL] : BASE_ALLOWED_URL;
  const bad = [];
  for (const match of text.matchAll(/\bhttps?:\/\/[^\s"'`)<>\\]+/g)) {
    if (!allowed.some((re) => re.test(match[0]))) bad.push(match[0]);
  }
  return bad;
}

/** Encode the XLPK v1 index. `entries`: { key, shard, offset, length, mime }. */
export function encodeIndex(entries, shardCount) {
  const parts = [];
  const head = Buffer.alloc(16);
  head.write(MAGIC, 0, 'ascii');
  head.writeUInt32LE(VERSION, 4);
  head.writeUInt32LE(shardCount, 8);
  head.writeUInt32LE(entries.length, 12);
  parts.push(head);
  for (const e of entries) {
    const key = Buffer.from(e.key, 'utf8');
    if (key.length > 0xffff) throw new Error(`[pack] path too long: ${e.key}`);
    const rec = Buffer.alloc(2 + key.length + 2 + 8 + 4 + 1);
    let o = rec.writeUInt16LE(key.length, 0);
    key.copy(rec, o);
    o += key.length;
    o = rec.writeUInt16LE(e.shard, o);
    o = rec.writeBigUInt64LE(BigInt(e.offset), o);
    o = rec.writeUInt32LE(e.length, o);
    rec.writeUInt8(e.mime, o);
    parts.push(rec);
  }
  return Buffer.concat(parts);
}

/** Decode an XLPK v1 index (tests and the self-check). */
export function decodeIndex(buf) {
  if (buf.toString('ascii', 0, 4) !== MAGIC) throw new Error('bad magic');
  const version = buf.readUInt32LE(4);
  const shardCount = buf.readUInt32LE(8);
  const count = buf.readUInt32LE(12);
  let o = 16;
  const entries = [];
  for (let i = 0; i < count; i += 1) {
    const len = buf.readUInt16LE(o);
    o += 2;
    const key = buf.toString('utf8', o, o + len);
    o += len;
    const shard = buf.readUInt16LE(o);
    const offset = Number(buf.readBigUInt64LE(o + 2));
    const length = buf.readUInt32LE(o + 10);
    const mime = buf.readUInt8(o + 14);
    o += 15;
    entries.push({ key, shard, offset, length, mime });
  }
  return { version, shardCount, entries };
}

const SKIP_WEB_ROOT = new Set(['_headers', 'service-worker.js']);

export function packWebTree({
  tree,
  out,
  allowLocal = process.env.XLQY_ALLOW_LOCAL_WS === '1',
}) {
  const treeDir = path.resolve(tree);
  const outDir = path.resolve(out);
  if (!existsSync(treeDir)) throw new Error(`[pack] tree missing: ${treeDir}`);
  if (!existsSync(path.join(treeDir, 'index.html'))) {
    throw new Error(`[pack] tree has no index.html: ${treeDir}`);
  }
  if (!existsSync(path.join(treeDir, 'assets', 'content-index.bin'))) {
    throw new Error(`[pack] tree has no assets/content-index.bin: ${treeDir}`);
  }

  const allFiles = walk(treeDir);
  const packed = [];
  const web = [];
  const problems = [];

  for (const rel of allFiles) {
    if (SKIP_WEB_ROOT.has(rel)) continue;
    if (isJsonPath(rel)) {
      problems.push(`${rel}: JSON/manifest/sourcemap file`);
      continue;
    }
    if (rel.startsWith('assets/')) {
      packed.push({ key: rel, file: path.join(treeDir, rel) });
    } else {
      if (/\.(m?js|html|css)$/i.test(rel)) {
        const text = readFileSync(path.join(treeDir, rel), 'utf8');
        for (const url of offOriginUrls(text, allowLocal)) {
          problems.push(`${rel}: off-origin URL ${url}`);
        }
      }
      web.push(rel);
    }
  }
  if (problems.length) {
    throw new Error(`[pack] unified web tree refused:\n  ${problems.join('\n  ')}`);
  }
  if (!web.some((rel) => rel.endsWith('.wasm'))) {
    throw new Error('[pack] web tree contains no .wasm module or part');
  }
  if (packed.length === 0) {
    throw new Error('[pack] web tree contains no assets/** entries');
  }

  rmSync(outDir, { recursive: true, force: true });
  mkdirSync(path.join(outDir, 'web'), { recursive: true });
  let webBytes = 0;
  for (const rel of web) {
    const target = path.join(outDir, 'web', rel);
    mkdirSync(path.dirname(target), { recursive: true });
    copyFileSync(path.join(treeDir, rel), target);
    webBytes += statSync(target).size;
  }

  const entries = [];
  let shard = 0;
  let offset = 0;
  let fd = openSync(path.join(outDir, `xlqy-assets-${shard}.pack`), 'w');
  const digest = createHash('sha256');
  for (const p of packed) {
    const bytes = readFileSync(p.file);
    if (offset > 0 && offset + bytes.length > MAX_SHARD_BYTES) {
      closeSync(fd);
      shard += 1;
      offset = 0;
      fd = openSync(path.join(outDir, `xlqy-assets-${shard}.pack`), 'w');
    }
    writeSync(fd, bytes);
    digest.update(p.key).update(bytes);
    entries.push({ key: p.key, shard, offset, length: bytes.length, mime: mimeOf(p.key) });
    offset += bytes.length;
  }
  closeSync(fd);
  const shardCount = shard + 1;
  const index = encodeIndex(entries, shardCount);
  writeFileSync(path.join(outDir, 'xlqy-assets.idx'), index);

  // Non-JSON key=value metadata the app reads at startup (release, server URL).
  const indexHtmlText = readFileSync(path.join(treeDir, 'index.html'), 'utf8');
  const metaOf = (name) => {
    const m = new RegExp(`<meta\\s+name="${name}"\\s+content="([^"]*)"`).exec(indexHtmlText);
    return m ? m[1].trim() : '';
  };
  const releaseTag = metaOf('xlqy-sentry-release') || metaOf('xlqy-release') || 'xlqy@0.8.26';
  const wsUrl = metaOf('xlqy-ws-url');
  const updateCfg = [
    `release=${releaseTag}`,
    `ws_url=${wsUrl}`,
  ].join('\n') + '\n';
  writeFileSync(path.join(outDir, 'xlqy-update.cfg'), updateCfg, 'utf8');

  // Self-check: decode index and verify a middle entry's shard slice matches disk.
  const back = decodeIndex(readFileSync(path.join(outDir, 'xlqy-assets.idx')));
  if (back.entries.length !== packed.length) throw new Error('[pack] index round trip failed');
  const mid = Math.floor(back.entries.length / 2);
  const sample = back.entries[mid];
  const sampleShardFd = openSync(path.join(outDir, `xlqy-assets-${sample.shard}.pack`), 'r');
  const sampleBuf = Buffer.alloc(sample.length);
  closeSync(sampleShardFd);
  const shardBytes = readFileSync(path.join(outDir, `xlqy-assets-${sample.shard}.pack`));
  shardBytes.copy(sampleBuf, 0, sample.offset, sample.offset + sample.length);
  if (!sampleBuf.equals(readFileSync(packed[mid].file))) {
    throw new Error('[pack] shard read-back failed');
  }

  const packBytes = entries.reduce((a, e) => a + e.length, 0);
  return {
    webFiles: web.length,
    webBytes,
    packedFiles: entries.length,
    shardCount,
    packBytes,
    digest: digest.digest('hex').slice(0, 16),
  };
}

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i >= 0 ? process.argv[i + 1] : fallback;
}

/** APK shell build: Boot.gd, the Godot engine and the assets. A logic bundle
 * names the oldest shell it runs on (docs/mobile-redesign.md §13).
 * 2 = game 3.0: its logic needs the 3.0 assets, so the 2.0 apps (shell 1)
 * must never take it. */
export const ANDROID_SHELL = 2;

export function packNativeAssets({
  assetsRoot,
  out,
  releaseTag = 'xlqy@0.8.26',
  wsUrl = '',
  repack = false,
  shell = ANDROID_SHELL,
  logicSeq = 0,
}) {
  const outDir = path.resolve(out);
  mkdirSync(outDir, { recursive: true });
  rmSync(path.join(outDir, 'web'), { recursive: true, force: true });

  const idxPath = path.join(outDir, 'xlqy-assets.idx');
  let reused = false;
  if (!repack && existsSync(idxPath)) {
    try {
      const parsed = decodeIndex(readFileSync(idxPath));
      let allPresent = parsed.shardCount > 0 && parsed.entries.length > 0;
      for (let s = 0; s < parsed.shardCount; s += 1) {
        if (!existsSync(path.join(outDir, `xlqy-assets-${s}.pack`))) {
          allPresent = false;
          break;
        }
      }
      if (allPresent) reused = true;
    } catch {
      reused = false;
    }
  }

  let packedFiles = 0;
  let shardCount = 0;
  let packBytes = 0;

  if (reused) {
    const parsed = decodeIndex(readFileSync(idxPath));
    packedFiles = parsed.entries.length;
    shardCount = parsed.shardCount;
    packBytes = parsed.entries.reduce((a, e) => a + e.length, 0);
  } else {
    const srcAssets = path.resolve(assetsRoot);
    if (!existsSync(path.join(srcAssets, 'content-index.bin'))) {
      throw new Error(`[pack-native] missing content-index.bin in ${srcAssets}`);
    }
    for (const f of readdirSync(outDir)) {
      if (f.startsWith('xlqy-assets-') && f.endsWith('.pack')) {
        rmSync(path.join(outDir, f), { force: true });
      }
    }
    const rels = walk(srcAssets);
    const entries = [];
    let shard = 0;
    let offset = 0;
    let fd = openSync(path.join(outDir, `xlqy-assets-${shard}.pack`), 'w');
    for (const rel of rels) {
      if (isJsonPath(rel)) continue;
      const key = `assets/${rel}`;
      const bytes = readFileSync(path.join(srcAssets, rel));
      if (offset > 0 && offset + bytes.length > MAX_SHARD_BYTES) {
        closeSync(fd);
        shard += 1;
        offset = 0;
        fd = openSync(path.join(outDir, `xlqy-assets-${shard}.pack`), 'w');
      }
      writeSync(fd, bytes);
      entries.push({ key, shard, offset, length: bytes.length, mime: mimeOf(key) });
      offset += bytes.length;
    }
    closeSync(fd);
    shardCount = shard + 1;
    packedFiles = entries.length;
    packBytes = entries.reduce((a, e) => a + e.length, 0);
    writeFileSync(idxPath, encodeIndex(entries, shardCount));
  }

  const updateCfg = [
    `release=${releaseTag}`,
    `ws_url=${wsUrl}`,
    `shell=${shell}`,
    `logic_seq=${logicSeq}`,
  ].join('\n') + '\n';
  writeFileSync(path.join(outDir, 'xlqy-update.cfg'), updateCfg, 'utf8');

  return { reused, packedFiles, shardCount, packBytes };
}

function main() {
  const out = arg('out', 'android/app/src/main/assets');
  if (process.argv.includes('--godot-native')) {
    const tree = arg('tree', 'dist-web');
    const assetsRoot = arg('assets', path.join(tree, 'assets'));
    const releaseTag = arg('release', 'xlqy@0.8.26');
    const wsUrl = arg('ws-url', '');
    const repack = process.argv.includes('--repack');
    const logicSeq = Number(arg('logic-seq', '0'));
    const res = packNativeAssets({ assetsRoot, out, releaseTag, wsUrl, repack, logicSeq });
    const mb = (n) => `${(n / 1048576).toFixed(1)} MiB`;
    console.log(
      `[pack-native] ${res.reused ? 'reused' : 'packed'} ${res.packedFiles} entries in ${res.shardCount} shard(s), ${mb(res.packBytes)} (0 WASM/JS files)`,
    );
    return;
  }
  const tree = arg('tree', arg('dist', 'dist-web'));
  const summary = packWebTree({ tree, out });
  const mb = (n) => `${(n / 1048576).toFixed(1)} MiB`;
  console.log(`[pack] web bundle: ${summary.webFiles} files, ${mb(summary.webBytes)}`);
  console.log(
    `[pack] ${summary.packedFiles} packed entries in ${summary.shardCount} shard(s), ${mb(summary.packBytes)}; digest ${summary.digest}`,
  );
}

if (import.meta.url === `file://${process.argv[1]}`) main();
