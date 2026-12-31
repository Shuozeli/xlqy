// Preload of the game window: the page's only bridge to the shell.
//
// Exposes `window.xlqyDesktop` through contextBridge (contextIsolation and
// the sandbox stay on; no Node API reaches the page):
//
//   readContent(path)        -> Promise<Uint8Array | null>
//   readContentBatch(paths)  -> Promise<(Uint8Array | null)[] | null>
//   readBlockFrame(path, column, row)
//                            -> Promise<Uint8Array | null>: one unpacked
//                               frame of a block picture (block_frames.js)
//   readStats()              -> { reads, bytes, misses, samples: [[start, ms, bytes]] }
//   onWindowHidden(callback) -> callback(hidden) now and on every change: the
//                               window is minimised or hidden (window_hidden.js)
//
// `path` is relative to the local content's assets/ directory; the main
// process checks it (content_bridge.js) and answers null for anything it
// refuses or cannot find. In remote-asset mode the main process registers no
// handler: the calls reject and the page keeps fetching through the shell's
// /assets/ route. `readStats` is a bounded timing record of the reads (for
// the startup measurements in docs/design/local-first-precompute.md).
//
// Sandboxed preloads can require only `electron` and a few built-ins, so
// this file is self-contained; `makeBridge` is exported for `node --test`.
"use strict";

const READ_CHANNEL = "xlqy:read-content";
const BATCH_CHANNEL = "xlqy:read-content-batch";
const BLOCK_FRAME_CHANNEL = "xlqy:read-block-frame";
const HIDDEN_CHANNEL = "xlqy:window-hidden";
const DIAG_UPLOAD_CHANNEL = "xlqy:upload-diag-log";
const MAX_SAMPLES = 8192;

/**
 * The page API over `invoke(channel, ...args)` (ipcRenderer.invoke) and
 * `listen(channel, (value) => ...)` (ipcRenderer.on, without its event).
 */
function makeBridge(invoke, now = () => performance.now(), listen = () => {}) {
  const stats = { reads: 0, bytes: 0, misses: 0, samples: [] };
  function record(started, value) {
    const ms = now() - started;
    const list = Array.isArray(value) ? value : [value];
    for (const bytes of list) {
      stats.reads += 1;
      if (bytes) stats.bytes += bytes.byteLength;
      else stats.misses += 1;
      if (stats.samples.length < MAX_SAMPLES) stats.samples.push([started, ms, bytes ? bytes.byteLength : 0]);
    }
  }
  return Object.freeze({
    apiVersion: 1,
    readContent(path) {
      if (typeof path !== "string") return Promise.resolve(null);
      const started = now();
      return invoke(READ_CHANNEL, path).then((bytes) => {
        record(started, bytes);
        return bytes || null;
      });
    },
    readContentBatch(paths) {
      if (!Array.isArray(paths) || !paths.every((p) => typeof p === "string")) return Promise.resolve(null);
      const started = now();
      return invoke(BATCH_CHANNEL, paths.slice()).then((list) => {
        if (!Array.isArray(list)) return null;
        record(started, list);
        return list.map((bytes) => bytes || null);
      });
    },
    readBlockFrame(path, column, row) {
      if (typeof path !== "string") return Promise.resolve(null);
      const started = now();
      return invoke(BLOCK_FRAME_CHANNEL, path, column, row).then((bytes) => {
        record(started, bytes);
        return bytes || null;
      });
    },
    onWindowHidden(callback) {
      // A change that arrives before the answer is newer than the answer.
      let changed = false;
      listen(HIDDEN_CHANNEL, (hidden) => {
        changed = true;
        callback(hidden === true);
      });
      invoke(HIDDEN_CHANNEL).then(
        (hidden) => {
          if (!changed) callback(hidden === true);
        },
        () => {},
      );
    },
    readStats() {
      return { reads: stats.reads, bytes: stats.bytes, misses: stats.misses, samples: stats.samples.slice() };
    },
    uploadDiagnosticLog(req) {
      if (!req || typeof req !== "object") return Promise.resolve({ uploaded: false, reason: "invalid_request" });
      return invoke(DIAG_UPLOAD_CHANNEL, req);
    },
  });
}

let electron = null;
// Under plain Node (tests) `require("electron")` is the npm package, which
// may try to download a binary: only load it inside Electron.
if (typeof process === "object" && process.versions && process.versions.electron) {
  electron = require("electron");
}
if (electron && electron.contextBridge && electron.ipcRenderer) {
  const { contextBridge, ipcRenderer } = electron;
  contextBridge.exposeInMainWorld(
    "xlqyDesktop",
    makeBridge(
      (channel, ...args) => ipcRenderer.invoke(channel, ...args),
      undefined,
      (channel, callback) => ipcRenderer.on(channel, (_event, value) => callback(value)),
    ),
  );
}

if (typeof module === "object" && module && module.exports) {
  module.exports = { BATCH_CHANNEL, BLOCK_FRAME_CHANNEL, DIAG_UPLOAD_CHANNEL, HIDDEN_CHANNEL, MAX_SAMPLES, READ_CHANNEL, makeBridge };
}
