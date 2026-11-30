"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { pageLocale, playMode, systemLocale, DEFAULT_SERVER_URL } = require("./mode");

test("defaults to the public online server", () => {
  // Arrange
  const argv = ["electron", "."];

  // Act
  const mode = playMode(argv, {});

  // Assert
  assert.deepEqual(mode, {
    kind: "online",
    wsUrl: DEFAULT_SERVER_URL,
    httpBase: "https://game.example.com",
  });
});

test("--offline starts the bundled server", () => {
  // Arrange
  const argv = ["electron", ".", "--offline"];

  // Act
  const mode = playMode(argv, {});

  // Assert
  assert.deepEqual(mode, { kind: "offline" });
});

test("XLQY_MODE=offline starts the bundled server", () => {
  // Arrange
  const env = { XLQY_MODE: "offline" };

  // Act
  const mode = playMode([], env);

  // Assert
  assert.equal(mode.kind, "offline");
});

test("XLQY_SERVER_URL overrides the online server and derives the http base", () => {
  // Arrange
  const env = { XLQY_SERVER_URL: "ws://dev.example.com:7003/ws" };

  // Act
  const mode = playMode([], env);

  // Assert
  assert.equal(mode.wsUrl, env.XLQY_SERVER_URL);
  assert.equal(mode.httpBase, "http://dev.example.com:7003");
});

test("rejects a server URL that is not a ws(s) game socket", () => {
  // Arrange
  const bad = ["https://game.example.com/ws", "wss://game.example.com/", "not a url", "wss://x/ws?a=1"];

  // Act + Assert
  for (const url of bad) {
    assert.throws(() => playMode([], { XLQY_SERVER_URL: url }), /服务器地址/, url);
  }
});

test("--online wins over XLQY_MODE=offline (mode switch relaunch)", () => {
  // Arrange
  const argv = ["electron", ".", "--online"];

  // Act
  const mode = playMode(argv, { XLQY_MODE: "offline" });

  // Assert
  assert.equal(mode.kind, "online");
});

test("rejects an unknown XLQY_MODE", () => {
  // Arrange
  const env = { XLQY_MODE: "lan" };

  // Act + Assert
  assert.throws(() => playMode([], env), /未知的 XLQY_MODE/);
});

test("the launcher's --locale argument selects the page language", () => {
  // Arrange
  const argv = ["electron", ".", "--locale=en"];

  // Act
  const locale = pageLocale(argv, { XLQY_LOCALE: "zh" });

  // Assert
  assert.equal(locale, "en");
});

test("no language argument leaves the player's last choice", () => {
  // Arrange
  const argv = ["electron", "."];

  // Act
  const locale = pageLocale(argv, {});

  // Assert
  assert.equal(locale, undefined);
});

test("an unknown language is refused", () => {
  // Arrange
  const argv = ["electron", ".", "--locale=fr"];

  // Act / Assert
  assert.throws(() => pageLocale(argv, {}), /未知的界面语言/);
});

test("the system language picks Chinese for zh-* and English otherwise", () => {
  // Arrange
  const tags = ["zh-CN", "zh-TW", "en-US", "fr", ""];

  // Act
  const locales = tags.map(systemLocale);

  // Assert
  assert.deepEqual(locales, ["zh", "zh", "en", "en", "en"]);
});
