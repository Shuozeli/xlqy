// Unit tests for content.js: `pnpm test` (node --test).
"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const {
  ContentError,
  hasXsfIndex,
  hasXsmIndex,
  requestedContent,
  resolveContent,
  safeFile,
  servedFile,
  validateContent,
} = require("./content");

/** A minimal valid content root in a fresh temp dir. */
function makeContent() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-content-test-"));
  fs.mkdirSync(path.join(root, "data", "tasks"), { recursive: true });
  fs.mkdirSync(path.join(root, "assets", "ui"), { recursive: true });
  fs.writeFileSync(path.join(root, "data", "tasks", "task_ir.json"), "{}");
  fs.writeFileSync(path.join(root, "assets", "asset-registry.json"), "{}");
  fs.writeFileSync(path.join(root, "assets", "ui", "a.png"), "png");
  return fs.realpathSync(root);
}

test("requestedContent reads the separate-value flag", () => {
  // Arrange
  const argv = ["/x/XLQY", "--xlqy-content", "/games/content"];

  // Act
  const requested = requestedContent(argv, {});

  // Assert
  assert.deepEqual(requested, { dir: "/games/content", source: "--xlqy-content" });
});

test("requestedContent reads the equals-form flag", () => {
  // Arrange
  const argv = ["/x/XLQY", "--xlqy-content=/games/内容"];

  // Act
  const requested = requestedContent(argv, {});

  // Assert
  assert.deepEqual(requested, { dir: "/games/内容", source: "--xlqy-content" });
});

test("requestedContent prefers the flag over the environment", () => {
  // Arrange
  const env = { XLQY_CONTENT_DIR: "/env/content" };

  // Act
  const requested = requestedContent(["XLQY", "--xlqy-content=/flag/content"], env);

  // Assert
  assert.equal(requested.dir, "/flag/content");
});

test("requestedContent falls back to XLQY_CONTENT_DIR", () => {
  // Arrange
  const env = { XLQY_CONTENT_DIR: "/env/content" };

  // Act
  const requested = requestedContent(["XLQY"], env);

  // Assert
  assert.deepEqual(requested, { dir: "/env/content", source: "XLQY_CONTENT_DIR" });
});

test("requestedContent returns null when nothing is requested", () => {
  // Arrange
  const argv = ["XLQY", "--some-chromium-switch"];

  // Act
  const requested = requestedContent(argv, {});

  // Assert
  assert.equal(requested, null);
});

test("requestedContent rejects a flag without a directory", () => {
  // Arrange
  const argv = ["XLQY", "--xlqy-content", "--other"];

  // Act
  const act = () => requestedContent(argv, {});

  // Assert
  assert.throws(act, ContentError);
});

test("validateContent returns canonical data and assets paths", () => {
  // Arrange
  const root = makeContent();

  // Act
  const content = validateContent(root);

  // Assert
  assert.deepEqual(content, { root, data: path.join(root, "data"), assets: path.join(root, "assets") });
});

test("validateContent names every missing required path in Chinese", () => {
  // Arrange
  const root = makeContent();
  fs.rmSync(path.join(root, "assets", "asset-registry.json"));
  fs.rmSync(path.join(root, "data"), { recursive: true });

  // Act
  const act = () => validateContent(root);

  // Assert
  assert.throws(act, (error) => {
    assert.ok(error instanceof ContentError);
    assert.match(error.message, /游戏内容目录不完整/);
    assert.match(error.message, /缺少 data\n/);
    assert.match(error.message, /缺少 assets\/asset-registry\.json/);
    return true;
  });
});

test("validateContent rejects a directory that does not exist", () => {
  // Arrange
  const missing = path.join(os.tmpdir(), "xlqy-content-test-does-not-exist");

  // Act
  const act = () => validateContent(missing);

  // Assert
  assert.throws(act, /找不到游戏内容目录/);
});

test("validateContent rejects a file where a directory is required", () => {
  // Arrange
  const root = makeContent();
  fs.rmSync(path.join(root, "assets"), { recursive: true });
  fs.writeFileSync(path.join(root, "assets"), "not a dir");

  // Act
  const act = () => validateContent(root);

  // Assert
  assert.throws(act, /assets 类型不对/);
});

test("validateContent rejects an unreadable assets directory", { skip: process.platform === "win32" || process.getuid?.() === 0 }, () => {
  // Arrange
  const root = makeContent();
  fs.chmodSync(path.join(root, "assets"), 0o000);

  // Act
  const act = () => validateContent(root);

  // Assert
  try {
    assert.throws(act, /无法读取 assets|缺少 assets\/asset-registry\.json/);
  } finally {
    fs.chmodSync(path.join(root, "assets"), 0o755);
  }
});

test("resolveContent resolves a relative request against cwd", () => {
  // Arrange
  const root = makeContent();
  const cwd = path.dirname(root);

  // Act
  const content = resolveContent({
    argv: ["XLQY", `--xlqy-content=${path.basename(root)}`],
    env: {},
    cwd,
    fallbackRoot: "/nonexistent",
  });

  // Assert
  assert.equal(content.root, root);
  assert.equal(content.source, "--xlqy-content");
});

test("resolveContent never falls back to the bundle for an invalid request", () => {
  // Arrange
  const bundle = makeContent();

  // Act
  const act = () =>
    resolveContent({ argv: ["XLQY", "--xlqy-content=/nonexistent/xlqy"], env: {}, cwd: "/", fallbackRoot: bundle });

  // Assert
  assert.throws(act, /找不到游戏内容目录/);
});

test("resolveContent uses the bundle when nothing is requested", () => {
  // Arrange
  const bundle = makeContent();

  // Act
  const content = resolveContent({ argv: ["XLQY"], env: {}, cwd: "/", fallbackRoot: bundle });

  // Assert
  assert.equal(content.assets, path.join(bundle, "assets"));
  assert.equal(content.source, "bundle");
});

test("resolveContent explains how to start an app-only package without content", () => {
  // Arrange
  const emptyBundle = fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-content-test-"));

  // Act
  const act = () => resolveContent({ argv: ["XLQY"], env: {}, cwd: "/", fallbackRoot: emptyBundle });

  // Assert
  assert.throws(act, /未找到游戏内容.*\n请通过启动器启动游戏/);
});

test("safeFile resolves a nested asset with encoded Chinese", () => {
  // Arrange
  const root = "/content/assets";

  // Act
  const file = safeFile(root, "maps/%E8%8B%97%E7%96%86.png");

  // Assert
  assert.equal(file, path.resolve(root, "maps/苗疆.png"));
});

test("safeFile refuses traversal, absolute, drive, NUL and malformed paths", () => {
  // Arrange
  const root = "/content/assets";
  const attacks = ["../secret.png", "a/%2e%2e/%2e%2e/x.png", "..%2Fx.png", "..%5Cx.png", "%2Fetc%2Fpasswd", "C:%5Cx.png", "a.png%00", "%E0%A4%A", ""];

  // Act
  const results = attacks.map((attack) => safeFile(root, attack));

  // Assert
  assert.deepEqual(results, attacks.map(() => null));
});

test("safeFile refuses JSON in every spelling", () => {
  // Arrange
  const root = "/content/assets";
  const spellings = ["asset-registry.json", "A.JSON", "a.json/", "a.json.", "a.json%20", "a.json::$DATA", "x/y.Json"];

  // Act
  const results = spellings.map((name) => safeFile(root, name));

  // Assert
  assert.deepEqual(results, spellings.map(() => null));
});

test("servedFile returns a regular file inside the root", async () => {
  // Arrange
  const root = makeContent();

  // Act
  const file = await servedFile(path.join(root, "assets"), "ui/a.png");

  // Assert
  assert.equal(file, path.join(root, "assets", "ui", "a.png"));
});

test("servedFile refuses directories and missing files", async () => {
  // Arrange
  const assets = path.join(makeContent(), "assets");

  // Act
  const results = await Promise.all([servedFile(assets, "ui"), servedFile(assets, "ui/missing.png")]);

  // Assert
  assert.deepEqual(results, [null, null]);
});

test("servedFile refuses a symlink that escapes the root", { skip: process.platform === "win32" }, async () => {
  // Arrange
  const root = makeContent();
  const outside = fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-content-outside-"));
  fs.writeFileSync(path.join(outside, "secret.png"), "secret");
  fs.symlinkSync(outside, path.join(root, "assets", "escape"));

  // Act
  const file = await servedFile(path.join(root, "assets"), "escape/secret.png");

  // Assert
  assert.equal(file, null);
});

test("servedFile refuses a symlink whose target is JSON", { skip: process.platform === "win32" }, async () => {
  // Arrange
  const root = makeContent();
  fs.symlinkSync("asset-registry.json", path.join(root, "assets", "registry.png"));

  // Act
  const file = await servedFile(path.join(root, "assets"), "registry.png");

  // Assert
  assert.equal(file, null);
});

test("hasXsfIndex finds the launcher's XSF list", () => {
  // Arrange
  const root = makeContent();
  fs.mkdirSync(path.join(root, "assets", "xsf"), { recursive: true });
  fs.writeFileSync(path.join(root, "assets", "xsf", "index.txt"), "xlqy-xsf 2\n");

  // Act
  const found = hasXsfIndex(path.join(root, "assets"));

  // Assert
  assert.equal(found, true);
});

test("hasXsfIndex is false without XSF files, for a leftover split, or without local assets", () => {
  // Arrange
  const root = makeContent();
  fs.mkdirSync(path.join(root, "assets", "split"), { recursive: true });
  fs.writeFileSync(path.join(root, "assets", "split", "index.txt"), "xlqy-sheet-split 1\n");

  // Act
  const results = [hasXsfIndex(path.join(root, "assets")), hasXsfIndex(null)];

  // Assert
  assert.deepEqual(results, [false, false]);
});

test("hasXsmIndex finds the launcher's map pack list and not the sprite list", () => {
  // Arrange
  const root = makeContent();
  fs.mkdirSync(path.join(root, "assets", "xsf"), { recursive: true });
  fs.writeFileSync(path.join(root, "assets", "xsf", "index.txt"), "xlqy-xsf 2\n");
  const before = hasXsmIndex(path.join(root, "assets"));
  fs.mkdirSync(path.join(root, "assets", "xsm"), { recursive: true });
  fs.writeFileSync(path.join(root, "assets", "xsm", "index.txt"), "xlqy-xsm 1\n");

  // Act
  const results = [before, hasXsmIndex(path.join(root, "assets")), hasXsmIndex(null)];

  // Assert
  assert.deepEqual(results, [false, true, false]);
});

test("servedFile serves the XSF list and sheet packs", async () => {
  // Arrange
  const root = makeContent();
  const assets = path.join(root, "assets");
  fs.mkdirSync(path.join(assets, "xsf", "mounts", "sheets"), { recursive: true });
  fs.writeFileSync(path.join(assets, "xsf", "index.txt"), "xlqy-xsf 2\n");
  fs.writeFileSync(path.join(assets, "xsf", "mounts", "sheets", "坐骑_001.xsp"), "XSP1");

  // Act
  const served = await Promise.all([
    servedFile(assets, "xsf/index.txt"),
    servedFile(assets, encodeURIComponent("xsf/mounts/sheets/坐骑_001.xsp").replaceAll("%2F", "/")),
  ]);

  // Assert
  assert.deepEqual(served, [
    path.join(assets, "xsf", "index.txt"),
    path.join(assets, "xsf", "mounts", "sheets", "坐骑_001.xsp"),
  ]);
});
