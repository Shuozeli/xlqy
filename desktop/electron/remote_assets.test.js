// Unit tests for remote_assets.js: `pnpm test` (node --test).
"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { RemoteAssets, assetSource, decodeIndex } = require("./remote_assets");

// Written by tools/web_assets/test_export_web_assets.py (maps + tiles/杭州城).
const FIXTURE = fs.readFileSync(
  path.join(__dirname, "../../client/src/platform/package_assets/content_index/fixture-v1.xwix"),
);
const TILE = encodeURIComponent("tiles/杭州城/0001_f000.png").replace(/%2F/g, "/");

function tempDir() {
  return fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-remote-assets-"));
}

/** A fake origin: `files` maps URL path -> bytes or a status number. */
function origin(files) {
  const calls = [];
  const fetch = async (url) => {
    const key = decodeURIComponent(new URL(url).pathname);
    calls.push(key);
    const value = files[key];
    if (value === undefined) return { ok: false, status: 404 };
    if (typeof value === "number") return { ok: false, status: value };
    return { ok: true, status: 200, arrayBuffer: async () => Uint8Array.from(value).buffer };
  };
  return { fetch, calls };
}

test("assetSource is local unless an origin is given", () => {
  // Arrange
  const argv = ["electron", "."];

  // Act
  const source = assetSource(argv, {});

  // Assert
  assert.deepEqual(source, { kind: "local" });
});

test("assetSource takes the flag over the environment and trims the slash", () => {
  // Arrange
  const argv = ["electron", ".", "--asset-origin=https://cdn.test/xlqy/"];

  // Act
  const source = assetSource(argv, { XLQY_ASSET_ORIGIN: "https://env.test" });

  // Assert
  assert.deepEqual(source, { kind: "remote", origin: "https://cdn.test/xlqy" });
});

test("assetSource rejects non-http origins and query strings", () => {
  // Arrange
  const bad = ["file:///tmp/assets", "https://cdn.test/?x=1", "not a url"];

  // Act
  const errors = bad.map((value) => {
    try {
      assetSource([], { XLQY_ASSET_ORIGIN: value });
      return null;
    } catch (error) {
      return error.name;
    }
  });

  // Assert
  assert.deepEqual(errors, ["Error", "Error", "Error"]);
});

test("decodeIndex reads the shared Python/Rust fixture", () => {
  // Arrange
  const bytes = FIXTURE;

  // Act
  const directories = decodeIndex(bytes);

  // Assert
  assert.deepEqual([...directories.keys()], ["maps", "tiles/杭州城"]);
  assert.match(directories.get("maps"), /^[0-9a-f]{16}$/);
});

const FIXTURE_V2 = path.join(__dirname, "../../client/src/platform/package_assets/content_index/fixture-v2");

test("decodeIndex reads the packed (v2) fixture", () => {
  // Arrange
  const bytes = fs.readFileSync(path.join(FIXTURE_V2, "root.xwix"));

  // Act
  const directories = decodeIndex(bytes);

  // Assert: same directory digests as the v1 index of the same tree.
  assert.deepEqual([...directories.entries()], [...decodeIndex(FIXTURE).entries()]);
});

test("packs of a v2 origin are cached by content name", async () => {
  // Arrange
  const cacheDir = tempDir();
  const pack = "packs/" + "ab".repeat(16) + ".xpk";
  const { fetch, calls } = origin({
    "/assets/content-index.bin": fs.readFileSync(path.join(FIXTURE_V2, "root.xwix")),
    ["/assets/" + pack]: [7, 8, 9],
  });
  const first = new RemoteAssets({ origin: "https://cdn.test", cacheDir, fetch });
  await first.start();
  await first.get(pack);
  const second = new RemoteAssets({ origin: "https://cdn.test", cacheDir, fetch });
  await second.start();

  // Act
  const served = await second.get(pack);

  // Assert
  assert.deepEqual([...served.body], [7, 8, 9]);
  assert.equal(calls.filter((call) => call.endsWith(".xpk")).length, 1);
  assert.equal(second.stats.diskHits, 1);
});

test("decodeIndex fails closed on a corrupted entry", () => {
  // Arrange
  const corrupted = Buffer.from(FIXTURE);
  corrupted[corrupted.length - 1] ^= 1;

  // Act
  const decode = () => decodeIndex(corrupted);

  // Assert
  assert.throws(decode, /checksum/);
});

test("a file is fetched once, then served from the disk cache", async () => {
  // Arrange
  const cacheDir = tempDir();
  const { fetch, calls } = origin({
    "/assets/content-index.bin": FIXTURE,
    "/assets/tiles/杭州城/0001_f000.png": [1, 2, 3],
  });
  const first = new RemoteAssets({ origin: "https://cdn.test", cacheDir, fetch });
  await first.start();
  await first.get(TILE);
  const second = new RemoteAssets({ origin: "https://cdn.test", cacheDir, fetch });
  await second.start();

  // Act
  const answer = await second.get(TILE);

  // Assert
  assert.deepEqual([...answer.body], [1, 2, 3]);
  assert.equal(second.stats.diskHits, 1);
  assert.equal(calls.filter((call) => call.endsWith(".png")).length, 1);
});

test("concurrent requests for one file share a single fetch", async () => {
  // Arrange
  const { fetch, calls } = origin({ "/assets/tiles/杭州城/0001_f000.png": [7] });
  const assets = new RemoteAssets({ origin: "https://cdn.test", cacheDir: tempDir(), fetch });

  // Act
  const answers = await Promise.all([assets.get(TILE), assets.get(TILE), assets.get(TILE)]);

  // Assert
  assert.deepEqual(answers.map((answer) => answer.status), [200, 200, 200]);
  assert.equal(calls.length, 1);
});

test("JSON and traversal are refused without touching the origin", async () => {
  // Arrange
  const { fetch, calls } = origin({});
  const assets = new RemoteAssets({ origin: "https://cdn.test", cacheDir: tempDir(), fetch });

  // Act
  const answers = await Promise.all([assets.get("asset-registry.json"), assets.get("../secret.png")]);

  // Assert
  assert.deepEqual(answers.map((answer) => answer.status), [404, 404]);
  assert.equal(calls.length, 0);
});

test("a missing file is a 404 and a server error is retried then reported", async () => {
  // Arrange
  const { fetch, calls } = origin({ "/assets/ui/broken.png": 503 });
  const assets = new RemoteAssets({ origin: "https://cdn.test", cacheDir: tempDir(), fetch });
  const delays = [];
  const realTimeout = global.setTimeout;
  global.setTimeout = (fn, ms) => {
    delays.push(ms);
    return realTimeout(fn, 0);
  };

  // Act
  let missing;
  let broken;
  try {
    missing = await assets.get("ui/missing.png");
    broken = await assets.get("ui/broken.png");
  } finally {
    global.setTimeout = realTimeout;
  }

  // Assert
  assert.equal(missing.status, 404);
  assert.equal(broken.status, 502);
  assert.deepEqual(delays, [250, 1000, 3000]);
  assert.equal(calls.filter((call) => call === "/assets/ui/broken.png").length, 4);
});

test("a directory whose digest changed is dropped from the cache at start", async () => {
  // Arrange
  const cacheDir = tempDir();
  fs.mkdirSync(path.join(cacheDir, "0000000000000000", "maps"), { recursive: true });
  fs.writeFileSync(path.join(cacheDir, "0000000000000000", "maps", "old.fbs"), "old");
  const { fetch } = origin({ "/assets/content-index.bin": FIXTURE });
  const assets = new RemoteAssets({ origin: "https://cdn.test", cacheDir, fetch });

  // Act
  await assets.start();

  // Assert
  assert.equal(fs.existsSync(path.join(cacheDir, "0000000000000000")), false);
});

test("two game windows sharing one cache start, write and prune at once without failing", async () => {
  // Arrange
  const cacheDir = tempDir();
  const files = { "/assets/content-index.bin": FIXTURE };
  for (let index = 0; index < 40; index += 1) {
    files[`/assets/tiles/杭州城/${String(index).padStart(4, "0")}_f000.png`] = [index, 1, 2, 3];
  }
  const { fetch } = origin(files);
  const windows = [0, 1].map(() => new RemoteAssets({ origin: "https://cdn.test", cacheDir, fetch, maxBytes: 16 }));
  const tiles = Object.keys(files)
    .filter((key) => key.endsWith(".png"))
    .map((key) => encodeURIComponent(key.slice("/assets/".length)).replace(/%2F/g, "/"));
  await Promise.all(windows.map((w) => w.start()));

  // Act
  const answers = await Promise.all(windows.flatMap((w) => tiles.map((tile) => w.get(tile))));
  await Promise.all(windows.flatMap((w) => [w.prune(), w.start()]));

  // Assert
  assert.ok(answers.every((answer) => answer.status === 200));
  const leftovers = fs.readdirSync(cacheDir, { recursive: true }).filter((name) => String(name).endsWith(".tmp"));
  assert.deepEqual(leftovers, []);
});
