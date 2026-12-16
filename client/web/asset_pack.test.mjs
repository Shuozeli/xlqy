// node --test client/web/asset_pack.test.mjs
// The resource pack's file format, import and reads, with an in-memory store
// in place of IndexedDB.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { createRequire } from "node:module";
import test from "node:test";

const { createPack, decodeDirectory, offered, openPack } = createRequire(import.meta.url)("./asset_pack.js");

const sha = (bytes) => createHash("sha256").update(bytes).digest();
const bytesOf = (text) => new TextEncoder().encode(text);
const textOf = (bytes) => new TextDecoder().decode(bytes);

function u32(value) {
  const bytes = Buffer.alloc(4);
  bytes.writeUInt32LE(value);
  return bytes;
}

function string(text) {
  const bytes = Buffer.from(text);
  const length = Buffer.alloc(2);
  length.writeUInt16LE(bytes.length);
  return Buffer.concat([length, bytes]);
}

// `blocks`: [{ path: text }]; `entry` may change a file entry.
function packBytes(blocks, { label = "1.0", version = 1, entry = (value) => value } = {}) {
  const table = [];
  const entries = [];
  const bodies = [];
  let count = 0;
  blocks.forEach((files, number) => {
    let offset = 0;
    const parts = [];
    for (const [path, text] of Object.entries(files)) {
      const content = Buffer.from(text);
      const item = entry({ block: number, offset, size: content.length, path });
      entries.push(u32(item.block), u32(item.offset), u32(item.size), string(item.path));
      parts.push(content);
      offset += content.length;
      count += 1;
    }
    const body = Buffer.concat(parts);
    table.push(u32(body.length), sha(body));
    bodies.push(body);
  });
  const directory = Buffer.concat([string(label), u32(blocks.length), u32(count), ...table, ...entries]);
  return Buffer.concat([
    Buffer.from("XLQYWRP1"),
    u32(version),
    u32(directory.length),
    sha(directory),
    directory,
    ...bodies,
  ]);
}

const pack = (blocks, options) => new Blob([packBytes(blocks, options)]);

function memoryStore() {
  const blocks = new Map();
  const store = {
    blocks,
    raw: undefined,
    writes: 0,
    current: async () => store.raw,
    blockKeys: async () => [...blocks.keys()],
    block: async (key) => blocks.get(key),
    async putBlock(key, bytes) {
      store.writes += 1;
      blocks.set(key, new Blob([bytes]));
    },
    async use(raw, stale) {
      store.raw = raw || undefined;
      for (const key of stale) blocks.delete(key);
    },
  };
  return store;
}

const quiet = () => {};
const code = (expected) => (error) => error.code === expected;

test("an imported pack answers its files and nothing else", async () => {
  // Arrange
  const imported = createPack(memoryStore());
  const steps = [];

  // Act
  await imported.load(pack([{ "a/1.png": "one", "a/2.png": "two" }, { "b/3.png": "three" }]), (done, total) =>
    steps.push([done, total]),
  );

  // Assert
  assert.equal(textOf(await imported.read("a/2.png")), "two");
  assert.equal(textOf(await imported.read("b/3.png")), "three");
  assert.equal(await imported.read("b/4.png"), null);
  assert.deepEqual(imported.info(), { label: "1.0", bytes: 11, files: 3 });
  assert.deepEqual(steps, [[0, 11], [6, 11], [11, 11]]);
});

test("the next visit reads the stored pack without importing", async () => {
  // Arrange
  const store = memoryStore();
  await createPack(store).load(pack([{ "a/1.png": "one" }]), quiet);

  // Act
  const bytes = await createPack(store).read("a/1.png");

  // Assert
  assert.equal(textOf(bytes), "one");
});

test("a newer pack stores only its new blocks and drops the old ones", async () => {
  // Arrange
  const store = memoryStore();
  const imported = createPack(store);
  await imported.load(pack([{ "a/1.png": "one" }, { "b/2.png": "old" }]), quiet);
  store.writes = 0;

  // Act
  await imported.load(pack([{ "a/1.png": "one" }, { "b/2.png": "new" }], { label: "1.1" }), quiet);

  // Assert
  assert.equal(store.writes, 1);
  assert.equal(store.blocks.size, 2);
  assert.equal(textOf(await imported.read("b/2.png")), "new");
});

test("a cancelled import keeps the old pack and continues later", async () => {
  // Arrange
  const store = memoryStore();
  const imported = createPack(store);
  await imported.load(pack([{ "a/1.png": "old" }]), quiet);
  const next = pack([{ "a/1.png": "new" }, { "b/2.png": "two" }]);
  const abort = new AbortController();

  // Act
  const cancelled = imported.load(next, (done) => done > 0 && abort.abort(), abort.signal);

  // Assert
  await assert.rejects(cancelled, code("cancelled"));
  assert.equal(textOf(await imported.read("a/1.png")), "old");
  store.writes = 0;
  await imported.load(next, quiet);
  assert.equal(store.writes, 1);
  assert.equal(textOf(await imported.read("a/1.png")), "new");
});

test("a damaged or incomplete file is refused and the old pack stays", async () => {
  // Arrange
  const imported = createPack(memoryStore());
  await imported.load(pack([{ "a/1.png": "good" }]), quiet);
  const whole = packBytes([{ "a/1.png": "other" }]);
  const flipped = Buffer.from(whole);
  flipped[flipped.length - 1] ^= 1;
  const directory = Buffer.from(whole);
  directory[50] ^= 1;

  // Act
  const results = await Promise.allSettled([
    imported.load(new Blob([flipped]), quiet),
    imported.load(new Blob([directory]), quiet),
    imported.load(new Blob([whole.subarray(0, whole.length - 1)]), quiet),
    imported.load(new Blob(["not a pack, but long enough to hold the whole header"]), quiet),
    imported.load(pack([{ "a/1.png": "x" }], { version: 2 }), quiet),
  ]);

  // Assert
  assert.deepEqual(
    results.map((result) => result.reason && result.reason.code),
    ["damaged", "damaged", "truncated", "format", "version"],
  );
  assert.equal(textOf(await imported.read("a/1.png")), "good");
});

test("a directory pointing outside its block or the asset root is refused", async () => {
  // Arrange
  const outside = pack([{ "a/1.png": "one" }], { entry: (item) => ({ ...item, size: 4 }) });
  const block = pack([{ "a/1.png": "one" }], { entry: (item) => ({ ...item, block: 1 }) });
  const paths = ["../x", "/x", "a//b", "a/./b", "a\\b"].map((path) => pack([{ [path]: "one" }]));

  // Act
  const results = await Promise.allSettled([outside, block, ...paths].map((file) => openPack(file)));

  // Assert
  assert.deepEqual(results.map((result) => result.reason && result.reason.code), Array(7).fill("format"));
});

test("a truncated directory is refused at every length", async () => {
  // Arrange
  const { raw } = await openPack(pack([{ "a/1.png": "one" }]));

  // Act
  const accepted = Array.from(raw.keys()).filter((length) => {
    try {
      decodeDirectory(raw.subarray(0, length));
      return true;
    } catch (_error) {
      return false;
    }
  });

  // Assert
  assert.deepEqual(accepted, []);
});

test("a full disk is reported and the old pack stays in use", async () => {
  // Arrange
  const store = memoryStore();
  const imported = createPack(store);
  await imported.load(pack([{ "a/1.png": "old" }]), quiet);
  store.putBlock = async () => {
    throw Object.assign(new Error("quota"), { code: "space" });
  };

  // Act
  const full = imported.load(pack([{ "a/1.png": "new" }]), quiet);

  // Assert
  await assert.rejects(full, code("space"));
  assert.equal(textOf(await imported.read("a/1.png")), "old");
});

test("a block the browser lost leaves the file to the network", async () => {
  // Arrange
  const store = memoryStore();
  const imported = createPack(store);
  await imported.load(pack([{ "a/1.png": "one" }]), quiet);
  store.blocks.clear();

  // Act
  const bytes = await imported.read("a/1.png");

  // Assert
  assert.equal(bytes, null);
  assert.equal(imported.counters.misses, 1);
});

test("a database that does not answer leaves the files to the network until it does", async () => {
  // Arrange
  const store = memoryStore();
  await createPack(store).load(pack([{ "a/1.png": "one" }]), quiet);
  let answer;
  const silent = { ...store, current: () => new Promise((resolve) => (answer = resolve)) };
  const stuck = createPack(silent, undefined, 10);

  // Act
  const early = await stuck.read("a/1.png");
  answer(store.raw);
  await new Promise((resolve) => setTimeout(resolve, 0));
  const late = await stuck.read("a/1.png");

  // Assert
  assert.equal(early, null);
  assert.equal(textOf(late), "one");
});

test("removing the pack empties the store", async () => {
  // Arrange
  const store = memoryStore();
  const imported = createPack(store);
  await imported.load(pack([{ "a/1.png": "one" }]), quiet);

  // Act
  await imported.remove();

  // Assert
  assert.equal(store.blocks.size, 0);
  assert.equal(store.raw, undefined);
  assert.equal(imported.info(), null);
  assert.equal(await imported.read("a/1.png"), null);
});

test("a second page cannot import at the same time", async () => {
  // Arrange
  const held = { request: (_name, _options, run) => Promise.resolve().then(() => run(null)) };
  const imported = createPack(memoryStore(), held);

  // Act
  const second = imported.load(pack([{ "a/1.png": "one" }]), quiet);

  // Assert
  await assert.rejects(second, code("busy"));
});

test("only desktop browsers offer the import", () => {
  // Arrange
  const query = (text) => new URLSearchParams(text);
  const windows = { userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/140", maxTouchPoints: 10 };
  const mac = { userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", maxTouchPoints: 0 };
  const phone = { userAgent: "Mozilla/5.0 (Linux; Android 14) Mobile" };
  const ipad = { userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", maxTouchPoints: 5 };

  // Act
  const answers = [
    offered(windows, query("")),
    offered(mac, query("")),
    offered(phone, query("")),
    offered(ipad, query("")),
    offered(windows, query("desktop-shell=electron")),
    offered(windows, query("asset-store=off")),
  ];

  // Assert
  assert.deepEqual(answers, [true, true, false, false, false, false]);
});
