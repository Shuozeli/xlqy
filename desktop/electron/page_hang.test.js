"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { ASK_AFTER_MS, ASK_AGAIN_MS, HangWatch } = require("./page_hang");

/** A watch whose timers fire by hand; `answers` are the player's, in turn. */
function watching(answers = []) {
  const pending = [];
  const seen = { asked: 0, reopened: 0, signals: [] };
  const watch = new HangWatch({
    ask: (signal) => {
      seen.asked += 1;
      seen.signals.push(signal);
      return answers.length ? Promise.resolve(answers.shift()) : new Promise(() => {});
    },
    reopen: () => (seen.reopened += 1),
    timers: {
      setTimeout: (action, delay) => pending.push({ action, delay }),
      clearTimeout: (id) => (pending[id - 1].action = null),
    },
  });
  const fire = async () => {
    const timer = pending.at(-1);
    if (timer.action) await timer.action();
  };
  return { watch, seen, pending, fire };
}

test("a short stop asks nothing", async () => {
  // Arrange
  const { watch, seen, fire, pending } = watching();

  // Act
  watch.unresponsive();
  watch.over();
  await fire();

  // Assert
  assert.equal(pending[0].delay, ASK_AFTER_MS);
  assert.equal(seen.asked, 0);
});

test("the player may open the game again", async () => {
  // Arrange
  const { watch, seen, fire } = watching([true]);

  // Act
  watch.unresponsive();
  await fire();

  // Assert
  assert.deepEqual([seen.asked, seen.reopened], [1, 1]);
});

test("after 「继续等」 the question comes back later", async () => {
  // Arrange
  const { watch, seen, fire, pending } = watching([false, false]);

  // Act
  watch.unresponsive();
  await fire();
  await fire();

  // Assert
  assert.equal(pending[1].delay, ASK_AGAIN_MS);
  assert.deepEqual([seen.asked, seen.reopened], [2, 0]);
});

test("the question goes away when the page answers again", async () => {
  // Arrange
  const { watch, seen, fire } = watching();
  watch.unresponsive();
  void fire();

  // Act
  watch.over();

  // Assert
  assert.equal(seen.signals[0].aborted, true);
  assert.equal(seen.reopened, 0);
});

test("a page that hangs once more while the question is open asks once", async () => {
  // Arrange
  const { watch, seen, fire, pending } = watching();
  watch.unresponsive();
  void fire();

  // Act
  watch.unresponsive();

  // Assert
  assert.deepEqual([seen.asked, pending.length], [1, 1]);
});
