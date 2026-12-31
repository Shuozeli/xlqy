// Unit tests for content_bridge.js and preload.js: `pnpm test` (node --test).
"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const bridge = require("./content_bridge");
const preload = require("./preload");

const { ContentReader, registerContentReads, trustedSender, validRelative } = bridge;
const ORIGIN = "http://xlqy.local";

/** An assets dir with a nested PNG, a JSON file and a file outside it. */
function makeAssets() {
  const base = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-bridge-test-")));
  const assets = path.join(base, "assets");
  fs.mkdirSync(path.join(assets, "skills", "图标"), { recursive: true });
  fs.writeFileSync(path.join(assets, "skills", "图标", "a_icon.png"), Buffer.from([0x89, 0x50, 0x4e, 0x47, 1, 2, 3]));
  fs.writeFileSync(path.join(assets, "asset-registry.json"), "{}");
  fs.writeFileSync(path.join(base, "secret.txt"), "outside");
  return { base, assets };
}

/** A fake ipcMain recording its handlers. */
function fakeIpc() {
  const handlers = new Map();
  return { handlers, handle: (channel, handler) => handlers.set(channel, handler) };
}

const gameEvent = (url = `${ORIGIN}/xlqy-bevy-native/index.html?x=1`) => {
  const mainFrame = { url };
  return { senderFrame: mainFrame, sender: { mainFrame } };
};

test("read returns the bytes of a file inside the root", async () => {
  // Arrange
  const { assets } = makeAssets();
  const reader = new ContentReader(assets);

  // Act
  const bytes = await reader.read("skills/图标/a_icon.png");

  // Assert
  assert.deepEqual([...bytes], [0x89, 0x50, 0x4e, 0x47, 1, 2, 3]);
});

test("read refuses path traversal out of the root", async () => {
  // Arrange
  const { assets } = makeAssets();
  const reader = new ContentReader(assets);
  const attempts = ["../secret.txt", "skills/../../secret.txt", "./skills/图标/a_icon.png", "skills//图标/a_icon.png"];

  // Act
  const answers = await Promise.all(attempts.map((relative) => reader.read(relative)));

  // Assert
  assert.deepEqual(answers, [null, null, null, null]);
});

test("read refuses absolute, backslash, drive, NUL and percent-encoded traversal paths", async () => {
  // Arrange
  const { base, assets } = makeAssets();
  const reader = new ContentReader(assets);
  const attempts = [path.join(base, "secret.txt"), "/etc/hosts", "skills\\..\\..\\secret.txt", "C:/x.png", "a\u0000.png", "%2e%2e/secret.txt"];

  // Act
  const answers = await Promise.all(attempts.map((relative) => reader.read(relative)));

  // Assert
  assert.deepEqual(answers, attempts.map(() => null));
});

test("read refuses a symlink that leaves the root", async () => {
  // Arrange
  const { base, assets } = makeAssets();
  fs.symlinkSync(path.join(base, "secret.txt"), path.join(assets, "link.png"));
  const reader = new ContentReader(assets);

  // Act
  const bytes = await reader.read("link.png");

  // Assert
  assert.equal(bytes, null);
});

test("read refuses JSON, directories, missing files and non-strings", async () => {
  // Arrange
  const { assets } = makeAssets();
  const reader = new ContentReader(assets);
  const attempts = ["asset-registry.json", "asset-registry.JSON. ", "skills", "skills/none.png", 42, null, ["skills"]];

  // Act
  const answers = await Promise.all(attempts.map((relative) => reader.read(relative)));

  // Assert
  assert.deepEqual(answers, attempts.map(() => null));
});

test("validRelative accepts plain nested paths only", () => {
  // Arrange
  const good = ["a.png", "maps/杭州城.fbs", "xsf/enemies/sheets/abc.xsp"];
  const bad = ["", "a/", "/a", "a/./b", "x".repeat(bridge.MAX_PATH_CHARS + 1), "a:b"];

  // Act
  const answers = [...good, ...bad].map(validRelative);

  // Assert
  assert.deepEqual(answers, [...good.map(() => true), ...bad.map(() => false)]);
});

test("readBatch answers each path in order and refuses oversized lists", async () => {
  // Arrange
  const { assets } = makeAssets();
  const reader = new ContentReader(assets);
  const tooMany = new Array(bridge.MAX_BATCH_FILES + 1).fill("skills/图标/a_icon.png");

  // Act
  const [list, refused] = await Promise.all([
    reader.readBatch(["skills/图标/a_icon.png", "../secret.txt", "missing.png"]),
    reader.readBatch(tooMany),
  ]);

  // Assert
  assert.equal(list.length, 3);
  assert.equal(list[0].length, 7);
  assert.equal(list[1], null);
  assert.equal(list[2], null);
  assert.equal(refused, null);
});

test("trustedSender accepts only the game page's main frame", () => {
  // Arrange
  const child = { url: `${ORIGIN}/xlqy-bevy-native/index.html` };
  const events = [
    gameEvent(),
    gameEvent("http://evil.example/xlqy-bevy-native/index.html"),
    gameEvent("not a url"),
    { senderFrame: child, sender: { mainFrame: { url: child.url } } },
    {},
  ];

  // Act
  const answers = events.map((event) => trustedSender(event, ORIGIN));

  // Assert
  assert.deepEqual(answers, [true, false, false, false, false]);
});

test("registered handlers read for the game page and refuse other senders", async () => {
  // Arrange
  const { assets } = makeAssets();
  const ipc = fakeIpc();
  registerContentReads(ipc, new ContentReader(assets), { origin: ORIGIN });
  const read = ipc.handlers.get(bridge.READ_CHANNEL);
  const batch = ipc.handlers.get(bridge.BATCH_CHANNEL);

  // Act
  const answers = await Promise.all([
    read(gameEvent(), "skills/图标/a_icon.png"),
    read(gameEvent("https://other.example/"), "skills/图标/a_icon.png"),
    batch(gameEvent(), ["skills/图标/a_icon.png"]),
    batch(gameEvent("https://other.example/"), ["skills/图标/a_icon.png"]),
  ]);

  // Assert
  assert.equal(answers[0].length, 7);
  assert.equal(answers[1], null);
  assert.equal(answers[2][0].length, 7);
  assert.equal(answers[3], null);
});

test("preload and main process use the same channels", () => {
  // Arrange
  const names = [preload.READ_CHANNEL, preload.BATCH_CHANNEL];

  // Act
  const same = names[0] === bridge.READ_CHANNEL && names[1] === bridge.BATCH_CHANNEL;

  // Assert
  assert.equal(same, true);
});

test("the preload bridge forwards reads and records their timing", async () => {
  // Arrange
  const calls = [];
  let clock = 100;
  const invoke = async (channel, arg) => {
    calls.push([channel, arg]);
    clock += 2;
    if (channel === preload.READ_CHANNEL) return arg === "a.png" ? new Uint8Array([1, 2]) : null;
    return arg.map((p) => (p === "a.png" ? new Uint8Array([1, 2]) : null));
  };
  const api = preload.makeBridge(invoke, () => clock);

  // Act
  const one = await api.readContent("a.png");
  const missing = await api.readContent("b.png");
  const list = await api.readContentBatch(["a.png", "b.png"]);
  const stats = api.readStats();

  // Assert
  assert.deepEqual([...one], [1, 2]);
  assert.equal(missing, null);
  assert.deepEqual(list.map((bytes) => bytes && bytes.length), [2, null]);
  assert.deepEqual(calls.map(([channel]) => channel), [preload.READ_CHANNEL, preload.READ_CHANNEL, preload.BATCH_CHANNEL]);
  assert.deepEqual({ reads: stats.reads, bytes: stats.bytes, misses: stats.misses }, { reads: 4, bytes: 4, misses: 2 });
  assert.deepEqual(stats.samples[0], [100, 2, 2]);
});

test("the preload bridge sends nothing for non-string paths", async () => {
  // Arrange
  const calls = [];
  const api = preload.makeBridge(async (...args) => calls.push(args));

  // Act
  const answers = await Promise.all([api.readContent(1), api.readContent({}), api.readContentBatch(["a", 2]), api.readContentBatch("a")]);

  // Assert
  assert.deepEqual(answers, [null, null, null, null]);
  assert.equal(calls.length, 0);
});

test("the preload bridge is frozen and exposes no Node API", () => {
  // Arrange
  const api = preload.makeBridge(async () => null);

  // Act
  const keys = Object.keys(api).sort();

  // Assert
  assert.equal(Object.isFrozen(api), true);
  assert.deepEqual(keys, ["apiVersion", "onWindowHidden", "readBlockFrame", "readContent", "readContentBatch", "readStats", "uploadDiagnosticLog"]);
});
