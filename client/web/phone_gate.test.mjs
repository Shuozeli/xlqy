// Tests of the page a phone shows first (client/web/phone_gate.js):
//   node --test client/web/phone_gate.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const gate = require("./phone_gate.js");

function element() {
  const listeners = {};
  return {
    textContent: "",
    href: "",
    hidden: true,
    addEventListener: (name, fn) => (listeners[name] = fn),
    click: () => listeners.click(),
  };
}

function phone({ width = 360, height = 800, coarse = true, search = "", agent = "Android", kept = {} } = {}) {
  const parts = {
    ".xlqy-phone-title": element(),
    ".xlqy-phone-go": element(),
    ".xlqy-phone-stay": element(),
  };
  const lines = [element(), element()];
  const page = Object.assign(element(), {
    removed: false,
    querySelector: (name) => parts[name],
    querySelectorAll: () => lines,
    remove() {
      this.removed = true;
    },
  });
  return {
    page,
    parts,
    lines,
    kept,
    screen: { width, height },
    location: { search },
    navigator: { userAgent: agent },
    matchMedia: (query) => ({ matches: query === "(pointer: coarse)" && coarse }),
    localStorage: { getItem: (key) => kept[key] ?? null, setItem: (key, value) => (kept[key] = value) },
    document: { getElementById: (id) => (id === "xlqy-phone" ? page : null) },
  };
}

test("only a small screen worked by a finger is a phone", () => {
  // Arrange
  const windows = {
    upright: phone(),
    sideways: phone({ width: 844, height: 390 }),
    tablet: phone({ width: 800, height: 1280 }),
    computer: phone({ width: 1366, height: 768, coarse: false }),
    touchLaptop: phone({ width: 1280, height: 720, coarse: false }),
    touchScreenPc: phone({ width: 1920, height: 1080 }),
    electron: phone({ search: "?desktop-shell=electron" }),
  };

  // Act
  const asked = Object.entries(windows).filter(([, window]) => gate.needed(window));

  // Assert
  assert.deepEqual(asked.map(([name]) => name), ["upright", "sideways"]);
});

test("a computer goes straight on and its page stays hidden", () => {
  // Arrange
  const window = phone({ width: 1366, height: 768, coarse: false });

  // Act
  const answer = gate.ask(window, "zh");

  // Assert
  assert.equal(answer, null);
  assert.equal(window.page.hidden, true);
});

test("an Android phone is told where the app is and how large it is", () => {
  // Arrange
  const window = phone();

  // Act
  gate.ask(window, "zh");

  // Assert
  assert.equal(window.page.hidden, false);
  assert.equal(window.parts[".xlqy-phone-title"].textContent, "手机请下载安装版");
  assert.match(window.lines[1].textContent, /约 1\.3 GB，在 QQ 群文件里/);
  assert.equal(window.parts[".xlqy-phone-go"].href, "https://xlqy.koevol.com/download/#android");
  assert.equal(window.parts[".xlqy-phone-stay"].textContent, "仍要用网页版");
  // No group number in the code: the download page has it.
  assert.doesNotMatch(JSON.stringify(gate.TEXT), /\d{6,}/);
});

test("an iPhone is not sent to an app that it cannot install", () => {
  // Arrange
  const window = phone({ agent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)" });

  // Act
  gate.ask(window, "zh");

  // Assert
  const words = [window.parts[".xlqy-phone-title"], ...window.lines].map((e) => e.textContent).join("\n");
  assert.equal(window.parts[".xlqy-phone-title"].textContent, "苹果手机还没有安装版");
  assert.match(words, /请用电脑玩[^]*网页版/);
  assert.doesNotMatch(words, /安卓|QQ|GB/);
  assert.equal(window.parts[".xlqy-phone-go"].href, gate.COMPUTER_PAGE);
  assert.doesNotMatch(gate.COMPUTER_PAGE, /android/i);
  assert.equal(window.parts[".xlqy-phone-stay"].textContent, "仍要用网页版");
});

test("the web version waits for the choice and remembers it", async () => {
  // Arrange
  const window = phone();
  let gone = false;
  const answer = gate.ask(window, "zh").then(() => (gone = true));
  await Promise.resolve();
  const before = gone;

  // Act
  window.parts[".xlqy-phone-stay"].click();
  await answer;

  // Assert
  assert.deepEqual([before, gone], [false, true]);
  assert.equal(window.page.removed, true);
  assert.equal(gate.needed(phone({ kept: window.kept })), false);
});

test("blocked storage only asks again", () => {
  // Arrange
  const window = phone();
  window.localStorage = {
    getItem() {
      throw new Error("blocked");
    },
    setItem() {
      throw new Error("blocked");
    },
  };

  // Act
  gate.ask(window, "zh");
  window.parts[".xlqy-phone-stay"].click();

  // Assert
  assert.equal(window.page.removed, true);
  assert.equal(gate.needed(window), true);
});
