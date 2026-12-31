// Application menu for the desktop shell: gives players direct access to the
// rotating shell/page/server log file and Chromium DevTools on both macOS and
// Windows/Linux.
"use strict";

function labels(locale) {
  if (locale === "en") {
    return {
      app: "XLQY",
      edit: "Edit",
      view: "View",
      toggleSideChat: "External Chat Panel",
      widenForSideChat: "Widen Window for Chat Panel",
      developer: "Developer",
      openLogFile: "Open Log File",
      openLogFolder: "Open Log Folder",
      toggleDevTools: "Toggle Developer Tools",
      reload: "Reload",
      quit: "Quit XLQY",
    };
  }
  return {
    app: "仙侣奇缘",
    edit: "编辑",
    view: "视图",
    toggleSideChat: "外置聊天栏",
    widenForSideChat: "展宽窗口以显示外置聊天栏",
    developer: "开发者",
    openLogFile: "打开日志文件",
    openLogFolder: "打开日志文件夹",
    toggleDevTools: "开发者工具",
    reload: "重新加载",
    quit: "退出仙侣奇缘",
  };
}

/**
 * Build an Electron Menu template with log inspection and DevTools actions.
 * Pure over its callbacks so tests can exercise every item without Electron.
 */
function buildMenuTemplate({
  platform = process.platform,
  locale = "zh-CN",
  logFile,
  openPath,
  showItemInFolder,
  toggleDevTools,
  reload,
  toggleSideChat = () => {},
  widenForSideChat = () => {},
}) {
  const l = labels(locale);
  const template = [];

  if (platform === "darwin") {
    template.push({
      label: l.app,
      submenu: [
        { role: "hide" },
        { role: "hideOthers" },
        { role: "unhide" },
        { type: "separator" },
        { role: "quit", label: l.quit },
      ],
    });
    template.push({
      label: l.edit,
      submenu: [
        { role: "undo" },
        { role: "redo" },
        { type: "separator" },
        { role: "cut" },
        { role: "copy" },
        { role: "paste" },
        { role: "selectAll" },
      ],
    });
  }

  template.push({
    label: l.view,
    submenu: [
      {
        label: l.toggleSideChat,
        accelerator: "CmdOrCtrl+Shift+C",
        click: (_item, focusedWindow) => {
          toggleSideChat(focusedWindow);
        },
      },
      {
        label: l.widenForSideChat,
        click: (_item, focusedWindow) => {
          widenForSideChat(focusedWindow);
        },
      },
    ],
  });

  template.push({
    label: l.developer,
    submenu: [
      {
        label: l.openLogFile,
        accelerator: "CmdOrCtrl+Shift+L",
        click: () => {
          if (logFile) openPath(logFile);
        },
      },
      {
        label: l.openLogFolder,
        click: () => {
          if (logFile) showItemInFolder(logFile);
        },
      },
      { type: "separator" },
      {
        label: l.toggleDevTools,
        accelerator: platform === "darwin" ? "Alt+Command+I" : "F12",
        click: (_item, focusedWindow) => {
          toggleDevTools(focusedWindow);
        },
      },
      {
        label: l.reload,
        accelerator: "CmdOrCtrl+R",
        click: (_item, focusedWindow) => {
          reload(focusedWindow);
        },
      },
    ],
  });

  return template;
}

module.exports = { buildMenuTemplate };
