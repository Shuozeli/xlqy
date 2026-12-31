// Unit tests for block_frames.js: `pnpm test` (node --test).
"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const zlib = require("node:zlib");
const { BlockFrames, MAX_AT_WORK } = require("./block_frames");
const { ContentReader, registerContentReads } = require("./content_bridge");

const ORIGIN = "http://xlqy.local";
const u16 = (...values) => Buffer.from(new Uint16Array(values).buffer);
const u32 = (...values) => Buffer.from(new Uint32Array(values).buffer);

/** Two frames of 10x9, like the client's own test: 8x4 in two chunks, and an empty one. */
function picture() {
  const chunks = [Buffer.alloc(20, 1), Buffer.alloc(12, 2)].map((raw) => zlib.zstdCompressSync(raw));
  const body = Buffer.concat(chunks.flatMap((chunk) => [u32(chunk.length), chunk]));
  return Buffer.concat([
    Buffer.from("XBP1"),
    u16(2, 1, 10, 9),
    u16(3, 2, 8, 4),
    u32(0, body.length),
    Buffer.alloc(16),
    body,
  ]);
}

/** A content reader over a folder with `bytes` as `bc/a.xbp`. */
function readerOf(bytes) {
  const base = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-blocks-test-")));
  fs.mkdirSync(path.join(base, "assets", "bc"), { recursive: true });
  fs.writeFileSync(path.join(base, "assets", "bc", "a.xbp"), bytes);
  fs.writeFileSync(path.join(base, "outside.xbp"), picture());
  return new ContentReader(path.join(base, "assets"));
}

const trailer = (...sides) => Buffer.concat([Buffer.from("XLQYBC7\0"), u32(...sides)]);

test("a frame comes unpacked with its box behind it", async () => {
  // Arrange
  const reader = readerOf(picture());

  // Act
  const frame = await reader.blockFrames.read("bc/a.xbp", 0, 0);

  // Assert
  const expected = Buffer.concat([Buffer.alloc(20, 1), Buffer.alloc(12, 2), trailer(3, 2, 8, 4, 10, 9)]);
  assert.deepEqual(frame, expected);
});

test("an empty frame is one clear block", async () => {
  // Arrange
  const reader = readerOf(picture());

  // Act
  const frame = await reader.blockFrames.read("bc/a.xbp", 1, 0);

  // Assert
  const clear = Buffer.alloc(16);
  clear[0] = 0x40;
  assert.deepEqual(frame, Buffer.concat([clear, trailer(0, 0, 4, 4, 10, 9)]));
});

test("missing files, wrong frames and files outside the content are refused", async () => {
  // Arrange
  const reader = readerOf(picture());
  const asked = [["bc/none.xbp", 0, 0], ["bc/a.xbp", 2, 0], ["bc/a.xbp", 0, 1], ["bc/a.xbp", -1, 0], ["bc/a.xbp", "0", 0], ["../outside.xbp", 0, 0]];

  // Act
  const answers = await Promise.all(asked.map((question) => reader.blockFrames.read(...question)));

  // Assert
  assert.deepEqual(answers, asked.map(() => null));
});

test("a damaged picture is refused, whatever is broken", async () => {
  // Arrange
  const whole = picture();
  const changed = (at, value) => {
    const bytes = Buffer.from(whole);
    bytes[at] = value;
    return bytes;
  };
  const damaged = [Buffer.alloc(0), whole.subarray(0, 30), whole.subarray(0, whole.length - 3), changed(0, 0), changed(16, 12), changed(16, 7), changed(24, 255), changed(50, 0)];

  // Act
  const answers = await Promise.all(damaged.map((bytes) => readerOf(bytes).blockFrames.read("bc/a.xbp", 0, 0)));

  // Assert
  assert.deepEqual(answers, damaged.map(() => null));
});

test("only the game page is answered", async () => {
  // Arrange
  const handlers = new Map();
  registerContentReads({ handle: (channel, handler) => handlers.set(channel, handler) }, readerOf(picture()), { origin: ORIGIN });
  const ask = (url) => {
    const mainFrame = { url };
    return handlers.get("xlqy:read-block-frame")({ senderFrame: mainFrame, sender: { mainFrame } }, "bc/a.xbp", 0, 0);
  };

  // Act
  const [game, other] = await Promise.all([ask(`${ORIGIN}/xlqy-bevy-native/index.html`), ask("http://other.example/")]);

  // Assert
  assert.equal(game.length, 64);
  assert.equal(other, null);
});

test("a burst of frames is worked through a few at a time", async () => {
  // Arrange
  const reader = readerOf(picture());
  let [open, most] = [0, 0];
  const frames = new BlockFrames(async (relative) => {
    const handle = await reader.open(relative);
    if (!handle) return null;
    most = Math.max(most, (open += 1));
    const close = handle.close.bind(handle);
    handle.close = () => {
      open -= 1;
      return close();
    };
    return handle;
  });
  const asked = Array.from({ length: 5 * MAX_AT_WORK }, (_, index) => index);

  // Act
  const answers = await Promise.all(asked.map((index) => frames.read(index % 7 ? "bc/a.xbp" : "bc/none.xbp", 0, 0)));

  // Assert
  assert.equal(most, MAX_AT_WORK);
  assert.deepEqual(answers.map((bytes) => bytes && bytes.length), asked.map((index) => (index % 7 ? 64 : null)));
});
