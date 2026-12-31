// OS locks marking the launcher's versions/<n> in use while the game runs
// (docs/installer-launcher-design.md §4.7). With several game windows (多开,
// instance.js) every process holds its own `.inuse-<slot>` next to the
// launcher's `.inuse` (XLQY_INUSE_FILE), so the version stays in use until
// the last window exits. `.inuse` itself is the legacy marker older
// launchers check: one process holds it and the others retry every few
// seconds, so it is taken over when its holder exits. Node has no flock/LockFileEx,
// but libuv passes open flags through:
//   macOS:   O_EXLOCK (0x20) | O_NONBLOCK -> flock(LOCK_EX|LOCK_NB) taken
//            atomically by open(2); compatible with Rust File::try_lock.
//   Windows: UV_FS_O_EXLOCK (0x10000000) -> CreateFileW share mode 0; the
//            launcher's own open then fails with ERROR_SHARING_VIOLATION.
// The descriptor stays open until the process exits; the OS drops the lock
// even after a crash. A lock held by a waiting launcher (`launch --wait`)
// makes our open fail; that is fine: the version is marked in use either way.
//
// `.inuse-<slot>` also tells the launcher how this window ended: it holds the
// word "open" while the game runs and nothing after a proper end. Another word
// (`note`) stays there: the page crashed or could not read a picture pack. The
// launcher then looks at every byte of its packs before the next start
// (launcher-core `packs`).
"use strict";

const path = require("node:path");

const O_EXLOCK_DARWIN = 0x20;
const UV_FS_O_EXLOCK_WIN = 0x10000000;

/** Open flags that take an exclusive lock, or null where unsupported. */
function lockFlags(fsConstants, platform) {
  const base = fsConstants.O_RDWR | fsConstants.O_CREAT;
  if (platform === "darwin") return base | O_EXLOCK_DARWIN | fsConstants.O_NONBLOCK;
  if (platform === "win32") return base | UV_FS_O_EXLOCK_WIN;
  return null;
}

/**
 * Take the lock on `file`. Returns { fd, message }: fd is null when no lock
 * was requested (not launched by the launcher) or it could not be taken.
 */
function holdInUse(file, fs, platform) {
  if (!file) return { fd: null, message: null };
  const flags = lockFlags(fs.constants, platform);
  if (flags === null) return { fd: null, message: `in-use lock unsupported on ${platform}` };
  try {
    const fd = fs.openSync(file, flags, 0o644);
    return { fd, message: `holding in-use lock ${file}` };
  } catch (error) {
    return { fd: null, message: `in-use lock not taken (${error.code || error.message}): ${file}` };
  }
}

/** `versions/<n>/.inuse-<slot>` next to the launcher's `.inuse` file. */
function slotInUseFile(file, slot) {
  return path.join(path.dirname(file), `.inuse-${slot}`);
}

const RETRY_MS = 2000;

/**
 * Hold `.inuse-<slot>` and, when free, the legacy `.inuse`; locks not taken
 * yet are retried every RETRY_MS (unref'd timer). Returns
 * { files: Map<file, fd|null>, note(word), ended(), stop() }.
 */
function holdInUseSlot(file, slot, fs, platform, { log = () => {}, setInterval: every = setInterval } = {}) {
  const files = new Map();
  if (!file) return { files, note() {}, ended() {}, stop() {} };
  const slotFile = slotInUseFile(file, slot);
  let word = "open";
  const write = (text) => {
    const fd = files.get(slotFile);
    if (typeof fd !== "number") return;
    try {
      fs.ftruncateSync(fd, 0);
      fs.writeSync(fd, text, 0);
    } catch (error) {
      log(`in-use note not written (${error.code || error.message})`);
    }
  };
  const notes = {
    note(fault) {
      if (word !== "open") return;
      word = fault;
      log(`the launcher will check the picture packs (${fault})`);
      write(`${word}\n`);
    },
    ended() {
      if (word === "open") write("");
    },
  };
  for (const target of [slotFile, file]) {
    const held = holdInUse(target, fs, platform);
    files.set(target, held.fd);
    // Another window holding the legacy `.inuse` is the normal 多开 case
    // once this window holds its own slot lock: say so instead of an error.
    const legacyBusy = target === file && held.fd === null && files.get(slotFile) !== null && held.message;
    if (legacyBusy) log(`legacy lock held by another window: ${file}`);
    else if (held.message) log(held.message);
  }
  write(`${word}\n`);
  if (lockFlags(fs.constants, platform) === null) return { files, ...notes, stop() {} };
  const timer = every(() => {
    for (const [target, fd] of files) {
      if (fd !== null) continue;
      const held = holdInUse(target, fs, platform);
      if (held.fd !== null) {
        files.set(target, held.fd);
        log(held.message);
        if (target === slotFile) write(`${word}\n`);
      }
    }
  }, RETRY_MS);
  if (timer && typeof timer.unref === "function") timer.unref();
  return { files, ...notes, stop: () => clearInterval(timer) };
}

module.exports = { holdInUse, holdInUseSlot, lockFlags, slotInUseFile, RETRY_MS };
