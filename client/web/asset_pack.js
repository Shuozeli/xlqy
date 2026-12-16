// Resource pack of the web client (资源包): the player picks one file, its
// content is stored in this browser, and the game then reads its pictures,
// maps and music from there instead of downloading them piece by piece.
// Default without a pack: everything is loaded on demand, as before.
//
// File format (tools/web_assets/resource_pack.py writes it; little endian):
//   magic "XLQYWRP1" | version u32 = 1 | directory bytes u32 | SHA-256 [32] of the directory
//   directory: label length u16, label (UTF-8) | block count u32 | file count u32
//     | blocks x (bytes u32, SHA-256 [32])
//     | files x (block u32, offset u32, size u32, path length u16, path (UTF-8))
//   then the blocks, one after another.
// Paths are the static origin's, under `assets/` (`packs/<digest>.xpk`,
// `index/<digest>.xwis`, `img/...`).
//
// Trust: the SHA-256 values only find a damaged download. A file is accepted
// by the client itself, which checks every byte it reads against the content
// index of the running release (package_source/packed.rs) and downloads the
// file when it does not match. So an old pack stays useful after an update
// (only what changed is downloaded) and an altered pack cannot change the game.
//
// Storage: IndexedDB `xlqy-asset-pack`. `blocks` holds each block as a Blob
// under its SHA-256 (the browser keeps Blobs on disk), `state` holds the one
// directory in use. A block already stored is not written again, so an
// interrupted import continues where it stopped; the directory is switched
// only when every block is there, and blocks no longer named are then deleted.
(function (root) {
  "use strict";

  const MAGIC = "XLQYWRP1";
  const VERSION = 1;
  const HEADER_BYTES = 48;
  // Limits of a sane file, checked before anything is allocated.
  const MAX_DIRECTORY_BYTES = 16 * 1024 * 1024;
  const MAX_BLOCK_BYTES = 64 * 1024 * 1024;
  const MAX_FILES = 200000;
  const DATABASE = "xlqy-asset-pack";
  const BLOCKS = "blocks";
  const STATE = "state";
  const CURRENT = "current";
  const LOCK = "xlqy-asset-pack-import";
  // A browser can leave the database request unanswered. The game waits this
  // long for the stored pack, then loads from the network.
  const OPEN_WAIT_MS = 5000;

  const TEXT = {
    zh: {
      open: "导入资源包",
      openReady: "资源包已导入",
      title: "资源包",
      intro: "下载好资源包后在这里选择文件，存进这个浏览器。以后进游戏直接读本地的图片、地图和音乐，不用边玩边下载。",
      keep: "不导入也能玩，游戏会照常边玩边加载。清除浏览器数据或用无痕窗口，资源包会丢失。",
      none: "还没有导入资源包",
      ready: (label, size) => `已导入：${label}（${size} MB）`,
      choose: "选择资源包文件",
      replace: "换一个资源包",
      remove: "删除资源包",
      confirmRemove: "再点一次确认删除",
      cancel: "取消导入",
      close: "关闭",
      progress: (done, total) => `正在导入 ${done} / ${total} MB，请不要关闭页面`,
      finished: "导入完成，游戏已经开始读本地资源",
      cancelled: "已取消。再选同一个文件可以接着导入",
      removed: "已删除，游戏恢复边玩边加载",
      errors: {
        format: "这不是网页版资源包，请检查选的文件",
        version: "这个资源包的版本太新，请刷新页面后再试",
        truncated: "文件不完整，请重新下载资源包",
        damaged: "文件已损坏，请重新下载资源包",
        space: "浏览器的可用空间不够。请清理磁盘后再试；无痕窗口放不下资源包，请用普通窗口",
        busy: "另一个页面正在导入，请等它完成",
        storage: "浏览器不允许保存数据，请不要用无痕窗口",
        failed: "导入失败，请再试一次",
      },
    },
    en: {
      open: "Import resource pack",
      openReady: "Resource pack imported",
      title: "Resource pack",
      intro: "Download the resource pack, then choose the file here to store it in this browser. The game then reads its pictures, maps and music locally instead of downloading them while you play.",
      keep: "You can play without it: the game loads what it needs as you go. Clearing browser data or using a private window loses the pack.",
      none: "No resource pack imported",
      ready: (label, size) => `Imported: ${label} (${size} MB)`,
      choose: "Choose the pack file",
      replace: "Use another pack",
      remove: "Delete the pack",
      confirmRemove: "Click again to delete",
      cancel: "Cancel",
      close: "Close",
      progress: (done, total) => `Importing ${done} / ${total} MB, keep this page open`,
      finished: "Done. The game now reads its local resources",
      cancelled: "Cancelled. Choose the same file to continue",
      removed: "Deleted. The game loads on demand again",
      errors: {
        format: "This is not a web resource pack. Check the file you chose",
        version: "This pack is newer than the page. Refresh and try again",
        truncated: "The file is incomplete. Download the pack again",
        damaged: "The file is damaged. Download the pack again",
        space: "The browser has not enough free space. Free some disk space and try again. A private window cannot hold the pack, so use a normal one",
        busy: "Another page is importing. Wait until it has finished",
        storage: "The browser refuses to store data. Do not use a private window",
        failed: "The import failed. Try again",
      },
    },
  };

  class PackError extends Error {
    constructor(code, cause) {
      super(`resource pack: ${code}${cause ? ` (${cause})` : ""}`);
      this.code = code;
    }
  }

  const hex = (bytes) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");

  // `crypto.subtle` exists on https and localhost only. Without it damage is
  // still found when a file is read (the client's own check).
  async function sha256(bytes) {
    const subtle = root.crypto && root.crypto.subtle;
    return subtle ? hex(new Uint8Array(await subtle.digest("SHA-256", bytes))) : null;
  }

  function safePath(path) {
    return (
      path.length > 0 &&
      !path.startsWith("/") &&
      !path.includes("\\") &&
      path.split("/").every((part) => part !== "" && part !== "." && part !== "..")
    );
  }

  // The directory bytes as `{ label, bytes, blocks: [{ start, bytes, key }],
  // files: Map(path -> [block, offset, size]) }`; `start` counts from the
  // first block. Throws PackError("format") on anything unexpected.
  function decodeDirectory(buffer) {
    const view = new DataView(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    const text = new TextDecoder("utf-8", { fatal: true });
    let at = 0;
    const take = (length) => {
      if (at + length > buffer.length) throw new PackError("format", "directory ends early");
      at += length;
      return at - length;
    };
    const u32 = () => view.getUint32(take(4), true);
    const string = () => {
      const length = view.getUint16(take(2), true);
      const from = take(length);
      return text.decode(buffer.subarray(from, from + length));
    };
    try {
      const label = string();
      const blockCount = u32();
      const fileCount = u32();
      if (fileCount > MAX_FILES || blockCount > fileCount) throw new PackError("format", "counts");
      const blocks = [];
      let start = 0;
      for (let i = 0; i < blockCount; i += 1) {
        const bytes = u32();
        if (bytes === 0 || bytes > MAX_BLOCK_BYTES) throw new PackError("format", "block size");
        const from = take(32);
        blocks.push({ start, bytes, key: hex(buffer.subarray(from, from + 32)) });
        start += bytes;
      }
      const files = new Map();
      for (let i = 0; i < fileCount; i += 1) {
        const block = u32();
        const offset = u32();
        const size = u32();
        const path = string();
        if (block >= blockCount || offset + size > blocks[block].bytes || !safePath(path) || files.has(path)) {
          throw new PackError("format", "file entry");
        }
        files.set(path, [block, offset, size]);
      }
      if (at !== buffer.length) throw new PackError("format", "trailing bytes");
      return { label, bytes: start, blocks, files };
    } catch (error) {
      throw error instanceof PackError ? error : new PackError("format", error);
    }
  }

  async function slice(file, from, length) {
    let bytes;
    try {
      bytes = new Uint8Array(await file.slice(from, from + length).arrayBuffer());
    } catch (error) {
      throw new PackError("failed", error);
    }
    if (bytes.length !== length) throw new PackError("truncated");
    return bytes;
  }

  // The header and directory of a pack `file` (a Blob).
  async function openPack(file) {
    if (file.size < HEADER_BYTES) throw new PackError("format", "too small");
    const header = await slice(file, 0, HEADER_BYTES);
    if (String.fromCharCode(...header.subarray(0, 8)) !== MAGIC) throw new PackError("format", "magic");
    const view = new DataView(header.buffer);
    if (view.getUint32(8, true) !== VERSION) throw new PackError("version");
    const length = view.getUint32(12, true);
    if (length > MAX_DIRECTORY_BYTES) throw new PackError("format", "directory size");
    if (file.size < HEADER_BYTES + length) throw new PackError("truncated");
    const raw = await slice(file, HEADER_BYTES, length);
    const digest = await sha256(raw);
    if (digest !== null && digest !== hex(header.subarray(16, 48))) throw new PackError("damaged", "directory");
    const directory = decodeDirectory(raw);
    const dataStart = HEADER_BYTES + length;
    if (file.size < dataStart + directory.bytes) throw new PackError("truncated");
    if (file.size > dataStart + directory.bytes) throw new PackError("format", "trailing bytes");
    return { raw, directory, dataStart };
  }

  function storageError(error) {
    if (error instanceof PackError) return error;
    return new PackError(error && error.name === "QuotaExceededError" ? "space" : "storage", error);
  }

  // The IndexedDB side; every method rejects with a PackError. The tests use
  // an in-memory object with the same methods.
  function indexedDbStore(factory) {
    let opening = null;
    const settle = (request) =>
      new Promise((resolve, reject) => {
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
      });
    function database() {
      if (!opening) {
        opening = new Promise((resolve, reject) => {
          const request = factory.open(DATABASE, 1);
          request.onupgradeneeded = () => {
            request.result.createObjectStore(BLOCKS);
            request.result.createObjectStore(STATE);
          };
          request.onsuccess = () => resolve(request.result);
          request.onerror = () => reject(request.error);
          request.onblocked = () => reject(new Error("blocked"));
        });
        opening.catch(() => {
          opening = null;
        });
      }
      return opening;
    }
    async function read(name, run) {
      try {
        return await settle(run((await database()).transaction(name, "readonly").objectStore(name)));
      } catch (error) {
        throw storageError(error);
      }
    }
    // Resolves when the transaction is complete: the data is then stored.
    async function write(names, run) {
      try {
        const transaction = (await database()).transaction(names, "readwrite");
        await new Promise((resolve, reject) => {
          transaction.oncomplete = () => resolve();
          transaction.onabort = () => reject(transaction.error || new Error("aborted"));
          transaction.onerror = () => {};
          run(transaction);
        });
      } catch (error) {
        throw storageError(error);
      }
    }
    return {
      current: () => read(STATE, (store) => store.get(CURRENT)),
      blockKeys: () => read(BLOCKS, (store) => store.getAllKeys()),
      block: (key) => read(BLOCKS, (store) => store.get(key)),
      putBlock: (key, bytes) =>
        write([BLOCKS], (transaction) => transaction.objectStore(BLOCKS).put(new Blob([bytes]), key)),
      // Make `raw` (or nothing) the directory in use and delete `stale` blocks.
      use: (raw, stale) =>
        write([BLOCKS, STATE], (transaction) => {
          const state = transaction.objectStore(STATE);
          if (raw) state.put(raw, CURRENT);
          else state.delete(CURRENT);
          const blocks = transaction.objectStore(BLOCKS);
          for (const key of stale) blocks.delete(key);
        }),
    };
  }

  // The pack in use and the import. `locks` is `navigator.locks` (optional).
  function createPack(store, locks, openWaitMs = OPEN_WAIT_MS) {
    let directory = null;
    const counters = { hits: 0, misses: 0, bytes: 0 };
    const stored = Promise.resolve()
      .then(() => store.current())
      .then((raw) => {
        if (raw && !directory) directory = decodeDirectory(new Uint8Array(raw));
      })
      .catch(() => {}); // no pack: files come from the network
    // A late answer still puts the pack into use for the files after it.
    let timer;
    const loading = Promise.race([
      stored,
      new Promise((resolve) => {
        timer = setTimeout(resolve, openWaitMs);
      }),
    ]).then(() => clearTimeout(timer));

    const exclusive = (run) =>
      locks
        ? locks.request(LOCK, { ifAvailable: true }, (lock) => {
            if (!lock) throw new PackError("busy");
            return run();
          })
        : run();

    const staleBlocks = async (blocks) => {
      const used = new Set(blocks.map((block) => block.key));
      return (await store.blockKeys()).filter((key) => !used.has(key));
    };

    return {
      counters,
      ready: loading,
      info: () => (directory ? { label: directory.label, bytes: directory.bytes, files: directory.files.size } : null),

      // The bytes of `path` as a Uint8Array, or null when the pack does not
      // hold it or the browser lost it. Never rejects.
      async read(path) {
        await loading;
        const entry = directory && directory.files.get(path);
        if (!entry) {
          counters.misses += 1;
          return null;
        }
        const [block, offset, size] = entry;
        try {
          const blob = await store.block(directory.blocks[block].key);
          if (blob) {
            const bytes = new Uint8Array(await blob.slice(offset, offset + size).arrayBuffer());
            if (bytes.length === size) {
              counters.hits += 1;
              counters.bytes += size;
              return bytes;
            }
          }
        } catch (_error) {
          // the network answers instead
        }
        counters.misses += 1;
        return null;
      },

      // Store `file` and use it. `progress(done, total)` in bytes; `signal`
      // is an AbortSignal. The pack in use stays until the new one is whole.
      load(file, progress, signal) {
        return exclusive(async () => {
          await loading;
          const pack = await openPack(file);
          const stored = new Set(await store.blockKeys());
          let done = 0;
          for (const block of pack.directory.blocks) {
            progress(done, pack.directory.bytes);
            if (signal && signal.aborted) throw new PackError("cancelled");
            if (!stored.has(block.key)) {
              const bytes = await slice(file, pack.dataStart + block.start, block.bytes);
              const digest = await sha256(bytes);
              if (digest !== null && digest !== block.key) throw new PackError("damaged", "block");
              await store.putBlock(block.key, bytes);
              stored.add(block.key);
            }
            done += block.bytes;
          }
          if (signal && signal.aborted) throw new PackError("cancelled");
          await store.use(pack.raw, await staleBlocks(pack.directory.blocks));
          directory = pack.directory;
          progress(done, pack.directory.bytes);
        });
      },

      remove() {
        return exclusive(async () => {
          await loading;
          await store.use(null, await staleBlocks([]));
          directory = null;
        });
      },
    };
  }

  // Phones and tablets get no import: their browsers drop large stores and
  // the Android app already carries every file.
  function offered(navigator, query) {
    if (query.get("desktop-shell") === "electron" || query.get("asset-store") === "off") return false;
    if (navigator.userAgentData && navigator.userAgentData.mobile) return false;
    const agent = String(navigator.userAgent || "");
    const tablet = /Macintosh/.test(agent) && Number(navigator.maxTouchPoints) > 1; // iPadOS
    return !tablet && !/Android|iPhone|iPad|iPod|Mobile/i.test(agent);
  }

  const megabytes = (bytes) => String(Math.round(bytes / (1024 * 1024)));

  // The panel of client/index.html (#xlqy-pack) and its button.
  function createPanel(document, pack, locale, navigator) {
    const panel = document.getElementById("xlqy-pack");
    const button = document.getElementById("xlqy-pack-open");
    if (!panel || !button) return null;
    const text = TEXT[locale] || TEXT.zh;
    const part = (name) => panel.querySelector(`.xlqy-pack-${name}`);
    const input = part("file");
    const fill = part("fill");
    let running = null;
    let removing = false;
    let message = "";
    let failed = false;

    function render() {
      const info = pack.info();
      button.textContent = info ? text.openReady : text.open;
      part("title").textContent = text.title;
      part("intro").textContent = text.intro;
      part("keep").textContent = text.keep;
      part("state").textContent = info ? text.ready(info.label, megabytes(info.bytes)) : text.none;
      part("message").textContent = message;
      panel.dataset.failed = String(failed);
      panel.dataset.busy = String(!!running);
      part("choose").textContent = info ? text.replace : text.choose;
      part("choose").disabled = !!running;
      part("remove").textContent = removing ? text.confirmRemove : text.remove;
      part("remove").hidden = !info || !!running;
      part("close").textContent = running ? text.cancel : text.close;
      part("track").hidden = !running;
    }

    function say(value, isError) {
      message = value;
      failed = !!isError;
      render();
    }

    async function run(action, finished) {
      running = new AbortController();
      removing = false;
      fill.style.width = "0%";
      say("");
      try {
        await action(running.signal);
        running = null;
        say(finished);
      } catch (error) {
        running = null;
        if (error.code === "cancelled") say(text.cancelled);
        else say(text.errors[error.code] || text.errors.failed, true);
      }
    }

    function choose(file) {
      // Ask the browser not to evict the store; a refusal only means the
      // pack may have to be imported again some day.
      if (navigator.storage && navigator.storage.persist) navigator.storage.persist().catch(() => {});
      return run(
        (signal) =>
          pack.load(
            file,
            (done, total) => {
              fill.style.width = `${((done * 100) / Math.max(1, total)).toFixed(1)}%`;
              say(text.progress(megabytes(done), megabytes(total)));
            },
            signal,
          ),
        text.finished,
      );
    }

    button.addEventListener("click", () => open());
    part("choose").addEventListener("click", () => input.click());
    input.addEventListener("change", () => {
      const file = input.files && input.files[0];
      input.value = "";
      if (file && !running) choose(file);
    });
    part("remove").addEventListener("click", () => {
      if (!removing) {
        removing = true;
        render();
        return;
      }
      run(() => pack.remove(), text.removed);
    });
    part("close").addEventListener("click", () => {
      if (running) running.abort();
      else panel.hidden = true;
    });
    // The game listens on the window: keys and clicks of the panel stay here.
    for (const type of ["keydown", "keyup", "keypress", "pointerdown", "pointerup", "mousedown", "mouseup", "wheel"]) {
      panel.addEventListener(type, (event) => event.stopPropagation());
      button.addEventListener(type, (event) => event.stopPropagation());
    }

    function open() {
      removing = false;
      if (!running) say("");
      panel.hidden = false;
    }
    render();
    pack.ready.then(render);
    button.hidden = false;
    return { open };
  }

  function install(window) {
    const query = new URLSearchParams(window.location.search || "");
    if (!window.indexedDB || !offered(window.navigator, query)) return null;
    const pack = createPack(indexedDbStore(window.indexedDB), window.navigator.locks);
    const locale = window.document.documentElement.lang === "en" ? "en" : "zh"; // set by loading.js
    const panel = createPanel(window.document, pack, locale, window.navigator);
    if (!panel) return null;
    // Used by the client: package_source/asset_pack.rs.
    window.xlqyAssetPack = {
      read: pack.read,
      info: pack.info,
      counters: pack.counters,
      open: panel.open,
    };
    return window.xlqyAssetPack;
  }

  const api = { TEXT, PackError, decodeDirectory, openPack, createPack, offered, install };
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  } else if (root.document) {
    install(root);
  }
})(typeof window !== "undefined" ? window : globalThis);
