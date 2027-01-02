// XLQY launcher UI. Plain JS, no framework, no build step. All logic is in
// Rust (xlqy-launcher-core); this page polls `get_state` and calls commands.
"use strict";

const invoke = window.__TAURI__ && window.__TAURI__.core.invoke;
const $ = (id) => document.getElementById(id);

// Display language from the launcher settings (`locale`). Until the player
// chooses one (null), the system language: Chinese for zh-*, English
// otherwise. Tables: i18n.js (generated from data/i18n/en).
const systemLocale = /^zh/i.test(navigator.language || "") ? "zh" : "en";
// The page's static text is Chinese: the first render translates it when the
// launcher language is English (also when that comes from the system).
let uiLocale = "zh";
const i18n = window.xlqyI18n;
const T = (source) => i18n.t(uiLocale, source);
const TF = (source, values) => i18n.tf(uiLocale, source, values);
const M = (text) => i18n.message(uiLocale, text);

function translateStatic() {
  for (const el of document.querySelectorAll("[data-i18n]")) el.textContent = T(el.dataset.i18n);
  document.title = T("仙侣奇缘2 启动器");
}

function mb(bytes) {
  return (bytes / 1048576).toFixed(1);
}

function eta(secs) {
  if (secs == null) return "—";
  if (secs < 60) return TF("${secs} 秒", [secs]);
  if (secs < 3600) return TF("${Math.floor(secs / 60)} 分 ${secs % 60} 秒", [Math.floor(secs / 60), secs % 60]);
  return TF("${Math.floor(secs / 3600)} 小时 ${Math.floor((secs % 3600) / 60)} 分", [
    Math.floor(secs / 3600),
    Math.floor((secs % 3600) / 60),
  ]);
}

let setupDirEdited = false;
let setupOk = false;
let setupNote = "";

function render(s) {
  const locale = s.locale || systemLocale;
  if (locale !== uiLocale) {
    uiLocale = locale;
    translateStatic();
  }
  const setup = s.mode === "setup";
  $("setup-location").hidden = !setup || s.setup_started;
  $("game-location").hidden = setup;
  $("main-actions").hidden = setup;
  if (setup) renderSetup(s);
  $("title").textContent = setup ? T("仙侣奇缘2 安装程序") : T("仙侣奇缘2");
  const restart = $("restart");
  restart.hidden = !s.launcher_updated;
  if (s.launcher_updated) restart.textContent = TF("立即重启（启动器 ${s.launcher_updated}）", [s.launcher_updated]);
  $("installed").textContent = s.installed_version
    ? TF("已安装 ${s.installed_version}", [s.installed_version]) +
      (s.running ? T(" · 游戏运行中") : "") +
      (s.offline ? T(" · 离线") : "")
    : T("尚未安装");
  $("channel").textContent = s.channel;
  $("locale").value = locale;
  $("dir").value = s.install_dir;
  const status = $("status");
  status.textContent = M(s.message);
  status.classList.toggle("error", s.error);
  // Errors and offline checks: where the log is, and a 复制日志 shortcut.
  $("error-help").hidden = !(s.error || (s.offline && !s.busy));
  $("log-path").textContent = TF("日志文件：${s.log_file}", [s.log_file]);
  // Byte progress also while the update fetches its (multi-MB) manifest, but
  // not before the size of the work is known.
  const active =
    s.busy &&
    s.total_bytes > 0 &&
    ["checking", "downloading", "seeding", "writing", "verifying", "optimizing", "pictures", "committing"].includes(s.phase);
  $("progress").value = s.total_bytes ? Math.round((s.done_bytes / s.total_bytes) * 1000) : 0;
  const retrying = s.busy && s.retries > 0 ? " · " + TF("网络较慢，正在重试（第 ${s.retries} 次）", [s.retries]) : "";
  $("detail").textContent =
    (active
      ? TF("${s.phase_zh}：${mb(s.done_bytes)} MB / ${mb(s.total_bytes)} MB · ${mb(s.speed_bps)} MB/秒 · 剩余 ${eta(s.eta_secs)}", [
          M(s.phase_zh),
          mb(s.done_bytes),
          mb(s.total_bytes),
          mb(s.speed_bps),
          eta(s.eta_secs),
        ])
      : s.busy ? TF("${s.phase_zh}……", [M(s.phase_zh)]) : "—") + retrying;
  const play = $("play");
  const wantsUpdate = !s.installed_version || (s.update_available && !s.running);
  play.textContent = T(!s.installed_version ? "安装游戏" : s.update_available && !s.running ? "更新并开始" : "开始游戏");
  // Root-key mismatch: no download can ever succeed with this launcher;
  // keep the message, never offer 安装/更新 again (an installed game still starts).
  if (s.root_mismatch && !s.installed_version) play.textContent = T("无法安装");
  // During the update check an installed game can start right away (a slow
  // network must not hold the player back), unless an update is already known
  // and the button says "更新并开始" (never silently launch an outdated binary).
  const playBusy = s.busy && !(s.checking && s.installed_version && !wantsUpdate);
  // While the game runs, 开始游戏 opens another game window (多开); an
  // update waits until every window is closed.
  play.disabled = playBusy || (s.root_mismatch && !s.installed_version);
  // A check that could not reach the server: 检查更新 becomes 重试.
  $("update").textContent = T(s.offline && !s.busy ? "重试" : "检查更新");
  $("update").disabled = s.busy;
  $("repair").disabled = s.busy || !s.installed_version || s.running;
  // Moving or uninstalling needs every game window closed and no job.
  $("move-dir").disabled = s.busy || s.running || s.uninstalled;
  $("uninstall").disabled = s.busy || s.running || s.uninstalled;
  if (s.uninstalled) for (const id of ["play", "update", "repair"]) $(id).disabled = true;
  $("cancel").hidden = !s.busy;
  $("files").disabled = s.uninstalled || s.running;
}

// ---- 安装位置 (Setup) ----

function renderSetup(s) {
  const fixed = s.install_dir_installed;
  if (!setupDirEdited) $("setup-dir").value = s.install_dir;
  $("setup-dir").readOnly = fixed || s.busy;
  $("setup-browse").disabled = fixed || s.busy;
  $("setup-install").disabled = s.busy || !setupOk;
  $("setup-files").disabled = s.busy;
  $("setup-check").textContent = setupNote;
}

let checkTimer = null;

/** Check the typed / picked folder; the 安装 button follows the result. */
async function checkSetupDir() {
  const dir = $("setup-dir").value;
  try {
    const note = M(await invoke("check_install_dir", { path: dir }));
    const s = await invoke("get_state");
    setupNote = s.install_dir_installed
      ? T("游戏已经装在这里，安装程序会保留这个位置。以后要换位置，请在启动器里用“移动游戏目录”。")
      : note;
    setupOk = true;
    $("setup-check").classList.remove("error");
  } catch (e) {
    setupNote = M(String(e));
    setupOk = false;
    $("setup-check").classList.add("error");
  }
  $("setup-check").textContent = setupNote;
  $("setup-install").disabled = !setupOk;
  return setupOk;
}

function scheduleCheck() {
  setupDirEdited = true;
  setupOk = false;
  $("setup-install").disabled = true;
  clearTimeout(checkTimer);
  checkTimer = setTimeout(checkSetupDir, 400);
}

async function browseSetupDir() {
  try {
    const picked = await invoke("pick_folder", { start: $("setup-dir").value });
    if (!picked) return;
    $("setup-dir").value = picked;
    setupDirEdited = true;
    await checkSetupDir();
  } catch (e) {
    $("status").textContent = M(String(e));
  }
}

async function startSetup() {
  if (!(await checkSetupDir())) return;
  await call("start_setup", { path: $("setup-dir").value });
}

// ---- 确认框（移动游戏目录 / 卸载 / 从文件安装） ----

let confirmResolve = null;

/** Modal question; resolves to { ok, other, checked }. */
function ask({ title, text, ok, other, check }) {
  $("confirm-title").textContent = title;
  $("confirm-text").textContent = text;
  $("confirm-ok").textContent = ok;
  $("confirm-other").hidden = !other;
  $("confirm-other").textContent = other || "";
  $("confirm-option").hidden = !check;
  $("confirm-check").checked = false;
  $("confirm-check-label").textContent = check || "";
  $("confirm-panel").hidden = false;
  $("confirm-cancel").focus();
  return new Promise((resolve) => (confirmResolve = resolve));
}

function answer(ok, other = false) {
  $("confirm-panel").hidden = true;
  const resolve = confirmResolve;
  confirmResolve = null;
  if (resolve) resolve({ ok, other, checked: $("confirm-check").checked });
}

// ---- 从文件安装 ----

const FILES_HELP =
  "群文件里有三种，名字都以 .xlqy 结尾：\n· 新装：选「素材包」和「程序」，两个可以一起选，也可以分两次选。\n· 已经装了上一版：选「更新」。\n· 装了更早的版本，或者装坏了：选「程序」。\n文件会先核对签名。已经有的不再复制，还缺的会先告诉你有多大。详细步骤在官网的下载页。";

async function onFiles() {
  const reply = await ask({ title: T("从文件安装"), text: T(FILES_HELP), ok: T("选择文件…") });
  if (reply.ok) await chooseFiles();
}

async function chooseFiles() {
  let paths;
  try {
    paths = await invoke("pick_files");
  } catch (e) {
    $("status").textContent = M(String(e));
    return;
  }
  if (!paths.length) return;
  pendingLaunch = false;
  launchEpoch += 1;
  await call("install_files", { paths });
}

let filesAsked = false;

/** The files lack something: download it, or pick another file. */
async function askAboutFiles(s) {
  if (filesAsked || s.busy || !s.files_missing || !$("confirm-panel").hidden) return;
  filesAsked = true;
  const reply = await ask({
    title: T("从文件安装"),
    text: M(s.message) + "\n" + T("可以从网上下载缺少的部分，也可以再选一个文件，例如「素材包」。"),
    ok: TF("下载 ${s.files_missing} MB", [s.files_missing]),
    other: T("再选一个文件…"),
  });
  await call("answer_files", { download: reply.ok });
  filesAsked = false;
  if (reply.other) await chooseFiles();
}

async function onMove() {
  const s = await invoke("get_state");
  let picked;
  try {
    picked = await invoke("pick_folder", { start: s.install_dir });
  } catch (e) {
    $("status").textContent = M(String(e));
    return;
  }
  if (!picked) return;
  const from = s.install_dir;
  const to = picked;
  const reply = await ask({
    title: T("移动游戏目录"),
    text: TF("把游戏从\n${from}\n移动到\n${to}\n移动时不能开始游戏，可以随时取消。存档不在游戏目录里，不受影响。", [from, to]),
    ok: T("开始移动"),
  });
  if (reply.ok) await call("move_game_dir", { path: to });
}

async function onUninstall() {
  const s = await invoke("get_state");
  const dir = s.install_dir;
  const first = await ask({
    title: T("卸载"),
    text: TF("确定要卸载仙侣奇缘2吗？\n游戏文件（${dir}）和启动器都会被删除。\n存档默认保留，以后重新安装还能继续玩。", [dir]),
    ok: T("卸载"),
    check: T("同时删除存档（无法恢复）"),
  });
  if (!first.ok) return;
  if (first.checked) {
    const sure = await ask({ title: T("删除存档"), text: T("存档删除后无法恢复。确定要删除存档吗？"), ok: T("删除存档并卸载") });
    if (!sure.ok) return;
  }
  await call("uninstall_game", { deleteSaves: first.checked });
}

async function refresh() {
  try {
    render(await invoke("get_state"));
  } catch (e) {
    $("status").textContent = TF("界面错误：${e}", [M(String(e))]);
  }
}

async function call(cmd, args) {
  let ok = false;
  try {
    const result = await invoke(cmd, args);
    if (typeof result === "string") $("status").textContent = M(result);
    ok = true;
  } catch (e) {
    $("status").textContent = M(String(e));
    $("status").classList.add("error");
  }
  refresh();
  return ok;
}

let pendingLaunch = false;
let launchEpoch = 0;
let playInFlight = false;

async function onPlay() {
  if (playInFlight) return;
  playInFlight = true;
  try {
    const s = await invoke("get_state");
    if (s.root_mismatch) return s.installed_version ? call("launch_game") : undefined;
    const wantsUpdate = !s.installed_version || (s.update_available && !s.running);
    if (s.busy) {
      return s.checking && s.installed_version && !wantsUpdate ? call("launch_game") : undefined;
    }
    // An update is refused while any game window runs: open one more window
    // with the installed version instead.
    if (wantsUpdate) {
      const ok = await call("install_or_update");
      if (ok) {
        launchEpoch += 1;
        pendingLaunch = true;
      }
      return ok;
    }
    return call("launch_game");
  } finally {
    playInFlight = false;
  }
}

async function poll() {
  const epoch = launchEpoch;
  const s = await invoke("get_state");
  render(s);
  askAboutFiles(s);
  if (pendingLaunch && epoch === launchEpoch && !s.busy) {
    pendingLaunch = false;
    if (!s.error && s.installed_version) await call("launch_game");
  }
}

// ---- 查看日志 / 复制日志 ----

let logView = null;

function logNote(text, error) {
  $("log-note").textContent = text;
  $("log-note").classList.toggle("error", !!error);
}

function showLogView(view) {
  logView = view;
  $("log-header").textContent = view.header;
  const box = $("log-lines");
  box.textContent = "";
  for (const section of view.sections) {
    const title = document.createElement("div");
    title.className = "section";
    title.textContent = `---- ${section.title} ----`;
    box.appendChild(title);
    for (const line of section.lines) {
      const row = document.createElement("div");
      if (line.level !== "info") row.className = line.level;
      row.textContent = line.text;
      box.appendChild(row);
    }
  }
  // Newest last: show the end of the log.
  const body = $("log-body");
  body.scrollTop = body.scrollHeight;
}

async function openLogs() {
  $("log-panel").hidden = false;
  logNote(T("正在读取日志……"));
  try {
    showLogView(await invoke("get_diagnostics"));
    logNote("");
  } catch (e) {
    logNote(M(String(e)), true);
  }
  $("log-copy").focus();
}

function closeLogs() {
  $("log-panel").hidden = true;
}

/** Plain-text fallback when the native clipboard is unavailable. */
async function copyFallback(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const area = document.createElement("textarea");
    area.value = text;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    let ok = false;
    try {
      ok = document.execCommand("copy");
    } catch {
      ok = false;
    }
    area.remove();
    return ok;
  }
}

async function copyLogs() {
  try {
    const msg = await invoke("copy_logs");
    logNote(M(msg));
    return true;
  } catch (e) {
    if (!logView) {
      try {
        logView = await invoke("get_diagnostics");
      } catch {
        logView = null;
      }
    }
    if (logView && (await copyFallback(logView.text))) {
      logNote(T("日志已复制到剪贴板，可以直接粘贴到 QQ 群或发给客服。"));
      return true;
    }
    logNote(T("复制失败，请在上面选中文字后手动复制（Ctrl+C / ⌘C）。"), true);
    return false;
  }
}

/** 复制日志 next to an error: copy without opening the panel first. */
async function copyLogsInline() {
  const ok = await copyLogs();
  $("status").textContent = $("log-note").textContent;
  if (!ok) await openLogs();
}

async function openLogFolder() {
  try {
    await invoke("open_log_folder");
  } catch (e) {
    logNote(M(String(e)), true);
  }
}

function bind() {
  $("logs").addEventListener("click", openLogs);
  $("show-logs-inline").addEventListener("click", openLogs);
  $("copy-logs-inline").addEventListener("click", copyLogsInline);
  $("log-copy").addEventListener("click", copyLogs);
  $("log-folder").addEventListener("click", openLogFolder);
  $("log-close").addEventListener("click", closeLogs);
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !$("log-panel").hidden) closeLogs();
  });
  $("play").addEventListener("click", onPlay);
  $("update").addEventListener("click", () => call("check_update"));
  $("repair").addEventListener("click", () => call("verify_repair"));
  $("cancel").addEventListener("click", () => {
    pendingLaunch = false;
    launchEpoch += 1;
    call("cancel");
  });
  $("restart").addEventListener("click", () => call("restart_launcher"));
  $("locale").addEventListener("change", () => call("set_locale", { locale: $("locale").value }));
  $("setup-dir").addEventListener("input", scheduleCheck);
  $("setup-browse").addEventListener("click", browseSetupDir);
  $("setup-install").addEventListener("click", startSetup);
  $("move-dir").addEventListener("click", onMove);
  $("uninstall").addEventListener("click", onUninstall);
  $("confirm-ok").addEventListener("click", () => answer(true));
  $("confirm-other").addEventListener("click", () => answer(false, true));
  $("confirm-cancel").addEventListener("click", () => answer(false));
  $("files").addEventListener("click", onFiles);
  $("setup-files").addEventListener("click", onFiles);
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !$("confirm-panel").hidden) answer(false);
  });
}

// ---- headless self-test (xlqy-launcher --selftest <dir>) ----

const FONT = getComputedStyle(document.documentElement).getPropertyValue("--font").trim();
const SAMPLE = ["仙", "侣", "奇", "缘", "启", "动", "器", "龍", "鳳"];
const UNASSIGNED = "͸"; // unassigned code point: renders as .notdef / nothing

function glyphBitmap(ch, size = 48) {
  const c = document.createElement("canvas");
  c.width = c.height = size + 16;
  const g = c.getContext("2d");
  g.fillStyle = "#fff";
  g.fillRect(0, 0, c.width, c.height);
  g.fillStyle = "#000";
  g.font = `${size}px ${FONT}`;
  g.textBaseline = "top";
  g.fillText(ch, 8, 8);
  const px = g.getImageData(0, 0, c.width, c.height).data;
  let ink = 0;
  let hash = 0;
  for (let i = 0; i < px.length; i += 4) {
    const dark = px[i] < 128 ? 1 : 0;
    ink += dark;
    hash = (hash * 31 + dark * (i + 1)) >>> 0;
  }
  return { ink, hash, width: g.measureText(ch).width };
}

function renderSample(lines) {
  const c = document.createElement("canvas");
  c.width = 760;
  c.height = 60 + lines.length * 30;
  const g = c.getContext("2d");
  g.fillStyle = "#1d1a24";
  g.fillRect(0, 0, c.width, c.height);
  g.fillStyle = "#f2ecdf";
  g.textBaseline = "top";
  g.font = `32px ${FONT}`;
  g.fillText("仙侣奇缘2 启动器", 24, 16);
  g.font = `18px ${FONT}`;
  lines.forEach((t, i) => g.fillText(t, 24, 64 + i * 30));
  return new Promise((resolve) => c.toBlob(resolve, "image/png"));
}

/** 查看日志 opens with the diagnostic header; 复制日志 puts exactly that
 * text on the clipboard (the user's clipboard is restored afterwards). */
async function selftestLogs() {
  const lines = [];
  // An error state shows where the log is and the 复制日志 shortcut.
  const s = await invoke("get_state");
  render({ ...s, error: true, message: "selftest: simulated failure" });
  const help = !$("error-help").hidden && $("log-path").textContent.includes("launcher.log") && !$("copy-logs-inline").hidden;
  lines.push(`ui-logs-error-help: ${help ? "ok" : "BAD"} ${$("log-path").textContent}`);
  render(s);
  $("logs").click();
  for (let i = 0; i < 50 && !logView; i++) await new Promise((r) => setTimeout(r, 100));
  const open = !$("log-panel").hidden;
  const header = $("log-header").textContent;
  const fields = ["launcher:", "game:", "channel:", "os:", "arch:", "install_dir:", "mirrors (primary):", "mirrors (backup):", "launcher_log:"];
  const headerOk = fields.every((f) => header.includes(`\n${f} `));
  const rows = $("log-lines").children.length;
  lines.push(`ui-logs-panel: open=${open} header=${headerOk ? "ok" : "BAD"} rows=${rows} buttons=${["log-copy", "log-folder", "log-close"].map((id) => $(id).textContent).join("/")}`);
  let saved = null;
  try {
    saved = await invoke("selftest_clipboard_read");
  } catch {
    saved = null;
  }
  const shown = logView ? logView.text : "";
  const copied = await copyLogs();
  let clip = "";
  try {
    clip = await invoke("selftest_clipboard_read");
  } catch (e) {
    clip = `read failed: ${e}`;
  }
  const noTime = (t) => t.replace(/^time: .*$/m, "");
  const copyOk = copied && clip.startsWith("XLQY launcher diagnostics\n") && noTime(clip) === noTime(shown);
  lines.push(`ui-logs-copy: ${copyOk ? "ok" : "BAD"} bytes=${clip.length} note=${$("log-note").textContent}`);
  const leak = /\/Users\/[^/~\s]+|[A-Za-z]:\\Users\\/.test(clip);
  lines.push(`ui-logs-redacted: ${leak ? "BAD (home path)" : "ok"}`);
  try {
    await invoke("selftest_clipboard_write", { text: saved == null ? "" : saved });
  } catch {
    // best effort
  }
  $("log-close").click();
  const closed = $("log-panel").hidden;
  lines.push(`ui-logs-close: ${closed ? "ok" : "BAD"}`);
  return { ok: help && open && headerOk && copyOk && !leak && closed, lines };
}

/** 安装位置 wiring: the Setup panel renders, the real check command
 * accepts a fresh folder and refuses a drive root with a Chinese reason,
 * and the 卸载 question offers to keep the saves (unchecked = keep). */
async function selftestLocation(s) {
  const lines = [];
  render({ ...s, mode: "setup", setup_started: false, install_dir_installed: false });
  const setupShown = !$("setup-location").hidden && $("game-location").hidden && $("main-actions").hidden;
  const setupLabels = ["setup-browse", "setup-install", "setup-files"].map((id) => $(id).textContent);
  const labelsOk = setupLabels[0] === T("更改…") && setupLabels[1] === T("安装") && setupLabels[2] === T("从文件安装…");
  render(s);
  const normalShown = $("setup-location").hidden && !$("game-location").hidden;
  let rootRefused = false;
  let rootReason = "";
  try {
    await invoke("check_install_dir", { path: /windows/i.test(navigator.userAgent) ? "C:\\" : "/" });
  } catch (e) {
    rootReason = String(e);
    rootRefused = rootReason.includes("根目录");
  }
  let freshOk = false;
  let freshNote = "";
  try {
    freshNote = await invoke("check_install_dir", { path: s.install_dir });
    freshOk = true;
  } catch (e) {
    freshNote = String(e);
  }
  const pending = ask({ title: T("卸载"), text: "selftest", ok: T("卸载"), check: T("同时删除存档（无法恢复）") });
  const keepDefault = !$("confirm-option").hidden && !$("confirm-check").checked;
  $("confirm-cancel").click();
  const reply = await pending;
  const closed = $("confirm-panel").hidden && !reply.ok;
  lines.push(`ui-location-setup: ${setupShown && labelsOk ? "ok" : "BAD"} ${setupLabels.join(" / ")}`);
  lines.push(`ui-location-normal: ${normalShown ? "ok" : "BAD"}`);
  lines.push(`ui-location-root-refused: ${rootRefused ? "ok" : "BAD"} ${rootReason}`);
  lines.push(`ui-location-check: ${freshOk ? "ok" : "note"} ${freshNote}`);
  const files = await selftestFiles();
  lines.push(...files.lines);
  lines.push(`ui-uninstall-keeps-saves-by-default: ${keepDefault && closed ? "ok" : "BAD"}`);
  // The current folder may legitimately fail (a full disk on the test
  // machine): only the wiring checks decide.
  return { ok: setupShown && labelsOk && normalShown && rootRefused && keepDefault && closed && files.ok, lines };
}

/** 从文件安装: the explanation, the question with its three answers, and
 * everything of the page inside the window. */
async function selftestFiles() {
  const s = await invoke("get_state");
  const inside = (id) => {
    const box = $(id).getBoundingClientRect();
    return box.width > 0 && box.right <= innerWidth && box.bottom <= innerHeight;
  };
  render({ ...s, busy: true, launcher_updated: "0.0.0" });
  const page = ["play", "update", "repair", "files", "cancel", "restart", "logs"];
  const outside = page.filter((id) => !inside(id));
  render(s);
  $("files").disabled = false;
  $("files").click();
  const help = !$("confirm-panel").hidden && inside("confirm-ok") && $("confirm-other").hidden;
  $("confirm-cancel").click();
  await new Promise((resolve) => setTimeout(resolve, 0));
  const pending = ask({ title: "selftest", text: "selftest", ok: TF("下载 ${s.files_missing} MB", ["230"]), other: T("再选一个文件…") });
  const labels = ["confirm-ok", "confirm-other", "confirm-cancel"].map((id) => $(id).textContent);
  $("confirm-other").click();
  const reply = await pending;
  const question = !reply.ok && reply.other && $("confirm-panel").hidden;
  render(s);
  const ok = !outside.length && help && question;
  return {
    ok,
    lines: [
      `ui-files-page: ${outside.length ? `BAD outside the window: ${outside.join(", ")}` : "ok"}`,
      `ui-files-help: ${help ? "ok" : "BAD"}`,
      `ui-files-question: ${question ? "ok" : "BAD"} ${labels.join(" / ")}`,
    ],
  };
}

async function selftest() {
  const lines = [`userAgent: ${navigator.userAgent}`, `font-stack: ${FONT}`];
  const ref = glyphBitmap(UNASSIGNED);
  const glyphs = SAMPLE.map((ch) => ({ ch, ...glyphBitmap(ch) }));
  let ok = true;
  for (const g of glyphs) {
    const good = g.ink > 50 && g.hash !== ref.hash && g.width >= 40;
    ok = ok && good;
    lines.push(`${g.ch} ink=${g.ink} width=${g.width.toFixed(1)} ${good ? "ok" : "BAD"}`);
  }
  const distinct = new Set(glyphs.map((g) => g.hash)).size === glyphs.length;
  ok = ok && distinct;
  lines.push(`distinct-glyphs: ${distinct ? "yes" : "NO"}`);
  // UI check: real commands and the rendered Chinese controls.
  const s = await invoke("get_state");
  render(s);
  const labels = ["play", "update", "repair", "move-dir", "uninstall"].map((id) => $(id).textContent);
  const expect = ["开始游戏", "安装游戏", "更新并开始"].map(T);
  const uiOk =
    expect.includes(labels[0]) &&
    labels[1] === T("检查更新") &&
    labels[2] === T("验证并修复") &&
    labels[3] === T("移动游戏目录…") &&
    labels[4] === T("卸载");
  ok = ok && uiOk;
  lines.push(`ui-buttons: ${labels.join(" / ")} ${uiOk ? "ok" : "BAD"}`);
  lines.push(`ui-installed: ${$("installed").textContent}`);
  lines.push(`ui-install-dir: ${s.install_dir}`);
  lines.push(`ui-state: installed_seq=${s.installed_seq} running=${s.running} phase=${s.phase}`);
  lines.push(`ui-play: ${$("play").disabled ? "disabled" : "enabled"}`);
  const location = await selftestLocation(s);
  ok = ok && location.ok;
  lines.push(...location.lines);
  const logs = await selftestLogs();
  ok = ok && logs.ok;
  lines.push(...logs.lines);
  lines.push(ok ? "RESULT: PASS" : "RESULT: FAIL");
  const names = labels.join(" · ");
  const sample = [`界面：${names}`, $("installed").textContent, `对照（未分配码位）：[${UNASSIGNED}]`];
  const png = new Uint8Array(await (await renderSample(sample)).arrayBuffer());
  await invoke("selftest_png", png);
  await invoke("selftest_report", { ok, report: lines.join("\n") });
}

async function init() {
  bind();
  if (!invoke) return; // opened as a plain HTML file
  $("version").textContent = await invoke("app_version");
  if (await invoke("selftest_enabled")) return selftest();
  await refresh();
  const first = await invoke("get_state");
  if (first.mode === "setup") await checkSetupDir();
  setInterval(poll, 400);
}

init();
