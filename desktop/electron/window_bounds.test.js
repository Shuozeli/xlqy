"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");
const {
  DEFAULT_HEIGHT,
  DEFAULT_WIDTH,
  clampBounds,
  loadWindowBounds,
  saveWindowBounds,
  widenBoundsForSideChat,
} = require("./window_bounds");

function withTempDir(fn) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-bounds-"));
  try {
    return fn(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test("loadWindowBounds falls back to 1024x768 when missing or corrupt", () => {
  withTempDir((dir) => {
    const file = path.join(dir, "window-bounds.json");
    assert.deepEqual(loadWindowBounds(file, [{ workArea: { x: 0, y: 0, width: 1920, height: 1080 } }]), {
      restored: false,
      width: DEFAULT_WIDTH,
      height: DEFAULT_HEIGHT,
      maximized: false,
    });
    fs.writeFileSync(file, "{not valid", "utf8");
    assert.equal(loadWindowBounds(file, []).restored, false);
  });
});

test("saveWindowBounds + loadWindowBounds round-trips size, position, and maximized flag", () => {
  withTempDir((dir) => {
    const file = path.join(dir, "window-bounds.json");
    const displays = [{ workArea: { x: 0, y: 0, width: 1920, height: 1080 } }];
    assert.equal(saveWindowBounds(file, { x: 120, y: 80, width: 1360, height: 800, maximized: true }), true);
    const loaded = loadWindowBounds(file, displays);
    assert.deepEqual(loaded, {
      restored: true,
      x: 120,
      y: 80,
      width: 1360,
      height: 800,
      maximized: true,
    });
  });
});

test("clampBounds moves off-screen coordinates back into visible display workArea", () => {
  const primary = [{ workArea: { x: 0, y: 25, width: 1440, height: 875 } }];
  // Window was on a now-disconnected right monitor and taller than current screen.
  const clamped = clampBounds({ x: 2600, y: -400, width: 1600, height: 1000, maximized: false }, primary);
  assert.deepEqual(clamped, {
    restored: true,
    x: 0,
    y: 25,
    width: 1440,
    height: 875,
    maximized: false,
  });
});

test("widenBoundsForSideChat widens 1024x768 window to fit side panel and clamps inside workArea", () => {
  const res = widenBoundsForSideChat({
    contentSize: { width: 1024, height: 768 },
    bounds: { x: 300, y: 40, width: 1024, height: 796 },
    workArea: { x: 0, y: 0, width: 1440, height: 900 },
  });
  assert.equal(res.widened, true);
  assert.equal(res.bounds.width, 1344); // 1024 + 320 target panel width
  assert.equal(res.bounds.height, 796);
  assert.equal(res.bounds.x, 96); // clamped so 96 + 1344 === 1440

  // Already visible and no extra desktop width available.
  const alreadyWide = widenBoundsForSideChat({
    contentSize: { width: 1440, height: 900 },
    bounds: { x: 0, y: 0, width: 1440, height: 928 },
    workArea: { x: 0, y: 0, width: 1440, height: 900 },
  });
  assert.equal(alreadyWide.widened, false);
});

test("the widen command uses available width even when the panel is already visible", () => {
  for (const [desktop, expected] of [[1600, 1344], [1270, 1270], [1224, 1224]]) {
    const result = widenBoundsForSideChat({
      contentSize: { width: 1224, height: 768 },
      bounds: { x: 0, y: 0, width: 1224, height: 796 },
      workArea: { x: 0, y: 0, width: desktop, height: 900 },
    });
    assert.equal(result.widened, expected > 1224);
    assert.equal(result.bounds.width, expected);
    assert.equal(result.bounds.height, 796);
  }
});
