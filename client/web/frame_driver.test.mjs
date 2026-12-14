// Tests of the frame driver (client/web/frame_driver.js):
//   node --test client/web/frame_driver.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";

import { createFrameDriver, HIDDEN_TICK_MS } from "./frame_driver.js";

/** A window with a manual clock, 60 Hz refreshes and timers. */
function fakeWindow() {
  let now = 1000;
  let nextId = 1;
  const rafs = new Map();
  const timers = new Map();
  return {
    performance: { now: () => now },
    requestAnimationFrame(callback) {
      rafs.set(nextId, callback);
      return nextId++;
    },
    cancelAnimationFrame: (id) => rafs.delete(id),
    setTimeout(callback, ms) {
      timers.set(nextId, [now + ms, callback]);
      return nextId++;
    },
    clearTimeout: (id) => timers.delete(id),
    pendingRefreshes: () => rafs.size,
    pendingTimers: () => timers.size,
    /** One display refresh. */
    refresh() {
      now += 1000 / 60;
      const due = [...rafs.values()];
      rafs.clear();
      for (const callback of due) callback(now);
    },
    /** Let `ms` pass; timers run `late` ms after they are due. */
    advance(ms, late = 0) {
      const end = now + ms;
      for (;;) {
        const next = [...timers].sort((a, b) => a[1][0] - b[1][0])[0];
        if (!next || next[1][0] + late > end) break;
        timers.delete(next[0]);
        now = Math.max(now, next[1][0] + late);
        next[1][1]();
      }
      now = end;
    },
  };
}

/** A game loop like winit's: every frame asks for the next one. */
function gameLoop(win) {
  const loop = { frames: 0 };
  const frame = () => {
    loop.frames += 1;
    win.requestAnimationFrame(frame);
  };
  win.requestAnimationFrame(frame);
  return loop;
}

test("a visible window runs one frame per 60 Hz refresh", () => {
  // Arrange
  const win = fakeWindow();
  createFrameDriver(win);
  const loop = gameLoop(win);

  // Act
  for (let i = 0; i < 60; i += 1) win.refresh();

  // Assert
  assert.equal(loop.frames, 60);
  assert.equal(win.pendingTimers(), 0);
});

test("a 30 cap runs every second refresh", () => {
  // Arrange
  const win = fakeWindow();
  const driver = createFrameDriver(win);
  driver.setFrameCap(30);
  const loop = gameLoop(win);

  // Act
  for (let i = 0; i < 60; i += 1) win.refresh();

  // Assert
  assert.equal(loop.frames, 30);
});

test("a hidden window ticks every 40 ms and requests no refresh", () => {
  // Arrange
  const win = fakeWindow();
  const driver = createFrameDriver(win);
  const loop = gameLoop(win);
  win.refresh();
  loop.frames = 0;

  // Act
  driver.setHidden(true);
  win.advance(1000);

  // Assert
  assert.equal(loop.frames, 1000 / HIDDEN_TICK_MS);
  assert.equal(win.pendingRefreshes(), 0);
});

test("late timers do not slow the hidden ticks down", () => {
  // Arrange
  const win = fakeWindow();
  const driver = createFrameDriver(win);
  const loop = gameLoop(win);

  // Act
  driver.setHidden(true);
  win.advance(10_000, 12);

  // Assert
  assert.ok(loop.frames >= 249, `${loop.frames} ticks in 10 s`);
});

test("ticks missed in a long stall are dropped", () => {
  // Arrange
  const win = fakeWindow();
  const driver = createFrameDriver(win);
  const loop = gameLoop(win);
  driver.setHidden(true);

  // Act
  win.advance(5000, 4900);
  const during = loop.frames;
  win.advance(400);

  // Assert
  assert.equal(during, 1);
  assert.ok(loop.frames <= during + 11, `${loop.frames} ticks`);
});

test("a window shown again draws on the next refresh and stops the timer", () => {
  // Arrange
  const win = fakeWindow();
  const driver = createFrameDriver(win);
  driver.setFrameCap(30);
  const loop = gameLoop(win);
  driver.setHidden(true);
  win.advance(1000);
  loop.frames = 0;

  // Act
  driver.setHidden(false);
  win.refresh();

  // Assert
  assert.equal(loop.frames, 1);
  assert.equal(win.pendingTimers(), 0);
});

test("a cancelled frame does not run, hidden or not", () => {
  // Arrange
  const win = fakeWindow();
  const driver = createFrameDriver(win);
  let ran = 0;
  driver.setHidden(true);
  const id = win.requestAnimationFrame(() => {
    ran += 1;
  });

  // Act
  win.cancelAnimationFrame(id);
  win.advance(200);

  // Assert
  assert.equal(ran, 0);
});

test("repeating the same state keeps the armed tick", () => {
  // Arrange
  const win = fakeWindow();
  const driver = createFrameDriver(win);
  const loop = gameLoop(win);
  driver.setHidden(true);

  // Act
  for (let i = 0; i < 10; i += 1) {
    win.advance(30);
    driver.setHidden(true);
  }

  // Assert
  assert.equal(loop.frames, 7);
});
