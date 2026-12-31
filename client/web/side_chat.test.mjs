import test from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const sideChat = require("./side_chat.js");

function memoryStorage() {
  const map = new Map();
  return {
    getItem: (k) => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => map.set(k, String(v)),
  };
}

test("hides external side panel on 4:3 desktop viewports (1024x768, 800x600)", () => {
  for (const [vw, vh] of [[1024, 768], [800, 600]]) {
    const layout = sideChat.computeSideChatLayout({
      viewportWidth: vw,
      viewportHeight: vh,
      preferredWidth: 320,
      collapsed: false,
      inWorld: true,
      isTouch: false,
    });
    assert.equal(layout.available, false);
    assert.equal(layout.open, false);
    assert.equal(layout.panelWidth, 0);
    assert.equal(layout.gameWidth, vw);
  }
});

test("opens external side panel on 16:9 widescreens (1280x720, 1920x1080) without shrinking 4:3 game", () => {
  const hd = sideChat.computeSideChatLayout({
    viewportWidth: 1280,
    viewportHeight: 720,
    preferredWidth: 360,
    collapsed: false,
    inWorld: true,
    isTouch: false,
  });
  assert.equal(hd.available, true);
  assert.equal(hd.open, true);
  assert.equal(hd.gameWidth, 960);
  assert.equal(hd.panelWidth, 320); // clamped to spare width 1280 - 960

  const fhd = sideChat.computeSideChatLayout({
    viewportWidth: 1920,
    viewportHeight: 1080,
    preferredWidth: 360,
    collapsed: false,
    inWorld: true,
    isTouch: false,
  });
  assert.equal(fhd.available, true);
  assert.equal(fhd.open, true);
  assert.equal(fhd.gameWidth, 1440);
  assert.equal(fhd.panelWidth, 360);
});

test("hides when out of world or on touch devices, and persists collapse/width/split", () => {
  const storage = memoryStorage();
  const ctrl = sideChat.createController(storage);
  assert.equal(ctrl.computeLayout(1920, 1080, false).available, false);

  ctrl.applySnapshot("H\t1\tworld\tnear\t\t0\t0");
  assert.equal(ctrl.computeLayout(1920, 1080, true).available, false);
  assert.equal(ctrl.computeLayout(1920, 1080, false).open, true);
  assert.equal(ctrl.getState().tab, "world");

  ctrl.setWidth(410);
  ctrl.setSplit(0.7);
  ctrl.setCollapsed(true);
  assert.equal(ctrl.computeLayout(1920, 1080, false).open, false);

  // Reopen with same storage remembers collapsed, width, and split ratio.
  const restored = sideChat.createController(storage);
  assert.equal(restored.isCollapsed(), true);
  assert.equal(restored.getWidth(), 410);
  assert.equal(restored.getSplit(), 0.7);
});

test("queues DOM actions and drains them once as tab-delimited lines", () => {
  const ctrl = sideChat.createController(memoryStorage());
  assert.equal(ctrl.drainActions(), "");
  ctrl.enqueue({ type: "focus", focused: true });
  ctrl.enqueue({ type: "submit", text: "你好" });
  const lines = ctrl.drainActions().split("\n");
  assert.deepEqual(lines, ["focus\t1", "submit\t你好"]);
  assert.equal(ctrl.drainActions(), "");
});
