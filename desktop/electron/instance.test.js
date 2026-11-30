"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const {
  ALL_BUSY,
  MAX_INSTANCES,
  OFFLINE_BUSY,
  claimInstance,
  claimSlot,
  fileLocker,
  offlineLockFile,
  slotLockFile,
  slotLogName,
  slotUserData,
} = require("./instance");
const { holdInUseSlot, slotInUseFile } = require("./inuse");

const BASE = path.join(path.sep, "data", "XLQY");
const lockable = ["darwin", "win32"].includes(process.platform);
const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-instance-"));

/** In-memory lock table: `busy` files are held by "other processes". */
function fakeLocks(busy = []) {
  const held = new Set(busy);
  let next = 100;
  const byFd = new Map();
  return {
    held,
    tryLock(file) {
      if (held.has(file)) return null;
      held.add(file);
      next += 1;
      byFd.set(next, file);
      return next;
    },
    release(fd) {
      held.delete(byFd.get(fd));
    },
  };
}

test("the first window takes slot 0 with the default userData", () => {
  // Arrange
  const locks = fakeLocks();

  // Act
  const claim = claimSlot({ base: BASE, tryLock: locks.tryLock });

  // Assert
  assert.equal(claim.slot, 0);
  assert.equal(claim.userData, BASE);
  assert.equal(claim.logName, "xlqy.log");
});

test("the lowest free slot is picked", () => {
  // Arrange
  const locks = fakeLocks([slotLockFile(BASE, 0), slotLockFile(BASE, 1), slotLockFile(BASE, 3)]);

  // Act
  const claim = claimSlot({ base: BASE, tryLock: locks.tryLock });

  // Assert
  assert.equal(claim.slot, 2);
  assert.equal(claim.userData, path.join(BASE, "instances", "2"));
  assert.equal(claim.logName, "xlqy-3.log");
});

test("all eight slots busy is refused", () => {
  // Arrange
  const all = Array.from({ length: MAX_INSTANCES }, (_, slot) => slotLockFile(BASE, slot));
  const locks = fakeLocks(all);

  // Act
  const attempt = () => claimSlot({ base: BASE, tryLock: locks.tryLock });

  // Assert
  assert.throws(attempt, (error) => error.code === "all-busy" && error.message === ALL_BUSY);
});

test("a refused slot 0 (an older game holds the profile) is released and slot 1 used", () => {
  // Arrange
  const locks = fakeLocks();

  // Act
  const claim = claimSlot({ base: BASE, tryLock: locks.tryLock, release: locks.release, accept: (slot) => slot !== 0 });

  // Assert
  assert.equal(claim.slot, 1);
  assert.ok(!locks.held.has(slotLockFile(BASE, 0)));
});

test("a second offline window is refused", () => {
  // Arrange
  const locks = fakeLocks([offlineLockFile(BASE), slotLockFile(BASE, 0)]);

  // Act
  const attempt = () => claimInstance({ base: BASE, tryLock: locks.tryLock, release: locks.release, offline: true });

  // Assert
  assert.throws(attempt, (error) => error.code === "offline-busy" && error.message === OFFLINE_BUSY);
});

test("an offline window next to online windows takes the offline lock and a free slot", () => {
  // Arrange
  const locks = fakeLocks([slotLockFile(BASE, 0)]);

  // Act
  const claim = claimInstance({ base: BASE, tryLock: locks.tryLock, release: locks.release, offline: true });

  // Assert
  assert.equal(claim.slot, 1);
  assert.equal(claim.fds.length, 2);
  assert.ok(locks.held.has(offlineLockFile(BASE)));
});

test("automated runs with their own save skip the offline lock", () => {
  // Arrange
  const locks = fakeLocks([offlineLockFile(BASE)]);

  // Act
  const claim = claimInstance({ base: BASE, tryLock: locks.tryLock, offline: true, exemptOffline: true });

  // Assert
  assert.equal(claim.slot, 0);
  assert.equal(claim.fds.length, 1);
});

test("online windows never take the offline lock", () => {
  // Arrange
  const locks = fakeLocks([offlineLockFile(BASE)]);

  // Act
  const claim = claimInstance({ base: BASE, tryLock: locks.tryLock, offline: false });

  // Assert
  assert.equal(claim.slot, 0);
});

test("all slots busy releases the offline lock it took", () => {
  // Arrange
  const all = Array.from({ length: MAX_INSTANCES }, (_, slot) => slotLockFile(BASE, slot));
  const locks = fakeLocks(all);

  // Act
  assert.throws(() => claimInstance({ base: BASE, tryLock: locks.tryLock, release: locks.release, offline: true }));

  // Assert
  assert.ok(!locks.held.has(offlineLockFile(BASE)));
});

test("slot paths and log names", () => {
  // Arrange
  const slots = [0, 1, 7];

  // Act
  const paths = slots.map((slot) => [slotUserData(BASE, slot), slotLogName(slot)]);

  // Assert
  assert.deepEqual(paths, [
    [BASE, "xlqy.log"],
    [path.join(BASE, "instances", "1"), "xlqy-2.log"],
    [path.join(BASE, "instances", "7"), "xlqy-8.log"],
  ]);
});

test("real OS locks: two claims get slots 0 and 1", { skip: !lockable }, () => {
  // Arrange
  const base = tmp();
  const tryLock = fileLocker(fs, process.platform);
  const first = claimSlot({ base, tryLock });

  // Act
  const second = claimSlot({ base, tryLock });

  // Assert
  assert.deepEqual([first.slot, second.slot], [0, 1]);
  fs.closeSync(first.fd);
  fs.closeSync(second.fd);
});

test("real OS locks: a closed slot is free again", { skip: !lockable }, () => {
  // Arrange
  const base = tmp();
  const tryLock = fileLocker(fs, process.platform);
  fs.closeSync(claimSlot({ base, tryLock }).fd);

  // Act
  const again = claimSlot({ base, tryLock });

  // Assert
  assert.equal(again.slot, 0);
  fs.closeSync(again.fd);
});

test("in-use: a window holds its own .inuse-<slot> and the free legacy .inuse", { skip: !lockable }, () => {
  // Arrange
  const file = path.join(tmp(), ".inuse");

  // Act
  const held = holdInUseSlot(file, 2, fs, process.platform);

  // Assert
  assert.equal(typeof held.files.get(slotInUseFile(file, 2)), "number");
  assert.equal(typeof held.files.get(file), "number");
  held.stop();
  for (const fd of held.files.values()) fs.closeSync(fd);
});

test("in-use: the legacy .inuse is taken over when its holder exits", { skip: !lockable }, () => {
  // Arrange
  const file = path.join(tmp(), ".inuse");
  const first = holdInUseSlot(file, 0, fs, process.platform);
  let retry = null;
  const second = holdInUseSlot(file, 1, fs, process.platform, { setInterval: (fn) => (retry = fn) });
  const before = second.files.get(file);
  fs.closeSync(first.files.get(file));

  // Act
  retry();

  // Assert
  assert.equal(before, null);
  assert.equal(typeof second.files.get(file), "number");
  for (const fd of [first.files.get(slotInUseFile(file, 0)), ...second.files.values()]) fs.closeSync(fd);
});
