// On-demand desktop diagnostic log collection & upload (3.0.8).
//
// Pure Node (no Electron dependency) so every privacy, size-cap, opt-out, and
// gzip rule runs directly under `node --test`.
"use strict";

const fs = require("node:fs");
const path = require("node:path");
const zlib = require("node:zlib");
const { scrubLine, isChatLine } = require("./crash_report");

const HARD_MAX_BYTES = 1024 * 1024;
const DEFAULT_MAX_BYTES = 512 * 1024;
const DEFAULT_RAW_BUDGET = 768 * 1024;
const DEFAULT_TIMEOUT_MS = 15_000;

/** Read at most `maxBytes` from the tail of `filePath`, returning UTF-8 text or "". */
function readTailUtf8(filePath, maxBytes, fsImpl = fs) {
  if (!filePath || maxBytes <= 0) return "";
  let fd = null;
  try {
    const stat = fsImpl.statSync(filePath);
    if (!stat.isFile() || stat.size === 0) return "";
    const toRead = Math.min(stat.size, maxBytes);
    const start = stat.size - toRead;
    const buf = Buffer.alloc(toRead);
    fd = fsImpl.openSync(filePath, "r");
    const read = fsImpl.readSync(fd, buf, 0, toRead, start);
    let text = buf.subarray(0, read).toString("utf8");
    if (start > 0) {
      const nl = text.indexOf("\n");
      if (nl !== -1) text = text.slice(nl + 1);
    }
    return text;
  } catch {
    return "";
  } finally {
    if (fd !== null) {
      try {
        fsImpl.closeSync(fd);
      } catch {
        // ignore
      }
    }
  }
}

/** Drop chat lines and scrub secrets, URL query strings, IPv4 addresses, and home paths. */
function scrubLogText(rawText) {
  if (!rawText) return "";
  const out = [];
  for (const line of String(rawText).split(/\r?\n/)) {
    if (!line) continue;
    if (isChatLine(line)) continue;
    out.push(scrubLine(line));
  }
  return out.join("\n");
}

function isLoopbackHost(hostname) {
  return hostname === "127.0.0.1" || hostname === "localhost" || hostname === "[::1]";
}

/**
 * Only allow uploading diagnostic logs to trusted origins/hosts:
 * - An explicitly configured server origin or host (`allowedOrigins` / `allowedHosts`)
 * - Local loopback (`http://127.0.0.1` / `http://localhost`) for offline/dev
 * Rejects arbitrary hosts, embedded credentials, and non-http(s) schemes.
 */
function isTrustedUploadUrl(parsed, { allowedOrigins = [], allowedHosts = [] } = {}) {
  if (!parsed || (parsed.protocol !== "https:" && parsed.protocol !== "http:")) {
    return { ok: false, reason: "insecure_url" };
  }
  if (parsed.username || parsed.password) {
    return { ok: false, reason: "untrusted_host" };
  }
  const normalizedOrigins = new Set(
    (Array.isArray(allowedOrigins) ? allowedOrigins : [])
      .map((item) => {
        try {
          return new URL(String(item)).origin;
        } catch {
          return "";
        }
      })
      .filter(Boolean),
  );
  const normalizedHosts = new Set(
    (Array.isArray(allowedHosts) ? allowedHosts : [])
      .map((h) => String(h || "").trim().toLowerCase())
      .filter(Boolean),
  );

  const host = parsed.hostname.toLowerCase();
  if (parsed.protocol === "http:") {
    if (isLoopbackHost(host) || normalizedOrigins.has(parsed.origin)) {
      return { ok: true };
    }
    return { ok: false, reason: "insecure_url" };
  }
  if (
    isLoopbackHost(host) ||
    normalizedOrigins.has(parsed.origin) ||
    normalizedHosts.has(host)
  ) {
    return { ok: true };
  }
  return { ok: false, reason: "untrusted_host" };
}

function validateUploadRequest(req, nowMs = Date.now(), options = {}) {
  if (!req || typeof req !== "object") return { ok: false, reason: "invalid_request" };
  const requestId = String(req.request_id || req.requestId || "").trim();
  const token = String(req.token || "").trim();
  const uploadUrl = String(req.upload_url || req.uploadUrl || "").trim();
  const expiresUnixMs = Number(req.expires_unix_ms ?? req.expiresUnixMs ?? 0);
  const rawMax = Number(req.max_bytes ?? req.maxBytes ?? DEFAULT_MAX_BYTES);
  const include = String(req.include || "game,launcher").trim() || "game,launcher";

  if (!requestId || !/^[A-Za-z0-9_-]{1,96}$/.test(requestId) || !token) {
    return { ok: false, reason: "missing_credentials" };
  }
  let parsed;
  try {
    parsed = new URL(uploadUrl);
  } catch {
    return { ok: false, reason: "invalid_url" };
  }
  const trust = isTrustedUploadUrl(parsed, options);
  if (!trust.ok) {
    return trust;
  }
  if (!Number.isFinite(expiresUnixMs) || expiresUnixMs <= nowMs) {
    return { ok: false, reason: "expired" };
  }
  const maxBytes = Math.max(1024, Math.min(HARD_MAX_BYTES, Math.floor(Number.isFinite(rawMax) ? rawMax : DEFAULT_MAX_BYTES)));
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

/**
 * Wrap `net.fetch` / `fetch` with `redirect: "error"` and a bounded timeout so
 * an upload can never follow a redirect to an untrusted host or hang forever.
 */
function createFetchPoster(fetchImpl, { timeoutMs = DEFAULT_TIMEOUT_MS } = {}) {
  return async (url, body, headers) => {
    const response = await fetchImpl(url, {
      method: "POST",
      body,
      headers,
      redirect: "error",
      signal: AbortSignal.timeout(timeoutMs),
      bypassCustomProtocolHandlers: true,
    });
    return Boolean(response && response.ok);
  };
}

/**
 * Collect scrubbed tails from `xlqy.log` (~70% budget) and optional `launcher.log`
 * (~30% budget when `include` asks for `launcher`).
 */
function collectDiagnosticLogs({
  logDir,
  logName = "xlqy.log",
  launcherLogPath = null,
  include = "game,launcher",
  maxRawBytes = DEFAULT_RAW_BUDGET,
  meta = {},
  fsImpl = fs,
} = {}) {
  const parts = include.split(",").map((s) => s.trim().toLowerCase());
  const wantGame = parts.length === 0 || parts.includes("game") || parts.includes("all");
  const wantLauncher = parts.includes("launcher") || parts.includes("all");

  const gameBudget = wantLauncher && launcherLogPath ? Math.floor(maxRawBytes * 0.7) : maxRawBytes;
  const launcherBudget = wantLauncher && launcherLogPath ? Math.max(4096, maxRawBytes - gameBudget) : 0;

  const sections = [];
  const header = [
    "# xlqy diag-log client=desktop",
    meta.version ? `version=${scrubLine(meta.version)}` : "",
    meta.platform ? `platform=${scrubLine(meta.platform)}` : "",
    meta.drawing_level ? `drawing=${scrubLine(meta.drawing_level)}` : "",
  ]
    .filter(Boolean)
    .join(" ");
  sections.push(header);

  if (wantGame && logDir) {
    const gameFile = path.join(logDir, logName);
    const cleaned = scrubLogText(readTailUtf8(gameFile, gameBudget, fsImpl));
    if (cleaned) sections.push(`=== ${logName} ===\n${cleaned}`);
  }
  if (wantLauncher && launcherLogPath) {
    const cleaned = scrubLogText(readTailUtf8(launcherLogPath, launcherBudget, fsImpl));
    if (cleaned) sections.push(`=== launcher.log ===\n${cleaned}`);
  }
  return `${sections.join("\n")}\n`;
}

/**
 * Handle an on-demand diagnostic log upload request from the server.
 * Silently skips when `enabled === false` (玩家关闭“发送错误报告”).
 */
async function uploadDiagnosticLog({
  request,
  enabled,
  logDir,
  logName = "xlqy.log",
  launcherLogPath = null,
  meta = {},
  allowedOrigins = [],
  allowedHosts = [],
  post,
  now = () => Date.now(),
  fsImpl = fs,
}) {
  if (!enabled) return { uploaded: false, reason: "opted_out" };
  const valid = validateUploadRequest(request, now(), { allowedOrigins, allowedHosts });
  if (!valid.ok) return { uploaded: false, reason: valid.reason };
  if (typeof post !== "function") return { uploaded: false, reason: "no_transport" };

  let rawBudget = Math.min(DEFAULT_RAW_BUDGET, valid.maxBytes * 3);
  let gz = null;
  for (let attempt = 0; attempt < 5; attempt += 1) {
    const text = collectDiagnosticLogs({
      logDir,
      logName,
      launcherLogPath,
      include: valid.include,
      maxRawBytes: rawBudget,
      meta,
      fsImpl,
    });
    const candidate = zlib.gzipSync(Buffer.from(text, "utf8"), { level: 6 });
    if (candidate.byteLength <= valid.maxBytes) {
      gz = candidate;
      break;
    }
    rawBudget = Math.floor(rawBudget / 2);
    if (rawBudget < 1024) break;
  }
  if (!gz || gz.byteLength === 0 || gz.byteLength > valid.maxBytes) {
    return { uploaded: false, reason: "oversized" };
  }

  const headers = {
    "Content-Type": "text/plain; charset=utf-8",
    "Content-Encoding": "gzip",
    "X-Diag-Request-Id": valid.requestId,
    "X-Diag-Token": valid.token,
    "X-Diag-Client": "desktop",
  };
  try {
    const ok = await post(valid.uploadUrl, gz, headers);
    return { uploaded: Boolean(ok), bytes: gz.byteLength, gzip: true };
  } catch {
    return { uploaded: false, reason: "network_error" };
  }
}

module.exports = {
  HARD_MAX_BYTES,
  DEFAULT_MAX_BYTES,
  DEFAULT_TIMEOUT_MS,
  readTailUtf8,
  scrubLogText,
  isTrustedUploadUrl,
  validateUploadRequest,
  createFetchPoster,
  collectDiagnosticLogs,
  uploadDiagnosticLog,
};
