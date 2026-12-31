"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { buildMenuTemplate } = require("./menu");

test("macOS menu includes app, edit, view, and developer items with callbacks", () => {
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
    toggleSideChat: (w) => calls.push(["toggleSideChat", w]),
    widenForSideChat: (w) => calls.push(["widenForSideChat", w]),
  });

  // Act
  assert.deepEqual(
    template.map((m) => m.label),
    ["仙侣奇缘", "编辑", "视图", "开发者"],
  );
  const view = template[2].submenu;
  view.find((i) => i.label === "外置聊天栏").click(null, win);
  view.find((i) => i.label === "展宽窗口以显示外置聊天栏").click(null, win);

  const dev = template[3].submenu;
  dev.find((i) => i.label === "打开日志文件").click();
  dev.find((i) => i.label === "打开日志文件夹").click();
  const devTools = dev.find((i) => i.label === "开发者工具");
  devTools.click(null, win);
  dev.find((i) => i.label === "重新加载").click(null, win);

  // Assert
  assert.equal(devTools.accelerator, "Alt+Command+I");
  assert.deepEqual(calls, [
    ["toggleSideChat", win],
    ["widenForSideChat", win],
    ["openPath", "/tmp/XLQY/xlqy.log"],
    ["showItemInFolder", "/tmp/XLQY/xlqy.log"],
    ["toggleDevTools", win],
    ["reload", win],
  ]);
});

test("Windows English menu exposes View and Developer menus with F12 DevTools shortcut", () => {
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
    ["View", "Developer"],
  );
  const sideChat = template[0].submenu.find((i) => i.label === "External Chat Panel");
  assert.equal(sideChat.accelerator, "CmdOrCtrl+Shift+C");
  const devTools = template[1].submenu.find((i) => i.label === "Toggle Developer Tools");
  assert.equal(devTools.accelerator, "F12");
  const openLog = template[1].submenu.find((i) => i.label === "Open Log File");
  assert.equal(openLog.accelerator, "CmdOrCtrl+Shift+L");
});
