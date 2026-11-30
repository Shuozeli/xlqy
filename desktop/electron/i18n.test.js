"use strict";
// Generated English shell table (tools/i18n/export_shell_tables.py).
const assert = require("node:assert/strict");
const test = require("node:test");
const i18n = require("./i18n");

const CJK = /[㐀-鿿]/;

test("English fills a translated template with its values", () => {
  // Arrange
  const source = "游戏服务已退出（${code}）。";

  // Act
  const text = i18n.tf("en", source, [3]);

  // Assert
  assert.match(text, /3/);
  assert.doesNotMatch(text, CJK);
});

test("Chinese fills the source template unchanged", () => {
  // Arrange
  const source = "启动失败：${error.message}";

  // Act
  const text = i18n.tf("zh", source, ["x"]);

  // Assert
  assert.equal(text, "启动失败：x");
});

test("finished messages are matched back to their template", () => {
  // Arrange
  const finished = "游戏服务已退出（7）。";

  // Act
  const english = i18n.message("en", finished);
  const chinese = i18n.message("zh", finished);

  // Assert
  assert.match(english, /7/);
  assert.doesNotMatch(english, CJK);
  assert.equal(chinese, finished);
});

test("unknown text stays as it is", () => {
  // Arrange
  const text = "没有译文的消息";

  // Act
  const shown = i18n.message("en", text);

  // Assert
  assert.equal(shown, text);
});

test("the window title has an English name", () => {
  // Arrange
  const title = "仙侣奇缘";

  // Act
  const english = i18n.t("en", title);

  // Assert
  assert.notEqual(english, title);
  assert.doesNotMatch(english, CJK);
  assert.equal(i18n.t("zh", title), title);
});

test("a composed content error is English line by line", () => {
  // Arrange: the incomplete-content error carries a problem list and the
  // repair hint as Chinese values of its template.
  const { validateContent } = require("./content");
  const fs = require("node:fs");
  const os = require("node:os");
  const path = require("node:path");
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-i18n-content-"));
  fs.mkdirSync(path.join(root, "data"));
  fs.writeFileSync(path.join(root, "assets"), "not a dir");
  let message = "";
  try {
    validateContent(root);
  } catch (error) {
    message = error.message;
  }

  // Act
  const english = i18n.message("en", message);

  // Assert
  assert.match(message, CJK);
  assert.doesNotMatch(english, CJK);
  assert.match(english, /assets/);
});

test("multi-window title and refusals have English text", () => {
  // Arrange
  const { ALL_BUSY, OFFLINE_BUSY } = require("./instance");

  // Act
  const texts = [i18n.tf("en", "仙侣奇缘 (${number})", [2]), i18n.t("en", ALL_BUSY), i18n.t("en", OFFLINE_BUSY)];
  const chinese = i18n.tf("zh", "仙侣奇缘 (${number})", [3]);

  // Assert
  assert.equal(texts[0], "Xian Lv Qi Yuan (2)");
  for (const text of texts) assert.doesNotMatch(text, CJK);
  assert.equal(chinese, "仙侣奇缘 (3)");
});
