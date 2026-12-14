// Unit tests for window_hidden.js and the preload's onWindowHidden:
// `pnpm test` (node --test).
"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { EventEmitter } = require("node:events");
const { HIDDEN_CHANNEL, reportWindowHidden, windowHidden } = require("./window_hidden");
const preload = require("./preload");

/** A BrowserWindow stand-in whose state the tests set. */
function fakeWindow({ minimized = false, visible = true, muted = false } = {}) {
  const window = new EventEmitter();
  Object.assign(window, { minimized, visible, muted, sent: [] });
  window.isMinimized = () => window.minimized;
  window.isVisible = () => window.visible;
  window.isDestroyed = () => false;
  window.webContents = {
    send: (channel, value) => window.sent.push([channel, value]),
    isAudioMuted: () => window.muted,
    setAudioMuted: (value) => (window.muted = value),
  };
  window.change = (event, state) => {
    Object.assign(window, state);
    window.emit(event);
  };
  return window;
}

function fakeIpc() {
  const handlers = new Map();
  return { handlers, handle: (channel, handler) => handlers.set(channel, handler) };
}

const WINDOWS = { platform: "win32" };
const MAC = { platform: "darwin" };

test("a minimised window is hidden on every platform", () => {
  // Arrange
  const window = fakeWindow({ minimized: true });

  // Act
  const answers = [WINDOWS, MAC, { ...MAC, neverShown: true }].map((options) => windowHidden(window, options));

  // Assert
  assert.deepEqual(answers, [true, true, true]);
});

test("a covered macOS window is not hidden, a hidden app is", () => {
  // Arrange: macOS reports an occluded window as not visible.
  const window = fakeWindow({ visible: false });

  // Act
  const covered = windowHidden(window, MAC);
  const hiddenApp = windowHidden(window, { ...MAC, appHidden: () => true });

  // Assert
  assert.deepEqual([covered, hiddenApp], [false, true]);
});

test("an automated check's window that is never shown keeps drawing", () => {
  // Arrange
  const window = fakeWindow({ visible: false });

  // Act
  const hidden = windowHidden(window, { ...WINDOWS, neverShown: true });

  // Assert
  assert.equal(hidden, false);
});

test("the page hears each change once", () => {
  // Arrange
  const window = fakeWindow();
  reportWindowHidden(window, fakeIpc(), WINDOWS);

  // Act
  window.change("minimize", { minimized: true });
  window.change("hide", {});
  window.change("restore", { minimized: false });
  window.change("show", {});
  window.change("focus", {});

  // Assert
  assert.deepEqual(window.sent, [
    [HIDDEN_CHANNEL, true],
    [HIDDEN_CHANNEL, false],
  ]);
});

test("losing the focus tells the page nothing", () => {
  // Arrange
  const window = fakeWindow();
  reportWindowHidden(window, fakeIpc(), WINDOWS);

  // Act
  window.change("blur", {});

  // Assert
  assert.deepEqual(window.sent, []);
});

test("the page is muted while hidden and back as it was afterwards", () => {
  // Arrange
  const playing = fakeWindow();
  const muted = fakeWindow({ muted: true });
  for (const window of [playing, muted]) reportWindowHidden(window, fakeIpc(), WINDOWS);

  // Act
  const during = [playing, muted].map((window) => (window.change("minimize", { minimized: true }), window.muted));
  const after = [playing, muted].map((window) => (window.change("restore", { minimized: false }), window.muted));

  // Assert
  assert.deepEqual(during, [true, true]);
  assert.deepEqual(after, [false, true]);
});

test("a window that starts minimised is silent and says so when asked", () => {
  // Arrange
  const window = fakeWindow({ minimized: true });
  const ipc = fakeIpc();

  // Act
  reportWindowHidden(window, ipc, WINDOWS);

  // Assert
  const ask = ipc.handlers.get(HIDDEN_CHANNEL);
  assert.equal(window.muted, true);
  assert.equal(ask({ sender: window.webContents }), true);
  assert.equal(ask({ sender: {} }), false);
});

test("the page's question finds a change no event announced", () => {
  // Arrange
  const window = fakeWindow();
  const ipc = fakeIpc();
  reportWindowHidden(window, ipc, WINDOWS);
  window.minimized = true;

  // Act
  const answer = ipc.handlers.get(HIDDEN_CHANNEL)({ sender: window.webContents });

  // Assert
  assert.equal(answer, true);
  assert.equal(window.muted, true);
});

test("the preload reports the state at once and then every change", async () => {
  // Arrange
  let change;
  const heard = [];
  const bridge = preload.makeBridge(async () => true, () => 0, (_channel, callback) => (change = callback));

  // Act
  bridge.onWindowHidden((hidden) => heard.push(hidden));
  await new Promise((resolve) => setImmediate(resolve));
  change(false);

  // Assert
  assert.equal(preload.HIDDEN_CHANNEL, HIDDEN_CHANNEL);
  assert.deepEqual(heard, [true, false]);
});

test("a change that overtakes the first answer wins", async () => {
  // Arrange
  let change;
  let answer;
  const heard = [];
  const invoke = () => new Promise((resolve) => (answer = resolve));
  const bridge = preload.makeBridge(invoke, () => 0, (_channel, callback) => (change = callback));

  // Act
  bridge.onWindowHidden((hidden) => heard.push(hidden));
  change(false);
  answer(true);
  await new Promise((resolve) => setImmediate(resolve));

  // Assert
  assert.deepEqual(heard, [false]);
});
