"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { buildMenuTemplate } = require("./menu");

test("macOS menu includes app, edit, and developer items with log and DevTools callbacks", () => {
  // Arrange
  const calls = [];
  const win = { id: 1 };
  const template = buildMenuTemplate({
    platform: "darwin",
    locale: "zh-CN",
    logFile: "/tmp/XLQY/xlqy.log",
    openPath: (p) => calls.push(["openPath", p]),
    showItemInFolder: (p) => calls.push(["showItemInFolder", p]),
    toggleDevTools: (w) => calls.push(["toggleDevTools", w]),
    reload: (w) => calls.push(["reload", w]),
  });

  // Act
  assert.deepEqual(
    template.map((m) => m.label),
    ["仙侣奇缘", "编辑", "开发者"],
  );
  const dev = template[2].submenu;
  dev.find((i) => i.label === "打开日志文件").click();
  dev.find((i) => i.label === "打开日志文件夹").click();
  const devTools = dev.find((i) => i.label === "开发者工具");
  devTools.click(null, win);
  dev.find((i) => i.label === "重新加载").click(null, win);

  // Assert
  assert.equal(devTools.accelerator, "Alt+Command+I");
  assert.deepEqual(calls, [
    ["openPath", "/tmp/XLQY/xlqy.log"],
    ["showItemInFolder", "/tmp/XLQY/xlqy.log"],
    ["toggleDevTools", win],
    ["reload", win],
  ]);
});

test("Windows English menu exposes Developer menu with F12 DevTools shortcut", () => {
  // Arrange
  const template = buildMenuTemplate({
    platform: "win32",
    locale: "en",
    logFile: "C:\\Logs\\xlqy.log",
    openPath: () => {},
    showItemInFolder: () => {},
    toggleDevTools: () => {},
    reload: () => {},
  });

  // Act / Assert
  assert.deepEqual(
    template.map((m) => m.label),
    ["Developer"],
  );
  const devTools = template[0].submenu.find((i) => i.label === "Toggle Developer Tools");
  assert.equal(devTools.accelerator, "F12");
  const openLog = template[0].submenu.find((i) => i.label === "Open Log File");
  assert.equal(openLog.accelerator, "CmdOrCtrl+Shift+L");
});
