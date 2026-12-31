// Main-process side of the page's direct content reads (preload.js).
//
// The page reads its package files (maps, catalogue, XSF packs, UI images,
// install-time packs) through `window.xlqyDesktop.readContent(path)` instead
// of `fetch` through the `protocol.handle` origin: one IPC round trip and a
// `readFile`, without Chromium's URL loader, response headers and the
// renderer's network stack (docs/design/local-first-precompute.md, item 4).
//
// Only the local content's `assets/` directory is readable, with the same
// rules as the /assets/ route (content.js `servedFile`):
//
// - `relative` is a plain `/`-separated path (no percent-decoding), at most
//   MAX_PATH_CHARS long, with no empty, `.` or `..` segment, no leading `/`,
//   no backslash, colon, NUL or control character;
// - the file's real path (after symlinks) stays inside the real root and is
//   a regular file of at most MAX_FILE_BYTES;
// - JSON is never returned.
//
// `readBlockFrame(path, column, row)` answers one frame of a block picture,
// unpacked (block_frames.js), under the same rules.
//
// A refused or missing file answers `null`, never an error with a path in
// it. Requests from any frame other than the game page are refused.
//
// Pure Node (no Electron) so it can be unit tested with `node --test`.
"use strict";

const fsp = require("node:fs/promises");
const path = require("node:path");
const { BlockFrames } = require("./block_frames");

const READ_CHANNEL = "xlqy:read-content";
const BATCH_CHANNEL = "xlqy:read-content-batch";
const BLOCK_FRAME_CHANNEL = "xlqy:read-block-frame";
const MAX_PATH_CHARS = 512;
/** The client's own per-file limit (package_assets MAX_ASSET_BYTES). */
const MAX_FILE_BYTES = 64 * 1024 * 1024;
const MAX_BATCH_FILES = 256;

/** Whether `relative` is a path this reader may resolve (see the header). */
function validRelative(relative) {
  if (typeof relative !== "string" || relative.length === 0 || relative.length > MAX_PATH_CHARS) return false;
  // Control characters (NUL included), Windows separators, drives and streams.
  if (/[\u0000-\u001f\u007f\\:]/.test(relative)) return false;
  if (relative.startsWith("/")) return false;
  const segments = relative.split("/");
  if (segments.some((segment) => segment === "" || segment === "." || segment === "..")) return false;
  // Windows ignores trailing dots and spaces: `x.json.` is `x.json`.
  const name = segments[segments.length - 1].replace(/[. ]+$/, "").toLowerCase();
  return !name.endsWith(".json");
}

class ContentReader {
  /**
   * @param {string} root  the content's assets directory
   * @param {object} [options]
   * @param {object} [options.fs]  fs/promises (tests)
   */
  constructor(root, { fs = fsp } = {}) {
    this.root = path.resolve(root);
    this.fs = fs;
    this.realRoot = null;
    this.blockFrames = new BlockFrames((relative) => this.open(relative));
  }

  async canonicalRoot() {
    if (!this.realRoot) this.realRoot = await this.fs.realpath(this.root);
    return this.realRoot;
  }

  /** `relative` under the root, open for reading; null when refused or missing. */
  async open(relative) {
    if (!validRelative(relative)) return null;
    const candidate = path.resolve(this.root, relative);
    if (!candidate.startsWith(this.root + path.sep)) return null;
    try {
      const [realRoot, realFile] = await Promise.all([this.canonicalRoot(), this.fs.realpath(candidate)]);
      if (!realFile.startsWith(realRoot + path.sep)) return null;
      if (realFile.replace(/[. ]+$/, "").toLowerCase().endsWith(".json")) return null;
      return await this.fs.open(realFile, "r");
    } catch {
      return null;
    }
  }

  /** The bytes of `relative` under the root, or null. */
  async read(relative) {
    const handle = await this.open(relative);
    if (!handle) return null;
    try {
      const stat = await handle.stat();
      if (!stat.isFile() || stat.size > MAX_FILE_BYTES) return null;
      return await handle.readFile();
    } catch {
      return null;
    } finally {
      await handle.close().catch(() => {});
    }
  }

  /** `read` of each path (at most MAX_BATCH_FILES), in order; null if not a list. */
  async readBatch(list) {
    if (!Array.isArray(list) || list.length > MAX_BATCH_FILES) return null;
    return Promise.all(list.map((relative) => this.read(relative)));
  }
}

/** Whether an IPC event comes from the game page's main frame at `origin`. */
function trustedSender(event, origin) {
  const frame = event && event.senderFrame;
  if (!frame || (event.sender && event.sender.mainFrame && frame !== event.sender.mainFrame)) return false;
  try {
    return new URL(frame.url).origin === origin;
  } catch {
    return false;
  }
}

/**
 * Answer the page's read requests from `reader` (local content only; in
 * remote-asset mode nothing is registered and the page falls back to fetch).
 */
function registerContentReads(ipcMain, reader, { origin, log = null }) {
  ipcMain.handle(READ_CHANNEL, (event, relative) => {
    if (!trustedSender(event, origin)) return null;
    const read = reader.read(relative);
    if (log) read.then((bytes) => log(`[asset] ${bytes ? "200" : "404"} ${String(relative)}`));
    return read;
  });
  ipcMain.handle(BATCH_CHANNEL, (event, list) => {
    if (!trustedSender(event, origin)) return null;
    return reader.readBatch(list);
  });
  ipcMain.handle(BLOCK_FRAME_CHANNEL, (event, relative, column, row) => {
    if (!trustedSender(event, origin)) return null;
    const read = reader.blockFrames.read(relative, column, row);
    if (log) read.then((bytes) => log(`[asset] ${bytes ? "200" : "404"} ${String(relative)} ${column},${row}`));
    return read;
  });
}

module.exports = {
  BATCH_CHANNEL,
  BLOCK_FRAME_CHANNEL,
  ContentReader,
  MAX_BATCH_FILES,
  MAX_FILE_BYTES,
  MAX_PATH_CHARS,
  READ_CHANNEL,
  registerContentReads,
  trustedSender,
  validRelative,
};
