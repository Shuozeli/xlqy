// Error reporting of the desktop shell (docs/architecture/client-observability.md).
//
// The game page reports its own errors (client/web/observe: the pinned
// Sentry browser SDK inlined into the page; this shell only fills the
// page's xlqy-sentry-* metas, see pageMetas). The main process has no
// browser SDK: @sentry/electron needs its preload/IPC bridge in the
// sandboxed, context-isolated window and node_modules in the package, so
// main-process problems (uncaught exceptions, renderer and GPU process
// crashes, hangs, an unexpected game-server exit, a failed start) go out as
// plain Sentry event envelopes to the same DSN host (GlitchTip's
// /api/<project>/envelope/, key in the query like the SDK), with the last ~100
// shell log lines as breadcrumbs. Same privacy rules as the page: no query
// strings, secrets, IPs or names; an anonymous per-install id only.
//
// Configuration: XLQY_SENTRY_DSN / XLQY_SENTRY_ENVIRONMENT /
// XLQY_SENTRY_RELEASE at package time (baked into build_defaults.js by
// package.js) or in the environment (development). Empty DSN: nothing is
// sent, the page metas stay empty.
//
// 发送错误报告: the page prints "[observe] error reports on|off" whenever the
// player's choice is applied; the shell remembers it in
// <userData>/error-reports-off and honours it at once and on later starts.
//
// Pure Node (no Electron) so it can be unit tested with `node --test`.
"use strict";

const path = require("node:path");

const MARKER = "[observe] error reports ";
const CARD_LINE = "[gpu] card: ";
const OPT_OUT_FILE = "error-reports-off";
const DEVICE_FILE = "error-report-id";
const BREADCRUMB_LIMIT = 100;
const SESSION_EVENT_LIMIT = 20;
// Process ends that are part of normal operation (quit, reload).
const NORMAL_EXITS = new Set(["clean-exit", "killed"]);
const SECRET_PAIR =
  /\b(account|password|passwd|pwd|char|token|resume[-_]?token|remembered[-_]?login|login[-_]?token|authorization|cookie|secret)(["']?\s*[:=]\s*["']?)([^\s&"',;}]+)/gi;
const URL_IN_TEXT = /\b((?:https?|wss?):\/\/[^\s"'<>?#]+)[?#][^\s"'<>]*/gi;
const IPV4 = /\b(?:\d{1,3}\.){3}\d{1,3}\b/g;
// Chat text never leaves the device (the page console may carry it).
const CHAT_LINE = /(?:\[page:[^\]]*\]\s*)?\[(chat|whisper|say|team|guild|world|private|私聊|聊天)[^\]]*\]/i;
// Home directories in paths (user names).
const HOME_PATH = /(\/Users\/|\/home\/|[A-Za-z]:\\Users\\)[^/\\\s]+/g;

function isChatLine(line) {
  return CHAT_LINE.test(String(line || ""));
}

/** `{ dsn, environment, release, envelopeUrl }` or null (no / invalid DSN: reporting off). */
function reportingConfig({ env = process.env, defaults = {}, version = "0.0.0" } = {}) {
  const dsn = String(env.XLQY_SENTRY_DSN || defaults.SENTRY_DSN || "").trim();
  const parsed = parseDsn(dsn);
  if (!parsed) return null;
  return {
    dsn: parsed.canonical,
    envelopeUrl: parsed.envelopeUrl,
    environment: String(env.XLQY_SENTRY_ENVIRONMENT || defaults.SENTRY_ENVIRONMENT || "production").trim(),
    release: String(env.XLQY_SENTRY_RELEASE || defaults.SENTRY_RELEASE || `xlqy@${version}+dev`).trim(),
  };
}

function parseDsn(dsn) {
  let url;
  try {
    url = new URL(dsn);
  } catch {
    return null;
  }
  const segments = url.pathname.replace(/\/+$/, "").split("/");
  const projectId = segments.pop();
  if (!/^https?:$/.test(url.protocol) || !url.username || !/^\d+$/.test(projectId || "")) return null;
  const prefix = `${url.protocol}//${url.host}${segments.join("/")}`;
  return {
    canonical: `${url.protocol}//${url.username}@${url.host}${segments.join("/")}/${projectId}`,
    envelopeUrl: `${prefix}/api/${projectId}/envelope/?sentry_version=7&sentry_key=${encodeURIComponent(url.username)}`,
  };
}

function escapeAttribute(value) {
  return String(value).replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");
}

/** The page with its xlqy-sentry-* metas filled in (unchanged when reporting is off). */
function pageMetas(html, config) {
  if (!config) return html;
  const values = { dsn: config.dsn, environment: config.environment, release: config.release };
  let out = html;
  for (const [name, value] of Object.entries(values)) {
    out = out.replace(`<meta name="xlqy-sentry-${name}" content="">`, `<meta name="xlqy-sentry-${name}" content="${escapeAttribute(value)}">`);
  }
  return out;
}

/** A log line without URL queries, secrets, IPv4 addresses or home-directory names. */
function scrubLine(line) {
  return String(line)
    .replace(URL_IN_TEXT, "$1")
    .replace(SECRET_PAIR, (_all, key, separator) => `${key}${separator}[redacted]`)
    .replace(IPV4, "[ip]")
    .replace(HOME_PATH, "$1~");
}

function hex(bytes) {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

/** One event envelope (header, item header, event; newline separated). */
function buildEnvelope(event, dsn, sentAt) {
  const header = { event_id: event.event_id, sent_at: sentAt, dsn, sdk: { name: "xlqy.electron-shell", version: "1" } };
  return `${JSON.stringify(header)}\n${JSON.stringify({ type: "event" })}\n${JSON.stringify(event)}\n`;
}

class ShellReporter {
  /**
   * `post(url, body)` sends (Electron net.fetch in main.js); `fs` reads and
   * writes the opt-out and id files under `dir` (userData).
   */
  constructor({ config, post, fs, dir, random, now = () => Date.now(), runtime = {} }) {
    this.config = config;
    this.post = post;
    this.fs = fs;
    this.dir = dir;
    this.random = random;
    this.now = now;
    this.runtime = runtime;
    this.startedAt = now();
    // Sent with every report: the log lines that name the graphics card have
    // long left the last BREADCRUMB_LIMIT ones when a card fails after hours.
    this.facts = {};
    this.crumbs = [];
    this.sent = 0;
    this.optedOut = this.exists(OPT_OUT_FILE);
    this.device = null;
  }

  /** Remember what each report says about this computer and this run. */
  know(facts) {
    Object.assign(this.facts, facts);
  }

  /** The page's "[gpu] card: …" line (client/web/graphics_card.js). */
  observeCard(line) {
    const text = String(line);
    if (text.startsWith(CARD_LINE)) this.know({ drawing_card: text.slice(CARD_LINE.length).slice(0, 200) });
  }

  exists(name) {
    try {
      return Boolean(this.dir) && this.fs.existsSync(path.join(this.dir, name));
    } catch {
      return false;
    }
  }

  enabled() {
    return Boolean(this.config) && !this.optedOut;
  }

  /** A shell log line: kept (scrubbed) as one of the last breadcrumbs; chat lines never. */
  breadcrumb(line) {
    if (!this.config || CHAT_LINE.test(String(line))) return;
    this.crumbs.push({ timestamp: this.now() / 1000, category: "shell", message: scrubLine(line).slice(0, 500) });
    if (this.crumbs.length > BREADCRUMB_LIMIT) this.crumbs.shift();
  }

  /** The page's "[observe] error reports on|off" line: apply and remember it. */
  observeMarker(line) {
    const text = String(line);
    const at = text.indexOf(MARKER);
    if (at === -1) return;
    const state = text.slice(at + MARKER.length).trim().split(/\s/)[0];
    if (state !== "on" && state !== "off") return;
    this.optedOut = state === "off";
    if (!this.dir) return;
    const file = path.join(this.dir, OPT_OUT_FILE);
    try {
      if (this.optedOut) this.fs.writeFileSync(file, "1\n");
      else this.fs.rmSync(file, { force: true });
    } catch {
      // the choice still holds for this run
    }
  }

  deviceId() {
    if (this.device) return this.device;
    const file = this.dir ? path.join(this.dir, DEVICE_FILE) : null;
    try {
      const known = file && this.fs.readFileSync(file, "utf8").trim();
      if (known && /^[0-9a-f]{32}$/.test(known)) this.device = known;
    } catch {
      // first report on this install
    }
    if (!this.device) {
      this.device = hex(this.random(16));
      try {
        if (file) this.fs.writeFileSync(file, `${this.device}\n`);
      } catch {
        // a new id next run
      }
    }
    return this.device;
  }

  /** The event for `message`, or null when reporting is off or the session budget is spent. */
  event(kind, message, { level = "error", extra = {} } = {}) {
    if (!this.enabled() || this.sent >= SESSION_EVENT_LIMIT) return null;
    this.sent += 1;
    const cleanExtra = {};
    const minutes = Math.round((this.now() - this.startedAt) / 60000);
    for (const [key, value] of Object.entries({ ...this.facts, minutes_running: minutes, ...extra })) cleanExtra[key] = typeof value === "string" ? scrubLine(value) : value;
    return {
      event_id: hex(this.random(16)),
      timestamp: this.now() / 1000,
      platform: "node",
      level,
      logger: "electron.main",
      release: this.config.release,
      environment: this.config.environment,
      message: { formatted: scrubLine(message) },
      tags: { kind, process: "main" },
      extra: cleanExtra,
      user: { id: this.deviceId() },
      contexts: {
        os: { name: this.runtime.platform || process.platform },
        runtime: { name: "electron", version: this.runtime.electron || "" },
      },
      breadcrumbs: { values: this.crumbs.slice() },
    };
  }

  /** Send one report; resolves true when it was posted. Never throws. */
  async report(kind, message, options) {
    const event = this.event(kind, message, options);
    if (!event) return false;
    try {
      await this.post(this.config.envelopeUrl, buildEnvelope(event, this.config.dsn, new Date(this.now()).toISOString()));
      return true;
    } catch {
      return false; // offline: the shell log still has it
    }
  }
}

/** True for a renderer/child process end worth a report. */
function abnormalExit(details) {
  return Boolean(details) && !NORMAL_EXITS.has(details.reason);
}

module.exports = {
  ShellReporter,
  reportingConfig,
  pageMetas,
  scrubLine,
  isChatLine,
  buildEnvelope,
  abnormalExit,
  MARKER,
  OPT_OUT_FILE,
};
