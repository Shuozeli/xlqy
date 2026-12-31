// Tests of the browser text agent (the script inside
// client/src/screen_ui/ime/web.rs):
//   node --test client/web/ime_agent.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const source = readFileSync(new URL("../src/screen_ui/ime/web.rs", import.meta.url), "utf8");
const script = source.split('inline_js = r#"')[1].split('"#)]')[0];

/** A page with the game canvas, our agent and the input bevy_egui brings. */
async function page() {
  const listeners = {};
  class HTMLElement {
    constructor(id = "") {
      Object.assign(this, { id, style: {}, value: "" });
    }
    focus() {
      document.activeElement = this;
    }
    blur() {
      if (document.activeElement === this) document.activeElement = document.body;
    }
    setAttribute() {}
    addEventListener() {}
    getBoundingClientRect() {
      return { left: 0, top: 0 };
    }
  }
  const canvas = new HTMLElement("game");
  const egui = new HTMLElement("egui_text_agent");
  const body = Object.assign(new HTMLElement("body"), { appendChild() {} });
  const document = {
    body,
    activeElement: body,
    querySelector: () => canvas,
    createElement: () => new HTMLElement(),
  };
  const window = { addEventListener: (name, fn) => (listeners[name] = fn) };
  const api = new Function(
    "document", "window", "navigator", "HTMLElement",
    script.replaceAll("export function", "function") +
      "\nreturn { xlqy_ime_install, xlqy_ime_update };",
  )(document, window, { userAgent: "Android" }, HTMLElement);
  api.xlqy_ime_install("#game");
  return {
    egui,
    canvas,
    focused: () => document.activeElement.id,
    // What winit does on every press.
    press: (pointerType) => {
      listeners.pointerdown({ pointerType });
      canvas.focus();
    },
    frame: (open) => api.xlqy_ime_update(open, 10, 10, 100, 20),
  };
}

test("a finger on another field leaves the phone's keyboard open", async () => {
  // Arrange
  const game = await page();
  game.frame(true);
  // Act
  game.press("touch");
  // Assert
  assert.equal(game.focused(), "xlqy-ime-agent");
});

test("a finger gives the canvas the focus when no text is typed", async () => {
  // Arrange
  const game = await page();
  // Act
  game.press("touch");
  // Assert
  assert.equal(game.focused(), "game");
});

test("a mouse press gives the canvas the focus as before", async () => {
  // Arrange
  const game = await page();
  game.frame(true);
  // Act
  game.press("mouse");
  // Assert
  assert.equal(game.focused(), "game");
});

test("the canvas gets the focus back when the field closes", async () => {
  // Arrange
  const game = await page();
  game.frame(true);
  game.press("touch");
  // Act
  game.frame(false);
  // Assert
  assert.equal(game.focused(), "game");
});

test("the keyboard bevy_egui opened waits a few frames for the field", async () => {
  // Arrange
  const game = await page();
  game.egui.focus();
  // Act
  for (let i = 0; i < 5; i++) game.frame(false);
  // Assert
  assert.equal(game.focused(), "egui_text_agent");
});

test("the keyboard bevy_egui opened closes when no field follows", async () => {
  // Arrange
  const game = await page();
  game.egui.focus();
  // Act
  for (let i = 0; i < 6; i++) game.frame(false);
  // Assert
  assert.equal(game.focused(), "game");
});
