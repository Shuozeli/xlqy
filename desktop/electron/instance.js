// Several game windows at once (多开, design docs/installer-launcher-design.md
// §4.7). Pure Node (no Electron) so it can be unit tested with `node --test`.
//
// Online play allows up to MAX_INSTANCES processes. Each one claims the
// lowest free slot N by taking an exclusive, non-blocking OS lock on
// `<base>/instances/slot-<N>.lock` (the same open flags as inuse.js; the OS
// drops the lock when the process exits, even after a crash). `<base>` is
// Electron's default userData directory.
//
// * Slot 0 keeps `<base>` as its userData, so an existing player keeps the
//   remembered account, settings and caches of earlier versions.
// * Slot N > 0 uses `<base>/instances/<N>` (set before app ready), so
//   Chromium's profile locks, localStorage and the logs never collide.
//
// Offline play (bundled server + one SQLite save in `<base>/save`) stays a
// single process: it also takes `<base>/instances/offline.lock`.
"use strict";

const path = require("node:path");
const { lockFlags } = require("./inuse");

const MAX_INSTANCES = 8;

class InstanceError extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

const ALL_BUSY = "最多同时运行 8 个游戏窗口";
const OFFLINE_BUSY = "离线模式只能运行一个游戏窗口";

function instancesDir(base) {
  return path.join(base, "instances");
}

function slotLockFile(base, slot) {
  return path.join(instancesDir(base), `slot-${slot}.lock`);
}

function offlineLockFile(base) {
  return path.join(instancesDir(base), "offline.lock");
}

/** userData for `slot`: `<base>` for slot 0, `<base>/instances/<N>` otherwise. */
function slotUserData(base, slot) {
  return slot === 0 ? base : path.join(instancesDir(base), String(slot));
}

/** Log file name of `slot`, named after its window number (仙侣奇缘 (N+1)). */
function slotLogName(slot) {
  return slot === 0 ? "xlqy.log" : `xlqy-${slot + 1}.log`;
}

/**
 * `tryLock(file)` for real files: an open descriptor holding an exclusive
 * lock, or null when another process holds it. Null for every file on a
 * platform without lock flags (callers then fall back to one instance).
 */
function fileLocker(fs, platform) {
  const flags = lockFlags(fs.constants, platform);
  if (flags === null) return null;
  return (file) => {
    try {
      fs.mkdirSync(path.dirname(file), { recursive: true });
      return fs.openSync(file, flags, 0o644);
    } catch {
      return null;
    }
  };
}

/**
 * Claim the lowest free slot. `tryLock(file)` returns a held descriptor or
 * null; `accept(slot)` may still refuse a locked slot (slot 0 also needs
 * Electron's single-instance lock on `<base>`, held by older game versions)
 * and `release(fd)` then frees it. Throws InstanceError "all-busy".
 */
function claimSlot({ base, tryLock, accept = () => true, release = () => {}, max = MAX_INSTANCES }) {
  for (let slot = 0; slot < max; slot += 1) {
    const fd = tryLock(slotLockFile(base, slot));
    if (fd === null || fd === undefined) continue;
    if (!accept(slot)) {
      release(fd);
      continue;
    }
    return { slot, fd, userData: slotUserData(base, slot), logName: slotLogName(slot) };
  }
  throw new InstanceError("all-busy", ALL_BUSY);
}

/**
 * Offline play: the one offline process. `exempt` (automated runs with their
 * own XLQY_SAVE_DIR) skips the lock. Throws InstanceError "offline-busy".
 */
function claimOffline({ base, tryLock, exempt = false }) {
  if (exempt) return { fd: null };
  const fd = tryLock(offlineLockFile(base));
  if (fd === null || fd === undefined) throw new InstanceError("offline-busy", OFFLINE_BUSY);
  return { fd };
}

/**
 * Everything one process claims before app ready: `{ slot, userData,
 * logName, fds }`. `offline` is the play mode.
 */
function claimInstance({ base, tryLock, offline, exemptOffline = false, accept, release, max }) {
  const held = [];
  if (offline) held.push(claimOffline({ base, tryLock, exempt: exemptOffline }).fd);
  try {
    const claim = claimSlot({ base, tryLock, accept, release, max });
    held.push(claim.fd);
    return { ...claim, fds: held.filter((fd) => fd !== null) };
  } catch (error) {
    for (const fd of held) if (fd !== null && release) release(fd);
    throw error;
  }
}

module.exports = {
  ALL_BUSY,
  InstanceError,
  MAX_INSTANCES,
  OFFLINE_BUSY,
  claimInstance,
  claimOffline,
  claimSlot,
  fileLocker,
  offlineLockFile,
  slotLockFile,
  slotLogName,
  slotUserData,
};
