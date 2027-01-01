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

function mockContainer() {
  const children = [];
  return {
    children,
    get firstChild() {
      return children.length > 0 ? children[0] : null;
    },
    set textContent(v) {
      if (v === "") children.length = 0;
    },
    appendChild(node) {
      children.push(node);
      return node;
    },
    removeChild(node) {
      const idx = children.indexOf(node);
      if (idx >= 0) children.splice(idx, 1);
      return node;
    },
  };
}

test("incremental DOM append preserves existing DOM node identity across appends and cap trimming", () => {
  const container = mockContainer();
  const tracker = sideChat.createLineTracker();
  let builtCount = 0;
  const buildRow = (line) => ({ id: ++builtCount, serial: line.serial });

  // Initial render: serials 1, 2
  const first = sideChat.syncLineList(
    container,
    [{ serial: 1 }, { serial: 2 }],
    tracker,
    "1|overview|zh",
    buildRow
  );
  assert.equal(first.rebuilt, true);
  assert.equal(container.children.length, 2);
  const node1Before = container.children[0];
  const node2Before = container.children[1];

  // Appending serial 3 keeps exact same DOM nodes for 1 and 2 (selection preserved).
  const appended = sideChat.syncLineList(
    container,
    [{ serial: 1 }, { serial: 2 }, { serial: 3 }],
    tracker,
    "1|overview|zh",
    buildRow
  );
  assert.equal(appended.rebuilt, false);
  assert.equal(appended.removed, 0);
  assert.equal(appended.appended, 1);
  assert.equal(container.children.length, 3);
  assert.equal(container.children[0], node1Before);
  assert.equal(container.children[1], node2Before);
  const node3Before = container.children[2];

  // Sliding capped window [2, 3, 4]: trims node 1 from top, keeps nodes 2 and 3 identical.
  const trimmed = sideChat.syncLineList(
    container,
    [{ serial: 2 }, { serial: 3 }, { serial: 4 }],
    tracker,
    "1|overview|zh",
    buildRow
  );
  assert.equal(trimmed.rebuilt, false);
  assert.equal(trimmed.removed, 1);
  assert.equal(trimmed.appended, 1);
  assert.equal(container.children.length, 3);
  assert.equal(container.children[0], node2Before);
  assert.equal(container.children[1], node3Before);
  assert.equal(container.children[2].serial, 4);

  // Switching tab / filter / cleared watermark forces a clean rebuild.
  const tabSwitch = sideChat.syncLineList(
    container,
    [{ serial: 2 }, { serial: 3 }, { serial: 4 }],
    tracker,
    "1|world|zh",
    buildRow
  );
  assert.equal(tabSwitch.rebuilt, true);
  assert.notEqual(container.children[0], node2Before);

  // Serial reset (e.g., relogin) also forces a clean rebuild.
  const reset = sideChat.syncLineList(
    container,
    [{ serial: 1 }],
    tracker,
    "1|world|zh",
    buildRow
  );
  assert.equal(reset.rebuilt, true);
  assert.equal(container.children.length, 1);
  assert.equal(container.children[0].serial, 1);
});

test("parses L locale/watermark line and switches all side-panel UI labels cleanly between zh and en", () => {
  const ctrl = sideChat.createController(memoryStorage());
  ctrl.applySnapshot("H\t1\toverview\tnear\t\t3\t0\nD\t0\t\nL\ten\t99\n");
  assert.equal(ctrl.getState().locale, "en");
  assert.equal(ctrl.getState().system_cleared, 99);

  ctrl.applySnapshot("H\t1\toverview\tnear\t\t0\t0\nD\t0\t\nL\tzh\t100\n");
  assert.equal(ctrl.getState().locale, "zh");
  assert.equal(ctrl.getState().system_cleared, 100);

  const attrs = new Map();
  const makeEl = () => ({
    textContent: "",
    title: "",
    placeholder: "",
    attrs: new Map(),
    setAttribute(k, v) {
      this.attrs.set(k, v);
    },
  });
  const channelOptions = ["world", "map", "near", "team", "guild", "private"].map((v) => ({
    value: v,
    textContent: "",
  }));
  const els = {
    panel: { setAttribute: (k, v) => attrs.set(k, v) },
    resizeGrip: makeEl(),
    collapseBtn: makeEl(),
    splitter: makeEl(),
    sysTitle: makeEl(),
    sysShortBtn: makeEl(),
    sysFilterBtn: makeEl(),
    sysClearBtn: makeEl(),
    channelSel: {
      options: channelOptions,
      attrs: new Map(),
      setAttribute(k, v) {
        this.attrs.set(k, v);
      },
    },
    targetInput: makeEl(),
    draftInput: makeEl(),
    posBtn: makeEl(),
    sendBtn: makeEl(),
    expandTab: makeEl(),
  };

  const en = sideChat.applyLocaleLabels(els, "en", 3);
  assert.equal(attrs.get("aria-label"), "Chat & System");
  assert.equal(els.sysTitle.textContent, "System");
  assert.equal(els.sysShortBtn.textContent, "Brief");
  assert.equal(els.sysFilterBtn.textContent, "Filter");
  assert.equal(els.sysClearBtn.textContent, "Clear");
  assert.equal(els.posBtn.textContent, "Pos");
  assert.equal(els.sendBtn.textContent, "Send");
  assert.equal(els.collapseBtn.textContent, "Hide");
  assert.equal(els.collapseBtn.title, "Collapse side panel");
  assert.equal(els.expandTab.textContent, "Chat(3)");
  assert.equal(els.expandTab.title, "Expand side panel");
  assert.equal(els.draftInput.placeholder, "Type message (Enter to send, Esc for game)");
  assert.equal(els.targetInput.placeholder, "Whisper target");
  assert.equal(channelOptions[0].textContent, "World");
  assert.equal(channelOptions[5].textContent, "Whisper");
  assert.equal(en.tabs.overview, "All");
  assert.equal(en.systemKinds.gain, "EXP & Gold");

  const zh = sideChat.applyLocaleLabels(els, "zh", 0);
  assert.equal(attrs.get("aria-label"), "聊天与系统栏");
  assert.equal(els.sysTitle.textContent, "系统消息");
  assert.equal(els.sysShortBtn.textContent, "精简");
  assert.equal(els.sysFilterBtn.textContent, "过滤");
  assert.equal(els.sysClearBtn.textContent, "清空");
  assert.equal(els.posBtn.textContent, "位置");
  assert.equal(els.sendBtn.textContent, "发送");
  assert.equal(els.collapseBtn.textContent, "收起");
  assert.equal(els.collapseBtn.title, "收起外置栏");
  assert.equal(els.expandTab.textContent, "聊天");
  assert.equal(els.expandTab.title, "展开外置栏");
  assert.equal(els.draftInput.placeholder, "输入聊天内容（Enter发送，Esc返回游戏）");
  assert.equal(channelOptions[0].textContent, "世界");
  assert.equal(channelOptions[5].textContent, "私聊");
  assert.equal(zh.tabs.overview, "综合");
  assert.equal(zh.systemKinds.gain, "经验和金钱");
  assert.equal(zh.systemKinds.celebration, "他人喜报");
  assert.equal(en.systemKinds.celebration, "Broadcasts");
  assert.deepEqual(zh.systemPresets, { all: "全部", compact: "精简", important: "仅重要" });
  assert.deepEqual(en.systemPresets, { all: "All", compact: "Compact", important: "Important" });
});

test("supports 3 system filter presets, celebration kind toggle, and distinct kind colors", () => {
  const ctrl = sideChat.createController(memoryStorage());
  const wire = [
    "H\t1\toverview\tnear\t\t0\t1\tcompact",
    "D\t0\t",
    "F\tgain\t经验和金钱\t0",
    "F\tcelebration\t他人喜报\t0",
    "S\t20\tannouncement",
    "P\ttext\t服务器将在5分钟后更新",
    "S\t21\tcelebration",
    "P\ttext\t恭喜『甲』兑换获得神兵",
  ].join("\n");

  assert.equal(ctrl.applySnapshot(wire), true);
  const st = ctrl.getState();
  assert.equal(st.system_preset, "compact");
  assert.equal(st.system_short, true);
  assert.deepEqual(st.system_filters[1], { id: "celebration", label: "他人喜报", enabled: false });
  assert.equal(st.system_lines[1].kind, "celebration");

  ctrl.enqueue({ type: "system_preset", preset: "all" });
  ctrl.enqueue({ type: "system_preset", preset: "important" });
  ctrl.enqueue({ type: "system_kind", kind: "celebration" });
  assert.deepEqual(ctrl.drainActions().split("\n"), [
    "system_preset\tall",
    "system_preset\timportant",
    "system_kind\tcelebration",
  ]);

  const kinds = ["announcement", "other", "refusal", "loot", "celebration", "gain", "assistant", "social"];
  const colors = kinds.map((k) => sideChat.systemKindColor(k));
  assert.equal(new Set(colors).size, kinds.length);
  assert.notEqual(sideChat.systemKindColor("announcement"), sideChat.systemKindColor("celebration"));
});

function resizeHarness(width, height) {
  const ctrl = sideChat.createController(memoryStorage());
  ctrl.applySnapshot("H\t1\tworld\tnear\t\t0\t0");
  const layout = () => ctrl.computeLayout(width, height, false);
  layout();
  const host = new EventTarget();
  const grip = new EventTarget();
  const classes = new Set();
  grip.classList = { add: (v) => classes.add(v), remove: (v) => classes.delete(v) };
  sideChat.bindResizeGrip(grip, host, ctrl, layout);
  function fire(target, type, props = {}) {
    target.dispatchEvent(Object.assign(new Event(type), { button: 0, pointerId: 1, ...props }));
  }
  return { ctrl, layout, classes,
    press: (x) => fire(grip, "pointerdown", { clientX: x }),
    move: (x, pointerId = 1) => fire(host, "pointermove", { clientX: x, pointerId }),
    end: (type) => fire(host, type),
    key: (key) => fire(grip, "keydown", { key }),
    reset: () => fire(grip, "dblclick"),
  };
}

test("centered edge follows the pointer and releases on up, cancel and blur", () => {
  for (const event of ["pointerup", "pointercancel", "blur"]) {
    const h = resizeHarness(1920, 1080);
    const left = () => (1920 + h.layout().gameWidth - h.ctrl.panelWidth()) / 2;
    const start = left();
    h.press(start);
    h.move(start - 80, 2);
    assert.equal(left(), start);
    h.move(start - 40);
    assert.equal(left(), start - 40);
    h.move(start - 300);
    assert.equal(h.ctrl.panelWidth(), 480);
    h.end(event);
    assert.equal(h.classes.size, 0);
    h.move(start + 40);
    assert.equal(h.ctrl.panelWidth(), 480);
    h.reset();
    assert.equal(h.ctrl.panelWidth(), 320);
  }
});

test("at the visibility threshold the grip can narrow without shrinking the game", () => {
  const h = resizeHarness(1224, 768);
  assert.equal(h.ctrl.panelWidth(), 200);
  h.press(1024);
  h.move(990);
  assert.equal(h.ctrl.getWidth(), 320);
  h.move(1034);
  assert.equal(h.ctrl.panelWidth(), 180);
  h.end("pointerup");
  h.key("Home");
  assert.equal(h.ctrl.panelWidth(), 168);
  h.key("ArrowLeft");
  assert.equal(h.ctrl.panelWidth(), 184);
  h.key("ArrowRight");
  assert.equal(h.ctrl.panelWidth(), 168);
  h.key("End");
  assert.equal(h.ctrl.panelWidth(), 200);
  h.key("Enter");
  assert.equal(h.ctrl.getWidth(), 320);
  assert.equal(h.layout().gameWidth, 1024);
  assert.equal(h.ctrl.computeLayout(1223, 768, false).open, false);
  assert.equal(h.ctrl.isOpen(), false);
});

test("chat and system remember independent follow choices through reflow and reopen", () => {
  function list() {
    const el = {
      clientHeight: 200, scrollHeight: 500, scrollTop: 0,
      addEventListener(type, listener) { this[type] = listener; },
    };
    el.restore = sideChat.listFollower(el);
    el.restore();
    el.scroll();
    return el;
  }
  const chat = list(), system = list();
  system.scrollTop = 100;
  system.scroll();
  for (const el of [chat, system]) {
    el.scrollHeight += 250; // narrower panel wraps the same lines
    el.clientHeight = 150;
    el.restore();
  }
  assert.equal(chat.scrollTop, 600);
  assert.equal(system.scrollTop, 100);
  for (const el of [chat, system]) {
    el.clientHeight = el.scrollHeight = el.scrollTop = 0;
    el.scroll();
    el.restore();
    el.clientHeight = 200;
    el.scrollHeight = 1100; // more lines arrived while closed
    el.restore();
  }
  assert.equal(chat.scrollTop, 900);
  assert.equal(system.scrollTop, 100);
  system.scrollTop = 895;
  system.scroll();
  system.scrollHeight += 60;
  system.restore();
  assert.equal(system.scrollTop, 960);
});
