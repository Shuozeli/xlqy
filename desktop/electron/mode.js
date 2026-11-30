// Which game server the desktop window talks to.
//
// Online play is the default: the window connects to the configured online
// game server (baked in at package time via XLQY_SERVER_URL, or
// wss://game.example.com/ws in generic builds). `--offline` or
// XLQY_MODE=offline starts the bundled server instead (single-player,
// private SQLite save). XLQY_SERVER_URL overrides online play at runtime.
"use strict";

let buildDefaults = {};
try {
  buildDefaults = require("./build_defaults");
} catch {
  // Generic / unpackaged checkout without build-time defaults.
}

const DEFAULT_SERVER_URL = buildDefaults.DEFAULT_SERVER_URL || "wss://game.example.com/ws";

/** { kind: "offline" } or { kind: "online", wsUrl, httpBase }; throws on bad input. */
function playMode(argv = process.argv, env = process.env) {
  // An explicit flag (the login screen's switch relaunches with one) wins
  // over the environment.
  const online = argv.includes("--online");
  if (!online && (argv.includes("--offline") || env.XLQY_MODE === "offline")) return { kind: "offline" };
  if (!online && env.XLQY_MODE && env.XLQY_MODE !== "online") {
    throw new Error(`未知的 XLQY_MODE：${env.XLQY_MODE}`);
  }
  const wsUrl = env.XLQY_SERVER_URL || DEFAULT_SERVER_URL;
  let parsed;
  try {
    parsed = new URL(wsUrl);
  } catch {
    throw new Error(`服务器地址无效：${wsUrl}`);
  }
  if (!["ws:", "wss:"].includes(parsed.protocol) || parsed.pathname !== "/ws" || parsed.search) {
    throw new Error(`服务器地址必须是 ws(s)://<host>/ws：${wsUrl}`);
  }
  const httpBase = `${parsed.protocol === "wss:" ? "https:" : "http:"}//${parsed.host}`;
  return { kind: "online", wsUrl, httpBase };
}

/**
 * Display language for the page (`?locale=`), from the launcher's
 * `--locale=zh|en` argument or XLQY_LOCALE. Undefined when not chosen: the
 * game then keeps the language the player picked last (in game or on an
 * earlier start), else the system language.
 * An unknown value throws instead of silently falling back.
 */
function pageLocale(argv = process.argv, env = process.env) {
  const flag = argv.find((arg) => arg.startsWith("--locale="));
  const value = flag ? flag.slice("--locale=".length) : env.XLQY_LOCALE;
  if (!value) return undefined;
  if (value !== "zh" && value !== "en") throw new Error(`未知的界面语言：${value}`);
  return value;
}

/** `zh` for a Chinese system language tag (`zh-CN`, `zh-TW`), `en` otherwise. */
function systemLocale(tag) {
  return /^zh/i.test(tag || "") ? "zh" : "en";
}

module.exports = { playMode, pageLocale, systemLocale, DEFAULT_SERVER_URL };
