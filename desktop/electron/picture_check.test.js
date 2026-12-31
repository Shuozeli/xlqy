"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { FLAT_MS, LOOK_MS, PictureCheck, flatColour, gameArea, strips } = require("./picture_check");

const LOOKS = FLAT_MS / LOOK_MS + 1;
const BLACK = Uint8Array.from([0, 0, 0, 255, 1, 0, 2, 255]);
const GAME = Uint8Array.from([0, 0, 0, 255, 90, 40, 20, 255]);

/** A check of a window that shows `picture(rect)`; `answers` are the player's. */
function checking(picture, { answers = [], size = () => ({ width: 1024, height: 768 }) } = {}) {
  let now = 0;
  const seen = { rects: [], found: [], signals: [], reopened: 0 };
  const check = new PictureCheck({
    size,
    look: async (rect) => {
      seen.rects.push(rect);
      return picture(rect, now);
    },
    found: (what) => seen.found.push(what),
    ask: (signal) => {
      seen.signals.push(signal);
      return answers.length ? Promise.resolve(answers.shift()) : new Promise(() => {});
    },
    reopen: () => (seen.reopened += 1),
    now: () => now,
  });
  const looks = async (count) => {
    for (let i = 0; i < count; i += 1) {
      await check.check();
      now += LOOK_MS;
    }
  };
  return { check, seen, looks };
}

test("the game's field is the 4:3 middle of the window", () => {
  // Arrange
  const sizes = [
    { width: 1024, height: 768 },
    { width: 2000, height: 768 },
    { width: 400, height: 1000 },
  ];

  // Act
  const areas = sizes.map(gameArea);

  // Assert
  assert.deepEqual(areas, [
    { x: 20, y: 15, width: 983, height: 737 },
    { x: 508, y: 15, width: 983, height: 737 },
    { x: 8, y: 356, width: 384, height: 288 },
  ]);
});

test("gameArea excludes the optional right side chat panel width", () => {
  const area = gameArea({ width: 1920, height: 1080, sideWidth: 360 });
  assert.equal(area.width, Math.floor(1440 * 0.96));
  assert.equal(area.height, Math.floor(1080 * 0.96));
  assert.equal(area.x, Math.round((1560 - 1440 * 0.96) / 2));
});

test("one colour with small steps is flat, a picture is not", () => {
  // Arrange
  const pictures = [BLACK, GAME, new Uint8Array(0)];

  // Act
  const colours = pictures.map((pixels) => flatColour(pixels));

  // Assert
  assert.deepEqual(colours, [[0, 0, 0], null, null]);
});

test("a flat window is reported once after a minute and may be opened again", async () => {
  // Arrange
  const { seen, looks } = checking(() => BLACK, { answers: [true] });

  // Act
  await looks(LOOKS + 5);

  // Assert
  assert.deepEqual(seen.found, [{ colour: "rgb(0, 0, 0)", seconds: FLAT_MS / 1000 }]);
  assert.equal(seen.reopened, 1);
});

test("before a minute has gone by nobody is asked", async () => {
  // Arrange
  const { seen, looks } = checking(() => BLACK);

  // Act
  await looks(LOOKS - 1);

  // Assert
  assert.deepEqual([seen.found.length, seen.signals.length], [0, 0]);
});

test("a picture in between starts the minute anew", async () => {
  // Arrange
  const { seen, looks } = checking((_rect, now) => (now === 3 * LOOK_MS ? GAME : BLACK));

  // Act
  await looks(LOOKS + 2);

  // Assert
  assert.equal(seen.found.length, 0);
});

test("two strips of different colours are a picture", async () => {
  // Arrange
  const { seen, looks } = checking((rect) => (rect.width > rect.height ? BLACK : Uint8Array.from([9, 9, 9, 255])));

  // Act
  await looks(LOOKS + 2);

  // Assert
  assert.equal(seen.found.length, 0);
});

test("a picture beside the strips counts", async () => {
  // Arrange
  const area = gameArea({ width: 1024, height: 768 });
  const { seen, looks } = checking((rect) => (rect.width === area.width && rect.height === area.height ? GAME : BLACK));

  // Act
  await looks(LOOKS + 2);

  // Assert
  assert.equal(seen.found.length, 0);
  assert.ok(seen.rects.some((rect) => rect.height === area.height && rect.width === area.width));
});

test("a minimised window is not looked at", async () => {
  // Arrange
  const { seen, looks } = checking(() => BLACK, { size: () => null });

  // Act
  await looks(LOOKS + 2);

  // Assert
  assert.deepEqual([seen.rects.length, seen.found.length], [0, 0]);
});

test("the question goes away when the picture is back", async () => {
  // Arrange
  const back = (LOOKS + 1) * LOOK_MS;
  const { seen, looks } = checking((_rect, now) => (now >= back ? GAME : BLACK));

  // Act
  await looks(LOOKS + 3);

  // Assert
  assert.equal(seen.signals[0].aborted, true);
  assert.equal(seen.reopened, 0);
});

test("only the strips are read while the game shows a picture", async () => {
  // Arrange
  const { seen, looks } = checking(() => GAME);

  // Act
  await looks(LOOKS + 2);

  // Assert
  const [across] = strips(gameArea({ width: 1024, height: 768 }));
  assert.ok(seen.rects.every((rect) => rect.height === across.height));
});
