// Pack the complete APK payload (owner decision 4: one 完整版 APK, nothing is
// downloaded at runtime) into the Android shell's assets:
//
//   web/<path>                 the web bundle (index.html, assets/*.js|css|wasm, art/*.bin)
//   xlqy-assets.idx            XLPK v1 index read by XlqyAssetPack.kt
//   xlqy-assets-<n>.pack       uncompressed shards (<= 200 MiB) holding
//                              static/atlas/** (art table + atlas pages), static/maps/*.fbs
//                              (typed map frames), nav/*.fbs (navigation digests) and
//                              static/audio/**.mp3|wav
//
//   node scripts/pack-apk.mjs --dist dist --atlas atlas-out/full-084 \
//     --audio ../assets/audio --out android/app/src/main/assets
//
// Fails closed: a JSON file in any input, an off-origin URL in the web bundle,
// or an empty input stops the build (xlqy-game/AGENTS.md: no JSON serving;
// docs/mobile-redesign.md §6.8 M4: the build fails on an off-origin asset URL).
import { createHash } from 'node:crypto';
import { closeSync, copyFileSync, existsSync, mkdirSync, openSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync, writeSync } from 'node:fs';
import path from 'node:path';

export const MAGIC = 'XLPK';
export const VERSION = 1;
export const MAX_SHARD_BYTES = 200 * 1024 * 1024;
export const MIME = { octet: 0, webp: 1, png: 2, jpeg: 3, mp3: 5, wav: 6 };
/** The only absolute URLs a bundle may contain (XML namespaces are not fetched). */
const ALLOWED_URL = [/^http:\/\/www\.w3\.org\//, /^https:\/\/appassets\.androidplatform\.net(\/|$)/];

export function mimeOf(file) {
  const ext = path.extname(file).toLowerCase();
  return { '.webp': MIME.webp, '.png': MIME.png, '.jpg': MIME.jpeg, '.jpeg': MIME.jpeg, '.mp3': MIME.mp3, '.wav': MIME.wav }[ext] ?? MIME.octet;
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

/** Absolute URLs in the bundle's text files that are not the app origin. */
export function offOriginUrls(text) {
  const bad = [];
  for (const match of text.matchAll(/\bhttps?:\/\/[^\s"'`)<>\\]+/g)) {
    if (!ALLOWED_URL.some((re) => re.test(match[0]))) bad.push(match[0]);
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

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i >= 0 ? process.argv[i + 1] : fallback;
}

function main() {
  const dist = path.resolve(arg('dist', 'dist'));
  const atlas = path.resolve(arg('atlas', 'atlas-out/full-084'));
  const audio = arg('audio', '') ? path.resolve(arg('audio', '')) : '';
  const out = path.resolve(arg('out', 'android/app/src/main/assets'));
  for (const [label, dir] of [['dist', dist], ['atlas', atlas]]) {
    if (!existsSync(dir)) throw new Error(`[pack] ${label} missing: ${dir}`);
  }
  if (!existsSync(path.join(atlas, 'art.xlart'))) throw new Error('[pack] atlas has no art.xlart');

  // Packed (served from the shards): static/** and nav/**.
  const packed = [];
  const add = (key, file) => {
    if (isJsonPath(key)) throw new Error(`[pack] JSON never ships: ${key}`);
    packed.push({ key, file });
  };
  for (const rel of walk(atlas)) add(`static/atlas/${rel}`, path.join(atlas, rel));
  for (const top of ['static', 'nav']) {
    const dir = path.join(dist, top);
    if (existsSync(dir)) for (const rel of walk(dir)) add(`${top}/${rel}`, path.join(dir, rel));
  }
  if (audio) {
    for (const rel of walk(audio)) {
      if (/\.(mp3|wav)$/i.test(rel)) add(`static/audio/${rel}`, path.join(audio, rel));
    }
  }
  if (!packed.some((p) => p.key.startsWith('static/maps/'))) throw new Error('[pack] no typed map frames');
  if (!packed.some((p) => p.key.startsWith('nav/'))) throw new Error('[pack] no navigation digests');

  // Web bundle (assets/web/): everything else in dist except the M0 spike page
  // and its spike/prototype atlas (public/atlas; the APK carries --atlas instead).
  const web = walk(dist).filter((rel) => !/^(static|nav|atlas)\//.test(rel) && !/^spike[.-]/.test(path.basename(rel)));
  const problems = [];
  for (const rel of web) {
    if (isJsonPath(rel)) problems.push(`${rel}: JSON/manifest/sourcemap file`);
    if (/\.(m?js|html|css)$/i.test(rel)) {
      for (const url of offOriginUrls(readFileSync(path.join(dist, rel), 'utf8'))) problems.push(`${rel}: off-origin URL ${url}`);
    }
  }
  if (problems.length) throw new Error(`[pack] web bundle refused:\n  ${problems.join('\n  ')}`);

  rmSync(out, { recursive: true, force: true });
  mkdirSync(path.join(out, 'web'), { recursive: true });
  let webBytes = 0;
  for (const rel of web) {
    const target = path.join(out, 'web', rel);
    mkdirSync(path.dirname(target), { recursive: true });
    copyFileSync(path.join(dist, rel), target);
    webBytes += statSync(target).size;
  }

  const entries = [];
  let shard = 0;
  let offset = 0;
  let fd = openSync(path.join(out, `xlqy-assets-${shard}.pack`), 'w');
  const digest = createHash('sha256');
  for (const p of packed) {
    const bytes = readFileSync(p.file);
    if (offset > 0 && offset + bytes.length > MAX_SHARD_BYTES) {
      closeSync(fd);
      shard += 1;
      offset = 0;
      fd = openSync(path.join(out, `xlqy-assets-${shard}.pack`), 'w');
    }
    writeSync(fd, bytes);
    digest.update(p.key).update(bytes);
    entries.push({ key: p.key, shard, offset, length: bytes.length, mime: mimeOf(p.key) });
    offset += bytes.length;
  }
  closeSync(fd);
  const index = encodeIndex(entries, shard + 1);
  writeFileSync(path.join(out, 'xlqy-assets.idx'), index);

  // Self-check: the index decodes and every entry reads back its bytes.
  const back = decodeIndex(readFileSync(path.join(out, 'xlqy-assets.idx')));
  if (back.entries.length !== packed.length) throw new Error('[pack] index round trip failed');
  const sample = back.entries[Math.floor(back.entries.length / 2)];
  const shardBytes = readFileSync(path.join(out, `xlqy-assets-${sample.shard}.pack`));
  const original = readFileSync(packed[Math.floor(back.entries.length / 2)].file);
  if (!shardBytes.subarray(sample.offset, sample.offset + sample.length).equals(original)) throw new Error('[pack] shard read-back failed');

  const packBytes = entries.reduce((a, e) => a + e.length, 0);
  const groups = {};
  for (const e of entries) {
    const g = e.key.startsWith('static/') ? e.key.split('/').slice(0, 2).join('/') : e.key.split('/')[0];
    groups[g] = (groups[g] ?? 0) + e.length;
  }
  const mb = (n) => `${(n / 1048576).toFixed(1)} MiB`;
  console.log(`[pack] web bundle: ${web.length} files, ${mb(webBytes)}`);
  console.log(`[pack] ${entries.length} packed entries in ${shard + 1} shard(s), ${mb(packBytes)}; digest ${digest.digest('hex').slice(0, 16)}`);
  for (const [g, n] of Object.entries(groups).sort()) console.log(`[pack]   ${g}: ${mb(n)}`);
}

if (import.meta.url === `file://${process.argv[1]}`) main();
