"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { installPageHooks, nonBlackShare, pageQuery, HANG_REPORT_MS } = require("./page_hooks");

function fakeWindow() {
  const handlers = {};
  return {
    handlers,
    webContents: { on: (name, handler) => (handlers[name] = handler) },
    isDestroyed: () => false,
  };
}

function fakeReporter() {
  return {
    reports: [],
    markers: [],
    cards: [],
    observeMarker(line) {
      this.markers.push(line);
    },
    observeCard(line) {
      this.cards.push(line);
    },
    async report(kind, message, options) {
      this.reports.push({ kind, message, options });
      return true;
    },
  };
}

function hooked() {
  const window = fakeWindow();
  const reporter = fakeReporter();
  const pending = [];
  const timers = { setTimeout: (fn, ms) => (pending.push({ fn, ms }), pending.length), clearTimeout: (id) => (pending[id - 1].fn = null) };
  installPageHooks(window, { env: {}, log: () => {}, record: () => {}, reporter, timers });
  return { handlers: window.handlers, reporter, pending };
}

test("a crashed game page is reported, a normal exit is not", () => {
  // Arrange
  const { handlers, reporter } = hooked();

  // Act
  handlers["render-process-gone"]({}, { reason: "killed", exitCode: 0 });
  handlers["render-process-gone"]({}, { reason: "crashed", exitCode: 11 });

  // Assert
  assert.equal(reporter.reports.length, 1);
  assert.equal(reporter.reports[0].kind, "renderer");
  assert.deepEqual(reporter.reports[0].options.extra, { reason: "crashed", exit_code: 11 });
});

test("a hang is reported only when the page stays unresponsive", () => {
  // Arrange
  const { handlers, reporter, pending } = hooked();

  // Act
  handlers.unresponsive();
  handlers.responsive();
  handlers.unresponsive();
  for (const timer of pending) if (timer.fn) timer.fn();

  // Assert
  assert.equal(pending[0].ms, HANG_REPORT_MS);
  assert.deepEqual(reporter.reports.map((report) => report.kind), ["hang"]);
});

test("page console lines reach the reporter's 发送错误报告 marker check", () => {
  // Arrange
  const { handlers, reporter } = hooked();

  // Act
  handlers["console-message"]({ level: "info", message: "[observe] error reports off" });

  // Assert
  assert.deepEqual(reporter.markers, ["[observe] error reports off"]);
});

test("a black capture has no lit pixels and a dimmed world does", () => {
  // Arrange
  const black = Buffer.alloc(4 * 4, 0);
  const dimmed = Buffer.from([0, 0, 0, 255, 40, 60, 30, 255, 0, 0, 0, 255, 90, 80, 70, 255]);

  // Act
  const shares = [nonBlackShare(black), nonBlackShare(dimmed)];

  // Assert
  assert.deepEqual(shares, [0, 0.5]);
});

test("the socket-drop check opens a debug-simulation page", () => {
  // Arrange
  const env = { XLQY_TEST_DROP_SOCKET: "1" };

  // Act
  const query = pageQuery(env);

  // Assert
  assert.deepEqual(query, { "debug-simulation": "1" });
  assert.deepEqual(pageQuery({}), {});
});

test("a crash and an unusable picture pack are noted for the launcher", () => {
  // Arrange
  const window = fakeWindow();
  const faults = [];
  installPageHooks(window, { env: {}, log: () => {}, record: () => {}, fault: (word) => faults.push(word) });
  const say = (message) => window.handlers["console-message"]({ level: "info", message });

  // Act
  say("[assets] pack xsf/enemies/sheets/abc1.xsp unusable: single files instead");
  say("[assets] XSB packs: 5568 files in 279 packs");
  say("[chat] [assets] pack a unusable");
  window.handlers["render-process-gone"]({}, { reason: "clean-exit", exitCode: 0 });
  window.handlers["render-process-gone"]({}, { reason: "oom", exitCode: 1 });

  // Assert
  assert.deepEqual(faults, ["picture", "crashed"]);
});
