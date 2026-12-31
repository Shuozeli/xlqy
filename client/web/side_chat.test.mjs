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
  ctrl.enqueue({ type: "set_draft", text: "去打怪 " });
  ctrl.enqueue({ type: "submit", text: "你好" });
  const lines = ctrl.drainActions().split("\n");
  assert.deepEqual(lines, ["focus\t1", "set_draft\t去打怪 ", "submit\t你好"]);
  assert.equal(ctrl.drainActions(), "");
});

test("opens external side panel on 16:10 screens (1440x900, 1280x800) with 200px threshold", () => {
  assert.equal(sideChat.MIN_WIDTH, 200);
  const wxga = sideChat.computeSideChatLayout({
    viewportWidth: 1440,
    viewportHeight: 900,
    preferredWidth: 320,
    collapsed: false,
    inWorld: true,
    isTouch: false,
  });
  assert.equal(wxga.available, true);
  assert.equal(wxga.open, true);
  assert.equal(wxga.gameWidth, 1200);
  assert.equal(wxga.panelWidth, 240);

  const laptop = sideChat.computeSideChatLayout({
    viewportWidth: 1280,
    viewportHeight: 800,
    preferredWidth: 320,
    collapsed: false,
    inWorld: true,
    isTouch: false,
  });
  assert.equal(laptop.available, true);
  assert.equal(laptop.open, true);
  assert.equal(laptop.panelWidth, 214);
});

test("maps every ChatChannel 0..=5 (including MAP=1) to distinct colors", () => {
  const colors = [0, 1, 2, 3, 4, 5].map((ch) => sideChat.channelColor(ch));
  assert.equal(new Set(colors).size, 6);
  assert.equal(sideChat.channelColor(0), "#f5d782"); // world
  assert.equal(sideChat.channelColor(1), "#d7a6ff"); // map
  assert.equal(sideChat.channelColor(2), "#e8e4d8"); // near
  assert.equal(sideChat.channelColor(3), "#79c8ff"); // team
  assert.equal(sideChat.channelColor(4), "#7de28d"); // guild
  assert.equal(sideChat.channelColor(5), "#f598d2"); // private
});

test("ignores IME composing Enter keydowns and submits on normal Enter", () => {
  assert.equal(sideChat.shouldSubmitKeydown({ key: "Enter", isComposing: true, keyCode: 13 }), false);
  assert.equal(sideChat.shouldSubmitKeydown({ key: "Enter", isComposing: false, keyCode: 229 }), false);
  assert.equal(sideChat.shouldSubmitKeydown({ key: "Enter", isComposing: false, keyCode: 13, shiftKey: true }), false);
  assert.equal(sideChat.shouldSubmitKeydown({ key: "Enter", isComposing: false, keyCode: 13 }), true);
});

test("parses structured clickable coordinates in system_lines and syncs draft only when draft_rev advances", () => {
  const ctrl = sideChat.createController(memoryStorage());
  const wire = [
    "H\t1\toverview\tnear\t\t0\t0",
    "D\t1\t@铁牛 ",
    "S\t10\tannouncement",
    "P\ttext\t【世界Boss】刷新于 ",
    "P\tplace\t武当山 10,15\t武当山\t1280\t960",
    "P\ttext\t！",
  ].join("\n");

  assert.equal(ctrl.applySnapshot(wire), true);
  const st = ctrl.getState();
  assert.equal(st.system_lines.length, 1);
  assert.equal(st.system_lines[0].kind, "announcement");
  assert.deepEqual(st.system_lines[0].parts, [
    { k: "text", t: "【世界Boss】刷新于 " },
    { k: "place", t: "武当山 10,15", map: "武当山", x: 1280, y: 960 },
    { k: "text", t: "！" },
  ]);

  // First sync consumes rev 1; a subsequent snapshot at the same rev must not overwrite user typing.
  assert.deepEqual(ctrl.takeDraftSync(), { text: "@铁牛 ", rev: 1 });
  assert.equal(ctrl.applySnapshot("H\t1\toverview\tnear\t\t0\t0\nD\t1\t@铁牛 "), true);
  assert.equal(ctrl.takeDraftSync(), null);

  // Advancing rev to 2 (e.g. clicking 位置) triggers sync again.
  assert.equal(ctrl.applySnapshot("H\t1\toverview\tnear\t\t0\t0\nD\t2\t@铁牛 [杭州城 (1280, 640)]"), true);
  assert.deepEqual(ctrl.takeDraftSync(), { text: "@铁牛 [杭州城 (1280, 640)]", rev: 2 });
});

test("tolerates throwing storage without crashing controller creation or updates", () => {
  const brokenStorage = {
    getItem() { throw new Error("SecurityError"); },
    setItem() { throw new Error("QuotaExceededError"); },
  };
  const ctrl = sideChat.createController(brokenStorage);
  ctrl.setCollapsed(true);
  ctrl.setWidth(300);
  ctrl.setSplit(0.5);
  assert.equal(ctrl.isCollapsed(), true);
  assert.equal(ctrl.getWidth(), 300);
  assert.equal(ctrl.getSplit(), 0.5);
});
