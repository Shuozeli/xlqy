"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { test } = require("node:test");
const { appIcon, validateClientDist } = require("./package");

function withTempDir(fn) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-pkg-test-"));
  try {
    return fn(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test("validateClientDist accepts a desktop trunk build with /xlqy-bevy-native/", () => {
  withTempDir((dir) => {
    fs.writeFileSync(path.join(dir, "xlqy-bevy-abc_bg.wasm"), "wasm");
    fs.writeFileSync(
      path.join(dir, "index.html"),
      `<script type="module">import init from '/xlqy-bevy-native/xlqy-bevy-abc.js';</script>`
    );
    assert.doesNotThrow(() => validateClientDist(dir));
  });
});

test("validateClientDist rejects a web --public-url / build missing /xlqy-bevy-native/", () => {
  withTempDir((dir) => {
    fs.writeFileSync(path.join(dir, "xlqy-bevy-abc_bg.wasm"), "wasm");
    fs.writeFileSync(
      path.join(dir, "index.html"),
      `<script type="module">import init from '/xlqy-bevy-abc.js';</script>`
    );
    assert.throws(() => validateClientDist(dir), /\/xlqy-bevy-native\//);
  });
});

test("validateClientDist rejects a directory without .wasm or index.html", () => {
  withTempDir((dir) => {
    assert.throws(() => validateClientDist(dir), /has no \.wasm/);
    fs.writeFileSync(path.join(dir, "xlqy-bevy-abc_bg.wasm"), "wasm");
    assert.throws(() => validateClientDist(dir), /has no index\.html/);
  });
});

test("appIcon finds the icon of each platform", () => {
  withTempDir((repo) => {
    for (const [platform, file] of [["win32", "windows/icon.ico"], ["darwin", "macos/icon.icns"]]) {
      const icon = path.join(repo, "app-icon", "out", file);
      fs.mkdirSync(path.dirname(icon), { recursive: true });
      fs.writeFileSync(icon, "icon");
      assert.equal(appIcon({ repo, platform, required: true }), icon);
    }
  });
});

test("a release package stops without the app icon, a developer's goes on", () => {
  withTempDir((repo) => {
    assert.throws(() => appIcon({ repo, platform: "win32", required: true }), /no app icon/);
    assert.equal(appIcon({ repo, platform: "win32", required: false }), undefined);
  });
});
