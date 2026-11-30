// Remote (on-demand) assets for the desktop shell.
//
// By default the window's /assets/ route answers from the local content
// directory (the bundled ~1 GB package). With `--asset-origin=<url>` or
// env XLQY_ASSET_ORIGIN the shell instead fetches each requested file from
// that static origin (the same JSON-free web export the browser build uses,
// `tools/web_assets/export_web_assets.py`) only when the game asks for it,
// and keeps it in a disk cache under the user data directory:
//
//   <cache>/<directory digest>/<relative path>
//
// The digest comes from the origin's typed content index
// (`assets/content-index.bin`, format v1, see
// client/src/platform/package_assets/content_index). A directory whose
// digest changed in a new release is deleted at startup; the rest of the
// cache stays valid. Without a valid index the shell streams without a disk
// cache. JSON is never requested or served.
//
// Several game windows (多开, instance.js) share one cache directory. That is
// safe because nothing in it is shared mutable state: a file is written to a
// per-process temp name (`.<pid>.tmp`) and renamed into place (atomic; a
// reader sees the old file or the whole new one, and libuv opens files with
// FILE_SHARE_DELETE on Windows so a rename over a file being read succeeds),
// content is keyed by its directory digest or content hash so two writers
// write identical bytes, there is no index file to rewrite, and the start-up
// cleanup and LRU prune tolerate files another window removes meanwhile.
//
// Pure Node (no Electron) so it can be unit tested with `node --test`.
"use strict";

const fs = require("node:fs");
const fsp = require("node:fs/promises");
const path = require("node:path");
const { safeFile } = require("./content");

const ORIGIN_FLAG = "--asset-origin";
const ORIGIN_ENV = "XLQY_ASSET_ORIGIN";
// The fixed name, not the page-named `content-index-<hash>.bin` the web page
// reads (tools/web_assets/web_deploy_tree.py): Node fetch has no HTTP cache,
// so the zone's Browser Cache TTL on this URL cannot serve a stale index here.
const INDEX_FILE = "content-index.bin";
const MAGIC = "XLQYWIX1";
const HEADER_BYTES = 52;
const DEFAULT_CACHE_BYTES = 2 * 1024 * 1024 * 1024;
const RETRY_DELAYS_MS = [250, 1000, 3000];
// v2 shards and packs (`index/<blake2b-128>.xwis`, `packs/<...>.xpk`).
const CONTENT_ADDRESSED = /^(index\/[0-9a-f]{32}\.xwis|packs\/[0-9a-f]{32}\.xpk)$/;
const CONTENT_DIR = "_content";

class AssetOriginError extends Error {}

/** `{ kind: "local" }` or `{ kind: "remote", origin }`; throws on a bad URL. */
function assetSource(argv = process.argv, env = process.env) {
  const flag = argv.find((arg) => arg.startsWith(`${ORIGIN_FLAG}=`));
  const value = flag ? flag.slice(ORIGIN_FLAG.length + 1) : env[ORIGIN_ENV];
  if (!value) return { kind: "local" };
  let parsed;
  try {
    parsed = new URL(value);
  } catch {
    throw new AssetOriginError(`资源地址无效：${value}`);
  }
  if (!["http:", "https:"].includes(parsed.protocol) || parsed.search || parsed.hash) {
    throw new AssetOriginError(`资源地址必须是 http(s)://<host>[/路径]：${value}`);
  }
  return { kind: "remote", origin: parsed.href.replace(/\/+$/, "") };
}

function fnv1a64(bytes) {
  let hash = 0xcbf29ce484222325n;
  for (const byte of bytes) {
    hash ^= BigInt(byte);
    hash = (hash * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return hash;
}

/** Directory path -> 16-hex digest prefix, or throws on a malformed index. */
function decodeIndex(buffer) {
  const bytes = Buffer.from(buffer);
  if (bytes.length < HEADER_BYTES || bytes.subarray(0, 8).toString("latin1") !== MAGIC) {
    throw new Error("content index: bad magic");
  }
  const version = bytes.readUInt32LE(8);
  if (version !== 1 && version !== 2) throw new Error("content index: unsupported version");
  // v2 (packed origin) appends shard digest [16] + shard bytes u32.
  const fixed = version === 2 ? 48 : 28;
  const count = bytes.readUInt32LE(12);
  if (fnv1a64(bytes.subarray(HEADER_BYTES)) !== bytes.readBigUInt64LE(44)) {
    throw new Error("content index: checksum");
  }
  const directories = new Map();
  let at = HEADER_BYTES;
  let previous = null;
  for (let index = 0; index < count; index += 1) {
    if (at + 2 > bytes.length) throw new Error("content index: truncated");
    const length = bytes.readUInt16LE(at);
    const raw = bytes.subarray(at + 2, at + 2 + length);
    at += 2 + length;
    if (at + fixed > bytes.length) throw new Error("content index: truncated");
    if (previous && Buffer.compare(previous, raw) >= 0) throw new Error("content index: unsorted");
    previous = raw;
    const name = raw.toString("utf8");
    if (!name || name.split("/").some((part) => part === "" || part === "." || part === "..")) {
      throw new Error("content index: unsafe path");
    }
    directories.set(name, bytes.subarray(at + 12, at + 20).toString("hex"));
    at += fixed;
  }
  if (at !== bytes.length) throw new Error("content index: trailing bytes");
  return directories;
}

function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

class RemoteAssets {
  /**
   * @param {object} options
   * @param {string} options.origin  static origin serving /assets/
   * @param {string} options.cacheDir  disk cache root
   * @param {Function} [options.fetch]  fetch(url) -> Response
   * @param {number} [options.maxBytes]
   * @param {Function} [options.log]
   */
  constructor({ origin, cacheDir, fetch = globalThis.fetch, maxBytes = DEFAULT_CACHE_BYTES, log = () => {} }) {
    this.origin = origin;
    this.cacheDir = cacheDir;
    this.fetch = fetch;
    this.maxBytes = maxBytes;
    this.log = log;
    this.directories = null;
    this.inflight = new Map();
    this.stats = { requests: 0, diskHits: 0, fetches: 0, fetchedBytes: 0, retries: 0, failures: 0 };
  }

  url(relative) {
    return `${this.origin}/assets/${relative}`;
  }

  /** Load the content index and drop stale cache directories. */
  async start() {
    try {
      const response = await this.fetchWithRetry(this.url(INDEX_FILE));
      this.directories = decodeIndex(response.body);
    } catch (error) {
      this.log(`[assets] no content index (${error.message}): disk cache off`);
      this.directories = null;
      return;
    }
    fs.mkdirSync(this.cacheDir, { recursive: true, mode: 0o700 });
    const current = new Set(this.directories.values());
    current.add(CONTENT_DIR); // LRU-pruned like everything else
    for (const entry of await fsp.readdir(this.cacheDir, { withFileTypes: true })) {
      if (entry.isDirectory() && !current.has(entry.name)) {
        // Another game window may be pruning or reading it (Windows EBUSY).
        await fsp.rm(path.join(this.cacheDir, entry.name), { recursive: true, force: true }).catch((error) => {
          this.log(`[assets] stale cache dir kept: ${error.message}`);
        });
      }
    }
    await this.prune();
  }

  /** Delete the least recently used cached files above the byte budget. */
  async prune() {
    const files = [];
    // Several game windows share this cache: files and directories may
    // vanish (another window's prune) or be renamed into place meanwhile.
    const walk = async (dir) => {
      let entries;
      try {
        entries = await fsp.readdir(dir, { withFileTypes: true });
      } catch {
        return;
      }
      for (const entry of entries) {
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) await walk(full);
        else if (entry.isFile()) {
          let stat;
          try {
            stat = await fsp.stat(full);
          } catch {
            continue;
          }
          files.push({ full, size: stat.size, used: stat.atimeMs > stat.mtimeMs ? stat.atimeMs : stat.mtimeMs });
        }
      }
    };
    await walk(this.cacheDir);
    let total = files.reduce((sum, file) => sum + file.size, 0);
    files.sort((a, b) => a.used - b.used);
    for (const file of files) {
      if (total <= this.maxBytes) break;
      await fsp.rm(file.full, { force: true }).catch(() => {});
      total -= file.size;
    }
  }

  async fetchWithRetry(url) {
    for (let attempt = 0; ; attempt += 1) {
      this.stats.fetches += 1;
      let status = 0;
      try {
        const response = await this.fetch(url);
        status = response.status;
        if (response.ok) {
          const body = Buffer.from(await response.arrayBuffer());
          this.stats.fetchedBytes += body.length;
          return { status: 200, body };
        }
      } catch {
        status = 0;
      }
      const transient = status === 0 || status === 408 || status === 429 || status >= 500;
      if (!transient || attempt >= RETRY_DELAYS_MS.length) {
        const error = new Error(`HTTP ${status || "network error"}`);
        error.status = status === 404 || status === 410 ? 404 : 502;
        throw error;
      }
      this.stats.retries += 1;
      await delay(RETRY_DELAYS_MS[attempt]);
    }
  }

  /** The cache file for `relative`, or null when it must not be cached. */
  cachePath(relative) {
    if (!this.directories) return null;
    const decoded = decodeURIComponent(relative);
    // Packed origin: shards and packs are named by their content digest,
    // so they are valid for as long as anything references them.
    if (CONTENT_ADDRESSED.test(decoded)) {
      return safeFile(path.join(this.cacheDir, CONTENT_DIR), decoded.replace("/", "-"));
    }
    const digest = this.directories.get(path.posix.dirname(decoded));
    if (!digest) return null;
    return safeFile(path.join(this.cacheDir, digest), relative);
  }

  /**
   * `{ status, body }` for the URL path below /assets/ (still
   * percent-encoded). 404 for unsafe paths and JSON.
   */
  async get(relative) {
    this.stats.requests += 1;
    // Same refusals as the local route: traversal, absolute paths, JSON.
    if (!safeFile(this.cacheDir, relative)) return { status: 404, body: null };
    const pending = this.inflight.get(relative);
    if (pending) return pending;
    const work = this.load(relative).finally(() => this.inflight.delete(relative));
    this.inflight.set(relative, work);
    return work;
  }

  async load(relative) {
    const cached = this.cachePath(relative);
    if (cached) {
      try {
        const body = await fsp.readFile(cached);
        this.stats.diskHits += 1;
        const now = new Date();
        fsp.utimes(cached, now, now).catch(() => {});
        return { status: 200, body };
      } catch {
        // Not cached yet.
      }
    }
    let fetched;
    try {
      fetched = await this.fetchWithRetry(this.url(relative));
    } catch (error) {
      this.stats.failures += 1;
      return { status: error.status || 502, body: null };
    }
    if (cached) {
      const temp = `${cached}.${process.pid}.tmp`;
      try {
        await fsp.mkdir(path.dirname(cached), { recursive: true });
        await fsp.writeFile(temp, fetched.body);
        await fsp.rename(temp, cached);
      } catch (error) {
        this.log(`[assets] cache write failed: ${error.message}`);
        fsp.rm(temp, { force: true }).catch(() => {});
      }
    }
    return fetched;
  }
}

module.exports = { AssetOriginError, RemoteAssets, assetSource, decodeIndex, fnv1a64, ORIGIN_ENV, ORIGIN_FLAG };
