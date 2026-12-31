// Client error reporting policy (docs/architecture/client-observability.md).
//
// Pure functions shared by the game page bundle (page.js), the web companion
// and the tests: configuration, the 发送错误报告 opt-out, privacy scrubbing
// and the throttles. No Sentry import and no browser globals here, so every
// rule runs under `node --test`.

/** Index of SystemOption::ErrorReports in `localStorage["xlqy.options"]`. */
export const ERROR_REPORTS_OPTION = 25;
export const OPTIONS_KEY = "xlqy.options";
/** Opt-out flag of pages without the game's 系统设置 (the web companion). */
export const OPT_OUT_KEY = "xlqy.error-reports";
export const DEVICE_KEY = "xlqy.device-id";
/** Events one page load may send at most (a crash loop stays one burst). */
export const SESSION_EVENT_LIMIT = 30;
export const BREADCRUMB_LIMIT = 100;
/** A reconnect that has failed this long is reported once per outage. */
export const RECONNECT_REPORT_MS = 3 * 60 * 1000;
/** Asset failures reported as events: the first, then at these counts. */
export const ASSET_EVENT_COUNTS = [1, 10, 100, 1000];
/** LocalStorage key storing the release already reported for render_fallback. */
export const RENDER_FALLBACK_KEY = "xlqy.render-fallback-release";
/** In-memory scrubbed diagnostic log ring buffer limits (3.0.8). */
export const DIAG_LOG_MAX_LINES = 600;
export const DIAG_LOG_MAX_BYTES = 128 * 1024;
/** Bounded scrubbed log tail attached to fatal crash/startup reports (Trigger ②). */
export const CRASH_TAIL_BYTES = 16 * 1024;
/** Hard cap for on-demand diagnostic log upload payloads (1 MiB). */
export const DIAG_UPLOAD_HARD_MAX_BYTES = 1024 * 1024;
// winit starts its event loop by throwing this on purpose.
export const CONTROL_FLOW = "Using exceptions for control flow";

const REDACTED = "[redacted]";
// Keys whose values never leave the device (query strings, key=value text,
// object fields). `char` is the character name of the auto-login URL.
const SECRET_KEY = /^(account|password|passwd|pass|pwd|char|character|token|resume|resume[-_]?token|remembered[-_]?login|login[-_]?token|auth|authorization|cookie|secret|chat|chat[-_]?text|words)$/i;
const SECRET_PAIR =
  /\b(account|password|passwd|pwd|char|token|resume[-_]?token|remembered[-_]?login|login[-_]?token|authorization|cookie|secret)(["']?\s*[:=]\s*["']?)([^\s&"',;}]+)/gi;
const URL_IN_TEXT = /\b((?:https?|wss?):\/\/[^\s"'<>?#]+)[?#][^\s"'<>]*/gi;
// The game's chat lines in the console (`[chat] ...`, `[whisper] ...`).
const CHAT_LINE = /^\s*\[(chat|whisper|say|team|guild|world|private|私聊|聊天)[^\]]*\]/i;
const IPV4 = /\b(?:\d{1,3}\.){3}\d{1,3}\b/g;
// Home directories in logged paths (build or player user names).
const HOME_PATH = /(\/Users\/|\/home\/|[A-Za-z]:\\Users\\)[^/\\\s]+/g;

/** `{ protocol, publicKey, host, projectId, canonical }` or null. */
export function parseDsn(dsn) {
  if (typeof dsn !== "string" || !dsn.trim()) return null;
  let url;
  try {
    url = new URL(dsn.trim());
  } catch {
    return null;
  }
  const projectId = url.pathname.replace(/\/+$/, "").split("/").pop();
  if (!/^https?:$/.test(url.protocol) || !url.username || !url.host || !/^\d+$/.test(projectId || "")) return null;
  const path = url.pathname.replace(/\/+$/, "").split("/").slice(0, -1).join("/");
  const protocol = url.protocol.slice(0, -1);
  return {
    protocol,
    publicKey: url.username,
    host: url.host,
    projectId,
    canonical: `${protocol}://${url.username}@${url.host}${path}/${projectId}`,
    // The only ingest path used (GlitchTip / Sentry envelope API; the
    // Cloudflare edge in front of GlitchTip forwards only this and /store/).
    envelope: `${protocol}://${url.host}${path}/api/${projectId}/envelope/`,
    origin: `${protocol}://${url.host}`,
  };
}

/**
 * The reporting configuration of a page, or null when reporting is off for
 * this build (no or invalid DSN: Sentry is never initialised, nothing is
 * sent). Events go straight to the DSN host's envelope endpoint.
 */
export function observeConfig({ dsn, environment, release } = {}) {
  const parsed = parseDsn(dsn);
  if (!parsed) return null;
  return {
    dsn: parsed.canonical,
    environment: (environment || "").trim() || "production",
    release: (release || "").trim() || undefined,
  };
}

function safeGet(storage, key) {
  try {
    return storage ? storage.getItem(key) : null;
  } catch {
    return null;
  }
}

/**
 * 发送错误报告 (default on): off when the game's options line
 * `opt.25=0` or the companion's `xlqy.error-reports=0` says so.
 */
export function reportingAllowed(storage) {
  if (safeGet(storage, OPT_OUT_KEY) === "0") return false;
  const options = safeGet(storage, OPTIONS_KEY);
  if (options) {
    for (const line of options.split(/\r?\n/)) {
      const [key, value] = line.trim().split("=");
      if (key === `opt.${ERROR_REPORTS_OPTION}`) return !(value === "0" || value === "false");
    }
  }
  return true;
}

/** The anonymous per-device id (random, created on first use). */
export function deviceId(storage, randomBytes) {
  const known = safeGet(storage, DEVICE_KEY);
  if (known && /^[0-9a-f]{32}$/.test(known)) return known;
  const bytes = randomBytes(16);
  const id = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  try {
    if (storage) storage.setItem(DEVICE_KEY, id);
  } catch {
    // blocked storage: a new id per page load
  }
  return id;
}

/** A URL without user info, query string or fragment. */
export function scrubUrl(value) {
  if (typeof value !== "string" || !value) return value;
  try {
    const url = new URL(value);
    url.username = "";
    url.password = "";
    url.search = "";
    url.hash = "";
    return url.href;
  } catch {
    return value.replace(/[?#].*$/, "");
  }
}

/** Free text with URL queries, secret key=value pairs and IPv4 addresses removed. */
export function scrubText(value) {
  if (typeof value !== "string" || !value) return value;
  return value
    .replace(URL_IN_TEXT, "$1")
    .replace(SECRET_PAIR, (_all, key, separator) => `${key}${separator}${REDACTED}`)
    .replace(IPV4, "[ip]")
    .replace(HOME_PATH, "$1~");
}

/** True for a console line carrying chat text. */
export function isChatLine(value) {
  return typeof value === "string" && CHAT_LINE.test(value);
}

/** A copy of `value` with secret fields dropped and all strings scrubbed. */
export function scrubData(value, depth = 0) {
  if (depth > 6 || value === null || value === undefined) return value;
  if (typeof value === "string") return scrubText(value);
  if (Array.isArray(value)) return value.map((item) => scrubData(item, depth + 1));
  if (typeof value !== "object") return value;
  const out = {};
  for (const [key, item] of Object.entries(value)) {
    out[key] = SECRET_KEY.test(key) ? REDACTED : scrubData(item, depth + 1);
  }
  return out;
}

/** beforeBreadcrumb: null drops the breadcrumb (chat lines). */
export function scrubBreadcrumb(crumb) {
  if (!crumb) return crumb;
  if (isChatLine(crumb.message)) return null;
  const out = { ...crumb };
  if (typeof out.message === "string") out.message = scrubText(out.message);
  if (out.data) {
    const data = { ...out.data };
    // Console breadcrumbs repeat the logged values in `arguments`.
    if (Array.isArray(data.arguments) && data.arguments.some((item) => isChatLine(String(item)))) return null;
    for (const key of ["url", "from", "to"]) if (typeof data[key] === "string") data[key] = scrubUrl(data[key]);
    out.data = scrubData(data);
  }
  return out;
}

function scrubException(exception) {
  if (!exception || !Array.isArray(exception.values)) return exception;
  return {
    ...exception,
    values: exception.values.map((entry) => ({
      ...entry,
      value: scrubText(entry.value),
      stacktrace: entry.stacktrace && {
        ...entry.stacktrace,
        frames: (entry.stacktrace.frames || []).map((frame) => ({
          ...frame,
          filename: scrubUrl(frame.filename),
          abs_path: scrubUrl(frame.abs_path),
          vars: undefined,
        })),
      },
    })),
  };
}

/**
 * beforeSend for every event: no IP, cookies, headers but the user agent,
 * query strings, secrets or chat; the user is the anonymous device id only.
 */
export function scrubEvent(event, identity = {}) {
  if (!event) return event;
  const out = { ...event };
  if (typeof out.message === "string") out.message = scrubText(out.message);
  if (out.logentry) out.logentry = scrubData(out.logentry);
  out.exception = scrubException(out.exception);
  if (out.request) {
    const agent = out.request.headers && out.request.headers["User-Agent"];
    out.request = { url: scrubUrl(out.request.url) };
    if (agent) out.request.headers = { "User-Agent": agent };
  }
  out.user = {};
  if (identity.device) out.user.id = identity.device;
  if (out.extra) out.extra = scrubData(out.extra);
  if (out.contexts) out.contexts = scrubData(out.contexts);
  if (Array.isArray(out.breadcrumbs)) {
    out.breadcrumbs = out.breadcrumbs.map(scrubBreadcrumb).filter(Boolean);
  }
  if (out.server_name) delete out.server_name;
  return out;
}

/** Counts events of one page load; false once the session limit is reached. */
export function sessionBudget(limit = SESSION_EVENT_LIMIT) {
  let sent = 0;
  return () => {
    if (sent >= limit) return false;
    sent += 1;
    return true;
  };
}

/**
 * Asset download failures: every failure is counted; the first one (with
 * its URL) and the counts in ASSET_EVENT_COUNTS become events.
 */
export function assetFailureTracker() {
  const state = { count: 0, firstUrl: null };
  return {
    state,
    record(url) {
      state.count += 1;
      if (state.firstUrl === null) state.firstUrl = scrubUrl(String(url || ""));
      return ASSET_EVENT_COUNTS.includes(state.count);
    },
  };
}

/**
 * WebSocket outages: every close is a breadcrumb; once the socket has not
 * opened for RECONNECT_REPORT_MS since the first unclean close, one
 * event is due (`check` returns its details, then null until the next
 * successful open).
 */
export function socketTracker(now, reportAfterMs = RECONNECT_REPORT_MS) {
  const state = { closes: 0, outageSince: null, reported: false, lastCode: null };
  return {
    state,
    opened() {
      state.outageSince = null;
      state.reported = false;
      state.closes = 0;
    },
    /** A clean close (logout, a stall the client closed itself) starts no outage. */
    closed(code, clean = false) {
      state.closes += 1;
      state.lastCode = code;
      if (state.outageSince === null && !clean) state.outageSince = now();
      return this.check();
    },
    check() {
      if (state.outageSince === null || state.reported) return null;
      const failingMs = now() - state.outageSince;
      if (failingMs < reportAfterMs) return null;
      state.reported = true;
      return { failingMs, closes: state.closes, lastCode: state.lastCode };
    },
  };
}

/** True for errors that are not failures (winit's control-flow exception). */
export function ignoredError(error) {
  const message = String((error && (error.message || error.reason)) || error || "");
  return message.includes(CONTROL_FLOW);
}

/**
 * Bounded in-memory ring buffer of scrubbed technical log lines (3.0.8).
 * Chat lines are dropped at ingest; secrets, query strings, IPv4 addresses,
 * and home directory names are scrubbed before storage.
 */
export function logRingBuffer({ maxLines = DIAG_LOG_MAX_LINES, maxBytes = DIAG_LOG_MAX_BYTES } = {}) {
  const lines = [];
  let totalBytes = 0;

  return {
    push(level, text, timestampMs) {
      const raw = String(text ?? "");
      if (!raw || isChatLine(raw)) return false;
      const clean = scrubText(raw).slice(0, 1000);
      const stamp = typeof timestampMs === "number" ? new Date(timestampMs).toISOString() : "";
      const entry = `${stamp ? `${stamp} ` : ""}[${String(level || "info")}] ${clean}`;
      const size = entry.length + 1;
      lines.push({ text: entry, size });
      totalBytes += size;
      while (lines.length > maxLines || totalBytes > maxBytes) {
        const dropped = lines.shift();
        if (!dropped) break;
        totalBytes = Math.max(0, totalBytes - dropped.size);
      }
      return true;
    },
    size() {
      return lines.length;
    },
    dump(limitBytes = maxBytes) {
      if (lines.length === 0 || limitBytes <= 0) return "";
      const out = [];
      let used = 0;
      for (let i = lines.length - 1; i >= 0; i -= 1) {
        const item = lines[i];
        if (used + item.size > limitBytes && out.length > 0) break;
        out.push(item.text);
        used += item.size;
      }
      out.reverse();
      return out.join("\n");
    },
    tail(limitBytes = CRASH_TAIL_BYTES) {
      return this.dump(limitBytes);
    },
    clear() {
      lines.length = 0;
      totalBytes = 0;
    },
  };
}

/** Validate a server-pushed S2cDiagnosticLogRequest before uploading. */
export function validateDiagRequest(req, nowMs = Date.now()) {
  if (!req || typeof req !== "object") return { ok: false, reason: "invalid_request" };
  const requestId = String(req.requestId ?? req.request_id ?? "").trim();
  const token = String(req.token ?? "").trim();
  const uploadUrl = String(req.uploadUrl ?? req.upload_url ?? "").trim();
  const expiresUnixMs = Number(req.expiresUnixMs ?? req.expires_unix_ms ?? 0);
  const rawMax = Number(req.maxBytes ?? req.max_bytes ?? 512 * 1024);
  const include = String(req.include ?? "game,launcher").trim() || "game,launcher";

  if (!requestId || !/^[A-Za-z0-9_-]{1,96}$/.test(requestId) || !token) {
    return { ok: false, reason: "missing_credentials" };
  }
  let parsed;
  try {
    parsed = new URL(uploadUrl);
  } catch {
    return { ok: false, reason: "invalid_url" };
  }
  const isLocal = parsed.protocol === "http:" && (parsed.hostname === "127.0.0.1" || parsed.hostname === "localhost");
  if (parsed.protocol !== "https:" && !isLocal) {
    return { ok: false, reason: "insecure_url" };
  }
  if (!Number.isFinite(expiresUnixMs) || expiresUnixMs <= nowMs) {
    return { ok: false, reason: "expired" };
  }
  const maxBytes = Math.max(1024, Math.min(DIAG_UPLOAD_HARD_MAX_BYTES, Math.floor(Number.isFinite(rawMax) ? rawMax : 512 * 1024)));
  return {
    ok: true,
    requestId,
    token,
    uploadUrl: parsed.href,
    expiresUnixMs,
    maxBytes,
    include,
  };
}
