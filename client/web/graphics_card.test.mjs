// Tests of the graphics card log line (client/web/graphics_card.js):
//   node --test client/web/graphics_card.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { cardOf, install } = require("./graphics_card.js");

const context = (card) => ({
  RENDERER: 1,
  getExtension: (name) => (name === "WEBGL_debug_renderer_info" && card ? { UNMASKED_RENDERER_WEBGL: 2 } : null),
  getParameter: (key) => (key === 2 ? card : "WebKit WebGL"),
});

/** A canvas class whose native getContext answers with `answer(type, options)`. */
function canvasClass(answer) {
  const calls = [];
  class Canvas {
    constructor(id = "") {
      this.id = id;
      this.listeners = {};
    }
    addEventListener(name, listener) {
      this.listeners[name] = listener;
    }
    getContext(type, options) {
      calls.push([type, options]);
      return answer(type, options);
    }
  }
  return { Canvas, calls };
}

test("every context is asked for exactly as the caller wrote it", () => {
  // Arrange
  const { Canvas, calls } = canvasClass(() => context("RTX"));
  install(Canvas, { log: () => {} });
  const canvas = new Canvas("game");

  // Act
  canvas.getContext("webgl2", { antialias: false });
  canvas.getContext("2d", { willReadFrequently: true });

  // Assert
  assert.deepEqual(calls, [["webgl2", { antialias: false }], ["2d", { willReadFrequently: true }]]);
});

test("the game canvas' card is logged once, a probe's is not", () => {
  // Arrange
  const { Canvas } = canvasClass(() => context("ANGLE (NVIDIA, RTX 3060)"));
  const lines = [];
  install(Canvas, { log: (line) => lines.push(line) });
  const game = new Canvas("game");

  // Act
  new Canvas().getContext("webgl2");
  game.getContext("webgl2");
  game.getContext("webgl2");

  // Assert
  assert.deepEqual(lines, ["[gpu] card: ANGLE (NVIDIA, RTX 3060)"]);
});

test("the game canvas without a context says so, a probe's does not", () => {
  // Arrange
  const { Canvas } = canvasClass(() => null);
  const lines = [];
  const page = {};
  install(Canvas, { log: (line) => lines.push(line), page });

  // Act
  new Canvas().getContext("webgl2");
  new Canvas("game").getContext("2d");
  const got = new Canvas("game").getContext("webgl2");

  // Assert
  assert.equal(got, null);
  assert.deepEqual(lines, ["[gpu] no context"]);
  assert.equal(page.xlqyNoGraphics, true);
});

test("a context the game loses later is logged", () => {
  // Arrange
  const { Canvas } = canvasClass(() => context("RTX"));
  const lines = [];
  const page = {};
  install(Canvas, { log: (line) => lines.push(line), page });
  const game = new Canvas("game");
  game.getContext("webgl2");

  // Act
  game.listeners.webglcontextlost();

  // Assert
  assert.deepEqual(lines, ["[gpu] card: RTX", "[gpu] context lost"]);
  assert.equal(page.xlqyNoGraphics, true);
});

test("drawing without a graphics card is named as such", () => {
  // Arrange
  const { Canvas } = canvasClass(() => context("ANGLE (Google, Vulkan (SwiftShader Device))"));
  const lines = [];
  install(Canvas, { log: (line) => lines.push(line) });

  // Act
  new Canvas("game").getContext("webgl2");

  // Assert
  assert.deepEqual(lines, ["[gpu] card: ANGLE (Google, Vulkan (SwiftShader Device)) (software)"]);
});

test("the plain renderer name is used when the browser hides the card", () => {
  // Arrange
  const gl = context(null);

  // Act
  const card = cardOf(gl);

  // Assert
  assert.equal(card, "WebKit WebGL");
});

test("the page installs it before anything else creates a context", () => {
  // Arrange
  const page = readFileSync(new URL("../index.html", import.meta.url), "utf8");

  // Act
  const order = ["web/graphics_card.js", "web/observe/dist/xlqy-observe.js", 'rel="rust"'].map((part) => page.indexOf(part));

  // Assert
  assert.ok(order[0] > 0 && order[0] < order[1] && order[1] < order[2], String(order));
});
