"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { holdInUse, holdInUseSlot, lockFlags } = require("./inuse");

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-inuse-"));

test("no lock is requested without XLQY_INUSE_FILE", () => {
  // Arrange
  const file = undefined;

  // Act
  const held = holdInUse(file, fs, process.platform);

  // Assert
  assert.equal(held.fd, null);
  assert.equal(held.message, null);
});

test("lock flags add exclusive-lock bits on macOS and Windows only", () => {
  // Arrange
  const c = { O_RDWR: 2, O_CREAT: 0x200, O_NONBLOCK: 4 };

  // Act
  const flags = ["darwin", "win32", "linux"].map((p) => lockFlags(c, p));

  // Assert
  assert.equal(flags[0] & 0x20, 0x20);
  assert.equal(flags[1] & 0x10000000, 0x10000000);
  assert.equal(flags[2], null);
});

test("a held lock creates the file and keeps it open", { skip: !["darwin", "win32"].includes(process.platform) }, () => {
  // Arrange
  const file = path.join(tmp(), ".inuse");

  // Act
  const held = holdInUse(file, fs, process.platform);

  // Assert
  assert.equal(typeof held.fd, "number");
  assert.ok(fs.existsSync(file));
  fs.closeSync(held.fd);
});

test("a second lock on the same file is refused while the first is held", { skip: !["darwin", "win32"].includes(process.platform) }, () => {
  // Arrange
  const file = path.join(tmp(), ".inuse");
  const first = holdInUse(file, fs, process.platform);

  // Act
  const second = holdInUse(file, fs, process.platform);

  // Assert
  assert.equal(second.fd, null);
  assert.match(second.message, /not taken/);
  fs.closeSync(first.fd);
});

test("the lock is free again after the descriptor is closed", { skip: !["darwin", "win32"].includes(process.platform) }, () => {
  // Arrange
  const file = path.join(tmp(), ".inuse");
  fs.closeSync(holdInUse(file, fs, process.platform).fd);

  // Act
  const again = holdInUse(file, fs, process.platform);

  // Assert
  assert.equal(typeof again.fd, "number");
  fs.closeSync(again.fd);
});

test("a legacy lock held by another window is reported as normal, not an error", { skip: !["darwin", "win32"].includes(process.platform) }, () => {
  // Arrange
  const file = path.join(tmp(), ".inuse");
  const other = holdInUse(file, fs, process.platform);
  const lines = [];

  // Act
  const held = holdInUseSlot(file, 2, fs, process.platform, { log: (line) => lines.push(line), setInterval: () => null });

  // Assert
  assert.equal(lines.length, 2);
  assert.match(lines[0], /^holding in-use lock /);
  assert.equal(lines[1], `legacy lock held by another window: ${file}`);
  assert.ok(!lines.some((line) => /not taken/.test(line)));
  held.stop();
  for (const fd of held.files.values()) if (fd !== null) fs.closeSync(fd);
  fs.closeSync(other.fd);
});

/** macOS lets others read a locked file, Windows does not. */
const slotNote = (dir) => fs.readFileSync(path.join(dir, ".inuse-1"), "utf8");

function openWindow() {
  const dir = tmp();
  const held = holdInUseSlot(path.join(dir, ".inuse"), 1, fs, process.platform, { setInterval: () => null });
  return { dir, held };
}

test("the slot file says that the window is open until it ends", { skip: process.platform !== "darwin" }, () => {
  // Arrange
  const { dir, held } = openWindow();
  const open = slotNote(dir);

  // Act
  held.ended();

  // Assert
  assert.equal(open, "open\n");
  assert.equal(slotNote(dir), "");
});

test("a fault stays in the slot file after a proper end", { skip: process.platform !== "darwin" }, () => {
  // Arrange
  const { dir, held } = openWindow();

  // Act
  held.note("picture");
  held.note("crashed");
  held.ended();

  // Assert
  assert.equal(slotNote(dir), "picture\n");
});

test("notes are harmless without a launcher", () => {
  // Arrange
  const held = holdInUseSlot(undefined, 0, fs, process.platform);

  // Act
  held.note("picture");
  held.ended();

  // Assert
  assert.equal(held.files.size, 0);
});
