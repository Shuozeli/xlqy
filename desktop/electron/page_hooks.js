// Page console, crash/hang logging and the automated-check hooks of the
// game window. The console always goes to the log file; XLQY_LOG_CONSOLE=1
// also prints it (automated checks read stdout).
//
// Automated checks (all keyed on the page's console lines):
// - XLQY_CAPTURE_PNG=<file>: save what the window shows XLQY_CAPTURE_DELAY_MS
//   (default 5000) after the first line containing XLQY_CAPTURE_ON (default
//   "[map]"), and log the share of non-black pixels.
// - XLQY_TEST_QUIT=1: choose 退出游戏 in the exit popup after the map loads.
// - XLQY_TEST_DROP_SOCKET=1: drop the game socket after the map loads (the
//   page's debug-simulation hook), like a network failure.
"use strict";

const fs = require("node:fs");
const { abnormalExit } = require("./crash_report");

/** Share (0..1) of pixels in a BGRA bitmap that are not near-black. */
function nonBlackShare(bitmap) {
  const pixels = Math.floor(bitmap.length / 4);
  if (pixels === 0) return 0;
  let lit = 0;
  for (let offset = 0; offset + 3 < bitmap.length; offset += 4) {
    if (bitmap[offset] > 16 || bitmap[offset + 1] > 16 || bitmap[offset + 2] > 16) lit += 1;
  }
  return lit / pixels;
}

/** Run `action` once, `delayMs` after the first console line containing `marker`. */
function once(window, marker, delayMs, action) {
  let fired = false;
  window.webContents.on("console-message", (event) => {
    if (fired || !event.message.includes(marker)) return;
    fired = true;
    setTimeout(() => {
      if (!window.isDestroyed()) action();
    }, delayMs);
  });
}

/** Query parameters the page needs for the enabled hooks. */
function pageQuery(env) {
  // xlqy_disconnect exists only on debug-simulation pages.
  return env.XLQY_TEST_DROP_SOCKET === "1" ? { "debug-simulation": "1" } : {};
}

/** The page could not read one of the launcher's picture packs (client
 * `package_source::pack_unusable`). */
const PACK_UNUSABLE = /^\[assets\] pack \S.* unusable/;

/** A hang is reported once the page stays unresponsive this long. */
const HANG_REPORT_MS = 10_000;

/**
 * `reporter` (crash_report.js ShellReporter, optional): renderer crashes and
 * hangs become reports, and the page's 发送错误报告 marker line is applied.
 * `fault` gets a word when the page crashes or cannot read a picture pack
 * (inuse.js).
 */
function installPageHooks(window, { env = process.env, log = console.log, record, reporter = null, fault = () => {}, timers = { setTimeout, clearTimeout } }) {
  const contents = window.webContents;
  const printConsole = env.XLQY_LOG_CONSOLE === "1";
  contents.on("console-message", (event) => {
    const line = `[page:${event.level}] ${event.message}`;
    if (reporter) {
      reporter.observeMarker(event.message);
      reporter.observeCard(event.message);
    }
    if (PACK_UNUSABLE.test(event.message)) fault("picture");
    if (printConsole) log(line);
    else record(line);
  });
  contents.on("did-fail-load", (_event, code, description, url) => {
    log(`[page:load-failed] ${code} ${description} ${url}`);
    if (reporter) void reporter.report("page-load", `game page failed to load: ${code} ${description}`, { extra: { url } });
  });
  contents.on("render-process-gone", (_event, details) => {
    log(`[shell] game page process gone: ${details.reason} (exit ${details.exitCode})`);
    if (abnormalExit(details)) fault("crashed");
    if (reporter && abnormalExit(details)) {
      void reporter.report("renderer", `game page process gone: ${details.reason}`, {
        level: "fatal",
        extra: { reason: details.reason, exit_code: details.exitCode },
      });
    }
  });
  let hang = null;
  contents.on("unresponsive", () => {
    log("[shell] game page unresponsive");
    if (reporter && !hang) {
      hang = timers.setTimeout(() => {
        void reporter.report("hang", `game page unresponsive for ${HANG_REPORT_MS / 1000} s`, { level: "warning" });
      }, HANG_REPORT_MS);
    }
  });
  contents.on("responsive", () => {
    log("[shell] game page responsive again");
    if (hang) timers.clearTimeout(hang);
    hang = null;
  });

  if (env.XLQY_CAPTURE_PNG) {
    once(window, env.XLQY_CAPTURE_ON || "[map]", Number(env.XLQY_CAPTURE_DELAY_MS || 5000), async () => {
      const image = await contents.capturePage();
      fs.writeFileSync(env.XLQY_CAPTURE_PNG, image.toPNG());
      const { width, height } = image.getSize();
      const share = (nonBlackShare(image.toBitmap()) * 100).toFixed(1);
      log(`[shell] captured ${width}x${height} nonblack=${share}%`);
    });
  }
  if (env.XLQY_TEST_QUIT === "1") {
    once(window, "[map]", 3000, () => {
      log("[shell] test: choosing 退出游戏");
      contents.executeJavaScript("window.xlqy_ui('exit:quit')").catch(() => {});
    });
  }
  if (env.XLQY_TEST_DROP_SOCKET === "1") {
    once(window, "[map]", Number(env.XLQY_TEST_DROP_DELAY_MS || 5000), () => {
      log("[shell] test: dropping the game socket");
      contents.executeJavaScript("window.xlqy_disconnect()").catch(() => {});
    });
  }
}

module.exports = { installPageHooks, pageQuery, nonBlackShare, HANG_REPORT_MS };
