// 仙侣奇缘 desktop shell for the Rust web client (Bevy/WASM).
//
// - Starts the authoritative Rust server as a child process, bound to
//   127.0.0.1 on a free port, with a private SQLite save in the app's user
//   data directory (standalone accounts; a new account name is created on
//   first login).
// - Reads the game content (data/ + assets/) from an external content
//   directory given by `--xlqy-content <dir>` or env XLQY_CONTENT_DIR (the
//   launcher's install layout, design §4.6), else from the in-bundle layout
//   (all-in-one package or the development checkout). See content.js.
// - Serves the web client and the content's assets to the window under the
//   private origin http://xlqy.local, answered inside this process by
//   protocol interception (no file server, nothing listens for it). JSON is
//   never served; only regular files inside the root are.
// - With local content the page reads its package files straight from disk
//   through the preload bridge `window.xlqyDesktop` (preload.js; checked
//   and answered over IPC by content_bridge.js) instead of fetching them
//   through that origin; the page learns which with `asset-source=local`.
// - `--asset-origin=<url>` (or XLQY_ASSET_ORIGIN) streams assets on demand
//   from a static web origin instead of the local content directory, with a
//   versioned disk cache (remote_assets.js). Online play then needs no local
//   content at all; offline play still needs data/ for its bundled server.
// - On quit, asks the server to save and stop ("shutdown" on its stdin) and
//   waits for it before exiting (bounded; see server_child.js).
// - Keeps a persistent log (logs.js): shell lines, the server's output and
//   the page console, plus renderer/child crashes and hangs.
// - Error reporting (crash_report.js; off without XLQY_SENTRY_DSN): fills the
//   page's xlqy-sentry-* metas and reports main-process failures itself.
// - Several game windows (多开, design §4.7): online play runs up to 8
//   processes, each in its own slot with its own userData (instance.js);
//   offline play (bundled server, one save) stays a single process.
// - When started by the launcher (env XLQY_INUSE_FILE = versions/<n>/.inuse),
//   holds OS locks on `.inuse-<slot>` (and, when free, the legacy `.inuse`)
//   for its whole life, so the launcher sees the version as running until
//   the last window exits, without relying on pids (design §4.7); see
//   inuse.js.
"use strict";

const { app, BrowserWindow, Menu, dialog, ipcMain, protocol, net, powerMonitor, screen, shell } = require("electron");
const fs = require("node:fs");
const fsp = require("node:fs/promises");
const path = require("node:path");
const { Readable } = require("node:stream");
const netNode = require("node:net");
const util = require("node:util");
const { hasXsfIndex, hasXsmIndex, resolveContent, servedFile } = require("./content");
const { ContentReader, registerContentReads, trustedSender } = require("./content_bridge");
const { describeCards, preferFastCard } = require("./graphics_card");
const { GraphicsRecovery, applyDrawingLevel, argumentsFor, drawingLevel } = require("./graphics_recovery");
const { holdInUseSlot } = require("./inuse");
const { InstanceError, claimInstance, fileLocker } = require("./instance");
const { RotatingLog, logDirectory } = require("./logs");
const { buildMenuTemplate } = require("./menu");
const { DEFAULT_SERVER_URL, pageLocale, playMode, systemLocale } = require("./mode");
const { RemoteAssets, assetSource } = require("./remote_assets");
const { guideOpener } = require("./guide_page");
const { installPageHooks, pageQuery } = require("./page_hooks");
const { GameServer, chromiumStarted, serverEcho } = require("./server_child");
const { holdGameSocket } = require("./socket_gate");
const { brokenClientFile } = require("./client_files");
const { HangWatch } = require("./page_hang");
const { PictureCheck, createSideWidthReader } = require("./picture_check");
const { ShellReporter, abnormalExit, pageMetas, reportingConfig } = require("./crash_report");
const { createFetchPoster, uploadDiagnosticLog } = require("./diag_upload");
const { loadWindowBounds, saveWindowBounds, widenBoundsForSideChat } = require("./window_bounds");
const { reportWindowHidden } = require("./window_hidden");
const i18n = require("./i18n");

/**
 * Language of the shell's own dialogs and window title: the launcher's
 * choice, else the system language (Chinese for zh-*, English otherwise),
 * the same default the page uses.
 */
function shellLocale() {
  try {
    return pageLocale() || systemLocale(app.getLocale());
  } catch {
    return "zh";
  }
}

// Laptops with two graphics cards: draw with the fast one (graphics_card.js).
preferFastCard(app.commandLine, process.platform);
// Another way to draw, when the usual one failed (graphics_recovery.js). That
// module limits its own retries; Chromium's limit would refuse WebGL to the
// page after two crashes, and with it the reload that helps.
const drawing = drawingLevel(app.commandLine, process.platform);
applyDrawingLevel(app.commandLine, drawing);
app.disableDomainBlockingFor3DAPIs();

// 多开: claim an instance slot before anything uses userData (the log below,
// Chromium's profile). Slot 0 keeps the default userData; slot N > 0 moves
// to <userData>/instances/<N>. Shared across slots: the offline save and the
// remote asset cache (see remote_assets.js for why that is safe).
// XLQY_USER_DATA_DIR (automated checks only): a private base instead of the
// player's userData.
if (process.env.XLQY_USER_DATA_DIR) app.setPath("userData", process.env.XLQY_USER_DATA_DIR);
const baseUserData = app.getPath("userData");
let instance = { slot: 0, userData: baseUserData, logName: "xlqy.log", fds: [] };
// Set when this process must not run (all slots busy, offline already open).
let instanceRefusal = null;

function offlineRequested() {
  try {
    return playMode().kind === "offline";
  } catch {
    return false; // start() reports the bad setting
  }
}

const slotLocker = fileLocker(fs, process.platform);
if (slotLocker) {
  try {
    instance = claimInstance({
      base: baseUserData,
      tryLock: slotLocker,
      offline: offlineRequested(),
      // Automated runs with their own save never collide with a copy
      // someone is playing.
      exemptOffline: Boolean(process.env.XLQY_SAVE_DIR),
      // Slot 0 shares <userData> with game versions before 多开, which hold
      // Electron's single-instance lock there instead of a slot lock.
      accept: (slot) => slot !== 0 || app.requestSingleInstanceLock(),
      release: (fd) => fs.closeSync(fd),
    });
  } catch (error) {
    if (!(error instanceof InstanceError)) throw error;
    instanceRefusal = error;
  }
  if (instance.slot !== 0) app.setPath("userData", instance.userData);
} else if (!process.env.XLQY_SAVE_DIR && !app.requestSingleInstanceLock()) {
  // No lock flags on this platform: one game per profile, as before 多开.
  console.log("[shell] another instance is running; exiting");
  app.exit(0);
}

// Everything the shell prints also goes to the log file.
const shellLog = new RotatingLog(
  logDirectory({
    electronLogs: () => {
      try {
        return app.getPath("logs");
      } catch {
        return path.join(app.getPath("userData"), "logs");
      }
    },
  }),
  { name: instance.logName },
);
let buildDefaults = {};
try {
  buildDefaults = require("./build_defaults");
} catch {
  // generic / unpackaged checkout
}
const reporter = new ShellReporter({
  config: reportingConfig({ defaults: buildDefaults, version: app.getVersion() }),
  post: async (url, body) => {
    const response = await net.fetch(url, {
      method: "POST",
      body,
      headers: { "content-type": "text/plain;charset=UTF-8" },
      bypassCustomProtocolHandlers: true,
    });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
  },
  fs,
  dir: baseUserData,
  random: (count) => require("node:crypto").randomBytes(count),
  runtime: { platform: process.platform, electron: process.versions.electron },
});
const ORIGIN_HOST = "xlqy.local";
const ORIGIN = `http://${ORIGIN_HOST}`;
const CLIENT_ROUTE = "/xlqy-bevy-native/";

const diagAllowedOrigins = new Set();
function allowServerOrigin(rawUrl) {
  if (!rawUrl) return;
  try {
    const parsed = new URL(rawUrl);
    if (parsed.protocol === "wss:") diagAllowedOrigins.add(`https://${parsed.host}`);
    else if (parsed.protocol === "ws:") diagAllowedOrigins.add(`http://${parsed.host}`);
    else if (parsed.protocol === "https:" || parsed.protocol === "http:") diagAllowedOrigins.add(parsed.origin);
  } catch {
    // ignore malformed URL
  }
}
allowServerOrigin(DEFAULT_SERVER_URL);
allowServerOrigin(process.env.XLQY_SERVER_URL);

reporter.know({ drawing_level: drawing.name });
ipcMain.handle("xlqy:upload-diag-log", (event, request) => {
  if (!trustedSender(event, ORIGIN)) {
    return { uploaded: false, reason: "untrusted_sender" };
  }
  return uploadDiagnosticLog({
    request,
    enabled: !reporter.optedOut,
    logDir: path.dirname(shellLog.file),
    logName: instance.logName,
    launcherLogPath: path.join(path.dirname(shellLog.file), "launcher.log"),
    meta: { version: app.getVersion(), platform: process.platform, drawing_level: drawing.name },
    allowedOrigins: Array.from(diagAllowedOrigins),
    post: createFetchPoster(net.fetch),
  });
});
/** Report, waiting at most a few seconds (used right before exiting). */
function reportBriefly(kind, message, options) {
  return Promise.race([reporter.report(kind, message, options), new Promise((resolve) => setTimeout(resolve, 3000))]);
}
for (const level of ["log", "warn", "error"]) {
  const original = console[level].bind(console);
  console[level] = (...args) => {
    original(...args);
    const line = util.format(...args);
    shellLog.write(line);
    reporter.breadcrumb(line);
  };
}
for (const kind of ["uncaughtException", "unhandledRejection"]) {
  process.on(kind, (error) => {
    console.error(`[shell] ${kind}: ${(error && error.stack) || error}`);
    void reporter.report("main", `${kind}: ${(error && error.message) || error}`, {
      level: "fatal",
      extra: { stack: String((error && error.stack) || "") },
    });
  });
}
console.log(`[shell] XLQY ${app.getVersion()} pid ${process.pid}; log ${shellLog.file}`);
if (!instanceRefusal) console.log(`[shell] instance slot ${instance.slot}; userData ${app.getPath("userData")}`);

const CONTENT_TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".gif": "image/gif",
  ".webp": "image/webp",
  ".wav": "audio/wav",
  ".ogg": "audio/ogg",
  ".mp3": "audio/mpeg",
  ".ttf": "font/ttf",
  ".ttc": "font/collection",
  ".otf": "font/otf",
  ".txt": "text/plain; charset=utf-8",
  ".bin": "application/octet-stream",
  ".fb": "application/octet-stream",
};

/**
 * Where the server binary, web client and content (data + assets) live.
 * `needContent` is false for online play with remote assets: no local
 * content directory is required then.
 */
function resourcePaths(needContent = true) {
  const exe = process.platform === "win32" ? "server.exe" : "server";
  let code;
  let fallbackRoot;
  if (app.isPackaged) {
    const root = process.resourcesPath;
    code = { server: path.join(root, "bin", exe), client: path.join(root, "client") };
    fallbackRoot = root;
  } else {
    // Development: run from the xlqy-game checkout.
    const repo = path.resolve(__dirname, "..", "..");
    code = {
      server: process.env.XLQY_SERVER_BIN || path.join(repo, "server", "target", "release", exe),
      client: process.env.XLQY_CLIENT_DIST || path.join(repo, "client", "dist-desktop"),
    };
    fallbackRoot = repo;
  }
  for (const [name, p] of Object.entries(code)) {
    if (name === "server" && !needContent) continue;
    if (!fs.existsSync(p)) throw new Error(`程序文件缺失（${name}）：${p}`);
  }
  const broken = brokenClientFile(code.client, fs);
  if (broken) throw new Error(`游戏文件缺失或损坏：${broken}。请打开启动器，点「验证并修复」。`);
  if (!needContent) return { ...code, content: null, data: null, assets: null };
  const content = resolveContent({ argv: process.argv, env: process.env, cwd: process.cwd(), fallbackRoot });
  console.log(`[shell] content: ${content.root} (${content.source})`);
  return { ...code, content: content.root, data: content.data, assets: content.assets };
}

function freePort() {
  return new Promise((resolve, reject) => {
    const probe = netNode.createServer();
    probe.once("error", reject);
    probe.listen(0, "127.0.0.1", () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });
}

async function fileResponse(file, { immutable = false, request = null } = {}) {
  if (!file) return new Response("not found", { status: 404 });
  try {
    const stat = await fsp.stat(file);
    const type = CONTENT_TYPES[path.extname(file).toLowerCase()] || "application/octet-stream";
    const etag = `"${stat.size}-${Math.trunc(stat.mtimeMs)}"`;
    const cacheControl = immutable
      ? "public, max-age=31536000, immutable"
      : "public, max-age=3600";
    const headers = {
      "content-type": type,
      "content-length": String(stat.size),
      etag,
      "cache-control": cacheControl,
    };
    if (request && request.headers.get("if-none-match") === etag) {
      return new Response(null, { status: 304, headers });
    }
    // Stream large files (notably the ~50 MB WASM binary) directly to Chromium
    // so WebAssembly.instantiateStreaming compiles incrementally instead of
    // buffering the whole file in Node RAM first; immutable + ETag also lets
    // Chromium persist compiled WASM machine code in Code Cache across runs.
    if (stat.size > 256 * 1024) {
      return new Response(Readable.toWeb(fs.createReadStream(file)), { headers });
    }
    return new Response(await fsp.readFile(file), { headers });
  } catch {
    return new Response("not found", { status: 404 });
  }
}

/** The game page with its error-reporting metas filled in (crash_report.js). */
async function pageResponse(file) {
  if (!file) return new Response("not found", { status: 404 });
  try {
    const html = pageMetas(await fsp.readFile(file, "utf8"), reporter.config);
    return new Response(html, {
      headers: { "content-type": CONTENT_TYPES[".html"], "cache-control": "no-cache" },
    });
  } catch {
    return new Response("not found", { status: 404 });
  }
}

function remoteResponse({ status, body }, relative) {
  if (status !== 200) return new Response("not found", { status: status === 404 ? 404 : 502 });
  const type = CONTENT_TYPES[path.extname(decodeURIComponent(relative)).toLowerCase()] || "application/octet-stream";
  return new Response(body, { headers: { "content-type": type } });
}

function installOrigin(paths, remote) {
  protocol.handle("http", (request) => {
    const url = new URL(request.url);
    if (url.hostname !== ORIGIN_HOST) {
      // Everything else (the game server on 127.0.0.1) goes to the network.
      return net.fetch(request, { bypassCustomProtocolHandlers: true });
    }
    if (url.pathname.startsWith(CLIENT_ROUTE)) {
      const rest = url.pathname.slice(CLIENT_ROUTE.length) || "index.html";
      if (rest === "index.html") return servedFile(paths.client, rest).then(pageResponse);
      // Trunk content-hashes xlqy-bevy-<hash>.js / _bg.wasm; mark immutable so
      // V8 persists compiled WASM machine code in Chromium's Code Cache.
      return servedFile(paths.client, rest).then((file) =>
        fileResponse(file, { immutable: true, request }),
      );
    }
    if (url.pathname.startsWith("/assets/")) {
      const relative = url.pathname.slice("/assets/".length);
      if (remote) {
        // On demand from the static web origin, through the disk cache.
        return remote.get(relative).then((answer) => remoteResponse(answer, relative));
      }
      return servedFile(paths.assets, relative).then((file) => {
        // Diagnostics: which package files the client renders from.
        if (process.env.XLQY_LOG_ASSETS === "1") {
          console.log(`[asset] ${file ? "200" : "404"} ${decodeURIComponent(relative)}`);
        }
        return fileResponse(file, { request });
      });
    }
    return new Response("not found", { status: 404 });
  });
}

/** Start the bundled server on 127.0.0.1:`port` with its save in `saveFile`. */
function startGameServer(paths, port, saveFile) {
  return new GameServer({
    command: paths.server,
    args: ["--desktop-local", "--strict-accounts", "--ws-plain-bind", `127.0.0.1:${port}`, "--data", paths.data],
    env: {
      ...process.env,
      XLQY_STORAGE_URL: `sqlite:${saveFile}`,
      XLQY_WEB_ORIGINS: ORIGIN,
    },
    echo: serverEcho(process.env),
    record: (line) => shellLog.write(line),
  });
}

/** True once the local server answers its index page. */
async function serverAnswers(port) {
  const response = await net.fetch(`http://127.0.0.1:${port}/`, { bypassCustomProtocolHandlers: true });
  return response.ok;
}

/** "online" | "offline" when `url` is the login screen's mode switch, else null. */
function shellModeRequest(url) {
  const prefix = `${ORIGIN}/__shell/mode/`;
  if (!url.startsWith(prefix)) return null;
  const kind = url.slice(prefix.length);
  return kind === "online" || kind === "offline" ? kind : null;
}

/** Restart the app in `kind` mode; the normal quit path saves first. */
function relaunchIn(kind) {
  console.log(`[shell] switching to ${kind} mode`);
  // The new process inherits this environment, so the explicit flag must
  // win over any XLQY_MODE (see mode.js).
  const args = process.argv.slice(1).filter((arg) => arg !== "--offline" && arg !== "--online");
  args.push(`--${kind}`);
  relaunchWith(args);
}

function relaunchWith(args) {
  leaving = true;
  app.relaunch({ args, execPath: process.execPath });
  app.quit();
}

/** What the last message says, by what went wrong (graphics_recovery.js). */
const STOPPED = {
  graphics: {
    message: "游戏画面打不开，显卡没有响应。",
    detail: "已经自动重试过，也换过别的画面方式。请依次试试：\n1. 重启电脑，再打开游戏。\n2. 更新显卡驱动。\n3. 关掉模拟器、录屏和别的游戏。\n还是不行，请把日志发到玩家群：\n${file}",
  },
  page: {
    message: "游戏停下来了，没能自己恢复。",
    detail: "已经自动重新打开过。请依次试试：\n1. 点「重试」。\n2. 打开启动器，点「验证并修复」。\n3. 重启电脑，再打开游戏。\n还是不行，请把日志发到玩家群：\n${file}",
  },
};

/** The last message. True to try again; 「打开日志」 comes back to it. */
async function askAfterStop(window, cause) {
  const locale = shellLocale();
  for (;;) {
    const { response } = await dialog.showMessageBox(window, {
      type: "error",
      title: i18n.t(locale, "仙侣奇缘"),
      message: i18n.t(locale, STOPPED[cause].message),
      detail: i18n.tf(locale, STOPPED[cause].detail, [shellLog.file]),
      buttons: [i18n.t(locale, "重试"), i18n.t(locale, "打开日志"), i18n.t(locale, "退出游戏")],
      defaultId: 0,
      cancelId: 2,
      noLink: true,
    });
    if (response !== 1) return response === 0;
    shell.showItemInFolder(shellLog.file);
  }
}

/** Wait on, or open the game again? True for again; `signal` closes it. */
async function askToReopen(window, message, signal) {
  // An automated check has nobody to ask.
  if (process.env.XLQY_HIDE_WINDOW === "1") return false;
  const locale = shellLocale();
  const { response } = await dialog.showMessageBox(window, {
    type: "warning",
    title: i18n.t(locale, "仙侣奇缘"),
    message: i18n.t(locale, message),
    detail: i18n.t(locale, "可以再等一会儿，也可以重新打开。重新打开以后会回到登录界面，记住了登录状态的直接回到游戏里。"),
    buttons: [i18n.t(locale, "继续等"), i18n.t(locale, "重新打开游戏")],
    defaultId: 0,
    cancelId: 0,
    noLink: true,
    signal,
  });
  return response === 1;
}

/** picture_check.js for the game page in `window`. */
function pictureCheck(window) {
  const contents = window.webContents;
  let locked = false;
  powerMonitor.on("lock-screen", () => (locked = true));
  powerMonitor.on("unlock-screen", () => (locked = false));
  const shown = () => window.isVisible() && !window.isMinimized() && !locked;
  const sideWidthReader = createSideWidthReader((expr) => contents.executeJavaScript(expr));
  const check = new PictureCheck({
    size: async () => {
      if (window.isDestroyed() || !shown()) return null;
      const [width, height] = window.getContentSize();
      const sideWidth = await sideWidthReader.read();
      if (window.isDestroyed() || !shown()) return null;
      return { width, height, sideWidth };
    },
    look: async (rect) => (await contents.capturePage(rect, { stayHidden: true })).toBitmap(),
    found: ({ colour, seconds }) => {
      const line = `the window shows only ${colour} for ${seconds} s`;
      console.log(`[shell] picture: ${line}`);
      void reporter.report("picture", line, { level: "warning", extra: { colour, seconds } });
    },
    ask: (signal) => askToReopen(window, "游戏画面一直是一片颜色。", signal),
    reopen: () => {
      console.log("[shell] picture: the player opens the game again");
      if (!window.isDestroyed()) contents.reload();
    },
  });
  contents.on("did-finish-load", () => {
    sideWidthReader.reset();
    check.page();
  });
  check.start();
}

/** page_hang.js for the game page in `window`. */
function hangWatch(window) {
  const contents = window.webContents;
  const watch = new HangWatch({
    log: (line) => console.log(`[shell] ${line}`),
    ask: (signal) => askToReopen(window, "游戏没有反应了。", signal),
    // A page that hangs cannot be loaded again; one whose process ended can,
    // and that is what the recovery does then.
    reopen: () => {
      if (!window.isDestroyed()) contents.forcefullyCrashRenderer();
    },
  });
  contents.on("unresponsive", () => watch.unresponsive());
  for (const end of ["responsive", "render-process-gone", "destroyed"]) contents.on(end, () => watch.over());
}

/** graphics_recovery.js for the game page in `window`. */
function graphicsRecovery(window) {
  // A step's report goes out before this program ends.
  let reported = Promise.resolve();
  const restart = (name) => reported.then(() => relaunchWith(argumentsFor(process.argv.slice(1), name)));
  return new GraphicsRecovery({
    level: drawing,
    log: (line, cause) => {
      console.log(`[shell] ${line}`);
      reported = reportBriefly(cause, line, { level: "warning" });
    },
    reload: () => {
      if (!window.isDestroyed()) window.webContents.reload();
    },
    restart,
    giveUp: async (cause) => {
      if (process.env.XLQY_HIDE_WINDOW === "1") {
        app.quit();
        return;
      }
      if (await askAfterStop(window, cause)) restart("normal");
      else app.quit();
    },
  });
}

let server = null;
let quitting = false;
// Set once this program is on its way out to start again.
let leaving = false;
// Kept open (and so locked) until the process exits.
let inUse = null;

/** Window title: 仙侣奇缘, numbered from the second window on. */
function windowTitle() {
  const locale = shellLocale();
  if (instance.slot === 0) return i18n.t(locale, "仙侣奇缘");
  return i18n.tf(locale, "仙侣奇缘 (${number})", [instance.slot + 1]);
}

async function start() {
  inUse = holdInUseSlot(process.env.XLQY_INUSE_FILE, instance.slot, fs, process.platform, {
    log: (line) => console.log(`[shell] ${line}`),
  });
  const mode = playMode();
  if (mode.kind === "online") allowServerOrigin(mode.httpBase);
  const source = assetSource();
  const paths = resourcePaths(mode.kind === "offline" || source.kind === "local");
  let remote = null;
  if (source.kind === "remote") {
    remote = new RemoteAssets({
      origin: source.origin,
      // Shared by every game window (writes are atomic; remote_assets.js).
      cacheDir: process.env.XLQY_ASSET_CACHE_DIR || path.join(baseUserData, "asset-cache"),
      fetch: (url) => net.fetch(url, { bypassCustomProtocolHandlers: true }),
      log: (line) => console.log(line),
    });
    await remote.start();
    console.log(`[shell] assets: on demand from ${source.origin}`);
  }
  installOrigin(paths, remote);
  // Local content: the page reads package files straight from disk over IPC
  // (preload.js, content_bridge.js) instead of fetch through the origin.
  if (!remote) {
    registerContentReads(ipcMain, new ContentReader(paths.assets), {
      origin: ORIGIN,
      log: process.env.XLQY_LOG_ASSETS === "1" ? (line) => console.log(line) : null,
    });
  }
  let port = 0;
  // Offline: the server starts while the window and page load (the page's
  // game socket waits for it, socket_gate.js).
  let serverReady = null;
  if (mode.kind === "offline") {
    // The one offline save, whatever slot this window has. 3.0 starts anew in
    // a file of its own; the save of the version before stays as it was.
    const saveDir = process.env.XLQY_SAVE_DIR || path.join(baseUserData, "save");
    fs.mkdirSync(saveDir, { recursive: true, mode: 0o700 });
    port = await freePort();
    allowServerOrigin(`http://127.0.0.1:${port}`);
    serverReady = chromiumStarted(() => app.getAppMetrics(), process.platform).then(() => {
      server = startGameServer(paths, port, path.join(saveDir, "save-3.0.sqlite3"));
      server.exited.then((code) => {
        if (!quitting) {
          quitting = true;
          console.log(`[shell] game server exited unexpectedly (${code})`);
          const reported = reportBriefly("server", `game server exited unexpectedly (${code})`, { level: "fatal" });
          if (process.env.XLQY_HIDE_WINDOW !== "1") dialog.showErrorBox(
              i18n.t(shellLocale(), "仙侣奇缘"),
              i18n.tf(shellLocale(), "游戏服务已退出（${code}）。", [code]),
            );
          reported.finally(() => app.exit(1));
        }
      });
      return server.waitReady(() => serverAnswers(port));
    });
    // Awaited below; a failure there fails startup as before.
    serverReady.catch(() => {});
  }

  const boundsFile = path.join(app.getPath("userData"), "window-bounds.json");
  const displays = (() => {
    try {
      const primary = screen.getPrimaryDisplay();
      const all = screen.getAllDisplays();
      return primary ? [primary, ...all.filter((d) => d.id !== primary.id)] : all;
    } catch {
      return [];
    }
  })();
  const savedBounds = loadWindowBounds(boundsFile, displays);
  const window = new BrowserWindow({
    width: savedBounds.width,
    height: savedBounds.height,
    ...(savedBounds.restored && Number.isFinite(savedBounds.x) && Number.isFinite(savedBounds.y)
      ? { x: savedBounds.x, y: savedBounds.y }
      : {}),
    useContentSize: !savedBounds.restored,
    title: windowTitle(),
    backgroundColor: "#000000",
    // Keep the menu bar auto-hidden on Windows/Linux so the 4:3 viewport is
    // untouched; pressing Alt reveals View / Developer menus, and
    // F12 / Ctrl+Shift+L / Ctrl+Shift+C work at all times.
    autoHideMenuBar: process.platform !== "darwin",
    // XLQY_HIDE_WINDOW=1 is for automated checks: the game runs without
    // showing a window.
    show: process.env.XLQY_HIDE_WINDOW !== "1",
    webPreferences: {
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      // window.xlqyDesktop: direct reads of the local content (preload.js).
      preload: path.join(__dirname, "preload.js"),
      // The game goes on in the background at full speed. Drawing stops
      // only while the window is minimised or hidden (window_hidden.js).
      backgroundThrottling: false,
      // The original plays title music at startup (KmGame::PlayMusic),
      // before any click, so the game window may start audio itself.
      autoplayPolicy: "no-user-gesture-required",
    },
  });
  if (savedBounds.maximized && process.env.XLQY_HIDE_WINDOW !== "1") {
    window.maximize();
  }
  let normalBounds = window.getNormalBounds ? window.getNormalBounds() : window.getBounds();
  let saveBoundsTimer = null;
  const persistBoundsNow = () => {
    if (saveBoundsTimer) {
      clearTimeout(saveBoundsTimer);
      saveBoundsTimer = null;
    }
    if (window.isDestroyed()) return;
    if (!window.isMaximized() && !window.isMinimized() && !window.isFullScreen()) {
      normalBounds = window.getBounds();
    }
    saveWindowBounds(boundsFile, { ...normalBounds, maximized: window.isMaximized() });
  };
  const schedulePersistBounds = () => {
    if (window.isDestroyed()) return;
    if (!window.isMaximized() && !window.isMinimized() && !window.isFullScreen()) {
      normalBounds = window.getBounds();
    }
    if (saveBoundsTimer) clearTimeout(saveBoundsTimer);
    saveBoundsTimer = setTimeout(persistBoundsNow, 250);
    if (saveBoundsTimer.unref) saveBoundsTimer.unref();
  };
  for (const evt of ["resize", "move", "maximize", "unmaximize"]) {
    window.on(evt, schedulePersistBounds);
  }
  window.on("close", persistBoundsNow);
  if (serverReady) holdGameSocket(window.webContents.session.webRequest, port, serverReady);
  // Minimised or hidden: the page stops drawing and playing music, and goes
  // on with the game (window_hidden.js).
  reportWindowHidden(window, ipcMain, {
    platform: process.platform,
    appHidden: () => app.isHidden(),
    neverShown: process.env.XLQY_HIDE_WINDOW === "1",
    log: (line) => console.log(`[shell] ${line}`),
  });
  // The window keeps the shell's localized title; the page's own <title>
  // (仙侣奇缘 · Bevy) would otherwise replace it.
  window.on("page-title-updated", (event) => event.preventDefault());
  console.log(`[shell] window title: ${window.getTitle()}`);
  // Every graphics card of this computer, in the log a player can send us; the
  // page adds the one that draws the game (client/web/graphics_card.js).
  window.webContents.once("did-finish-load", () => {
    app.getGPUInfo("basic").then(
      (info) => {
        console.log(`[shell] graphics cards: ${describeCards(info)}`);
        reporter.know({ graphics_cards: describeCards(info) });
      },
      (error) => console.log(`[shell] graphics cards: unknown (${error.message})`),
    );
  });
  const query = new URLSearchParams({
    // Assets come through this shell's /assets/ route: the local content dir,
    // or on demand from --asset-origin (remote_assets.js).
    "asset-base": ORIGIN,
    // The shell owns persistence (bundled files or its disk cache), so the
    // page keeps no IndexedDB copy of the assets.
    "asset-store": "off",
    // The in-game asset loading bar only means something when files come
    // from the remote origin; bundled files are local disk reads.
    "asset-progress": source.kind === "remote" ? "on" : "off",
    // 退出游戏 closes this window once the server has saved the character;
    // the before-quit handler below then stops the server (offline only).
    "desktop-shell": "electron",
    // Where package files come from: "local" (the content directory, read
    // through window.xlqyDesktop) or "remote" (--asset-origin, through the
    // /assets/ route and the shell's disk cache).
    "asset-source": remote ? "remote" : "local",
  });
  // The launcher converted the sprite sheets to XSF sprite packs at
  // install time (content/assets/xsf): the page reads those cells instead of
  // decoding whole PNG sheets. Local content only.
  if (!remote && hasXsfIndex(paths.assets)) query.set("asset-xsf", "on");
  // Likewise the map images (content/assets/xsm): ground tiles and map
  // objects come pre-decoded, a few packs per map instead of one file each.
  if (!remote && hasXsmIndex(paths.assets)) query.set("asset-xsm", "on");
  query.set("play-mode", mode.kind);
  const locale = pageLocale();
  if (locale) query.set("locale", locale);
  if (mode.kind === "online") {
    query.set("ws-url", mode.wsUrl);
    query.set("server-http-base", mode.httpBase);
  } else {
    query.set("server-hostname", "127.0.0.1");
    query.set("server-port", String(port));
  }
  for (const [key, value] of Object.entries(pageQuery(process.env))) query.set(key, value);
  // Automated checks only: log straight in as XLQY_TEST_ACCOUNT and enter
  // with XLQY_TEST_CHAR (the web client's startup-credential parameters).
  if (process.env.XLQY_TEST_ACCOUNT && process.env.XLQY_TEST_CHAR) {
    query.set("account", process.env.XLQY_TEST_ACCOUNT);
    query.set("password", process.env.XLQY_TEST_PASSWORD || "test-pass");
    query.set("char", process.env.XLQY_TEST_CHAR);
  }
  // Keep the window on the game: no navigation away, no popups; a page of
  // the website's guide goes to the system's browser (guide_page.js). The login
  // screen's 联网版/单机版 switch navigates to /__shell/mode/<kind>; the shell
  // relaunches itself in that mode (quitting saves and stops a local server).
  window.webContents.on("will-navigate", (event, url) => {
    const target = shellModeRequest(url);
    if (target) {
      event.preventDefault();
      if (target !== mode.kind) relaunchIn(target);
      return;
    }
    if (!url.startsWith(`${ORIGIN}${CLIENT_ROUTE}`)) event.preventDefault();
  });
  window.webContents.setWindowOpenHandler(
    guideOpener({ openExternal: (url) => shell.openExternal(url), log: (line) => console.log(line) }),
  );
  installPageHooks(window, { record: (line) => shellLog.write(line), reporter, fault: (word) => inUse.note(word) });
  // Signing out of Windows or shutting it down ends the game properly too.
  window.on("session-end", () => inUse.ended());
  const recovery = graphicsRecovery(window);
  window.webContents.on("console-message", (event) => recovery.observe(event.message));
  window.webContents.on("render-process-gone", (_event, details) => {
    if (!quitting && !leaving && !window.isDestroyed()) recovery.pageGone(details.reason);
  });
  hangWatch(window);
  pictureCheck(window);
  const loaded = window.loadURL(`${ORIGIN}${CLIENT_ROUTE}index.html?${query}`);
  loaded.catch(() => {});
  if (serverReady) await serverReady;
  console.log(`[shell] mode: ${mode.kind === "online" ? `online ${mode.wsUrl}` : "offline (bundled server)"}`);
  // A reload for the graphics card ends the first load early.
  await loaded.catch((error) => {
    if (recovery.reloads === 0) throw error;
  });
}

app.on("window-all-closed", () => app.quit());
// A proper end; not a crash, a killed process or a failed start.
app.on("quit", (_event, code) => {
  if (code === 0) inUse?.ended();
});
app.on("child-process-gone", (_event, details) => {
  console.log(`[shell] ${details.type} process gone: ${details.reason} (exit ${details.exitCode})`);
  if (abnormalExit(details)) {
    void reporter.report(details.type === "GPU" ? "gpu" : "child-process", `${details.type} process gone: ${details.reason}`, {
      extra: { type: details.type, reason: details.reason, exit_code: details.exitCode },
    });
  }
});
// A terminate signal quits like closing the window: save first.
for (const signal of ["SIGTERM", "SIGINT"]) {
  process.on(signal, () => {
    console.log(`[shell] ${signal} received`);
    app.quit();
  });
}

app.on("before-quit", (event) => {
  // Hold every quit (including the one window-all-closed fires when the
  // window is destroyed below) until the game server has saved and exited.
  if (!server || server.done) return;
  event.preventDefault();
  if (quitting) return;
  quitting = true;
  console.log("[shell] quitting: asking the game server to save and stop");
  // The server saves a character when its connection closes and only then
  // finishes draining, so close the game window (and its connection) first.
  for (const window of BrowserWindow.getAllWindows()) window.destroy();
  server.stop().finally(() => {
    console.log(`[shell] game server stopped (exit ${server.exitStatus})`);
    // Windows sends no "quit" for app.exit.
    inUse?.ended();
    // exit, not quit: never re-enter before-quit once the server is handled.
    app.exit(0);
  });
});

app.whenReady().then(() => {
  if (instanceRefusal) {
    // 最多同时运行 8 个游戏窗口 / 离线模式只能运行一个游戏窗口
    console.log(`[shell] not starting (${instanceRefusal.code}): ${instanceRefusal.message}`);
    if (process.env.XLQY_HIDE_WINDOW !== "1") {
      dialog.showErrorBox(i18n.t(shellLocale(), "仙侣奇缘"), i18n.t(shellLocale(), instanceRefusal.message));
    }
    app.exit(0);
    return;
  }
  const widenWindowForSideChat = (win) => {
    const target = win || BrowserWindow.getAllWindows()[0];
    if (!target || target.isDestroyed()) return null;
    if (!target.isMaximized() && !target.isFullScreen()) {
      const [cw, ch] = target.getContentSize();
      const bounds = target.getBounds();
      const display = screen.getDisplayMatching(bounds);
      const next = widenBoundsForSideChat({
        contentSize: { width: cw, height: ch },
        bounds,
        workArea: display ? display.workArea : undefined,
      });
      if (next.widened) target.setBounds(next.bounds);
    }
    return target;
  };
  const menu = Menu.buildFromTemplate(
    buildMenuTemplate({
      platform: process.platform,
      locale: shellLocale(),
      logFile: shellLog.file,
      openPath: (file) => void shell.openPath(file),
      showItemInFolder: (file) => shell.showItemInFolder(file),
      toggleSideChat: (win) => {
        const target = win || BrowserWindow.getAllWindows()[0];
        if (!target || target.isDestroyed()) return;
        void target.webContents
          .executeJavaScript("window.xlqySideChat && window.xlqySideChat.status ? window.xlqySideChat.status() : null")
          .then((st) => {
            if (!st) return;
            if (st.spareWidth < st.minWidth) {
              widenWindowForSideChat(target);
              return target.webContents.executeJavaScript("window.xlqySideChat && window.xlqySideChat.setOpen(true)");
            }
            return target.webContents.executeJavaScript("window.xlqySideChat && window.xlqySideChat.toggle()");
          })
          .catch(() => {});
      },
      widenForSideChat: (win) => {
        const target = widenWindowForSideChat(win);
        if (!target) return;
        void target.webContents
          .executeJavaScript("window.xlqySideChat && window.xlqySideChat.setOpen ? window.xlqySideChat.setOpen(true) : null")
          .catch(() => {});
      },
      toggleDevTools: (win) => {
        const target = win || BrowserWindow.getAllWindows()[0];
        if (target && !target.isDestroyed()) target.webContents.toggleDevTools();
      },
      reload: (win) => {
        const target = win || BrowserWindow.getAllWindows()[0];
        if (target && !target.isDestroyed()) target.webContents.reload();
      },
    }),
  );
  Menu.setApplicationMenu(menu);
  start().catch((error) => {
    if (leaving) return;
    console.error(`[shell] startup failed: ${error.message}`);
    // Automated checks (hidden window) must not block on a modal dialog.
    if (process.env.XLQY_HIDE_WINDOW !== "1") dialog.showErrorBox(
        i18n.t(shellLocale(), "仙侣奇缘"),
        i18n.tf(shellLocale(), "启动失败：${error.message}", [i18n.message(shellLocale(), error.message)]),
      );
    quitting = true;
    reportBriefly("startup", `startup failed: ${error.message}`, { level: "fatal" })
      .then(() => (server ? server.stop() : undefined))
      .finally(() => app.exit(1));
  });
});
