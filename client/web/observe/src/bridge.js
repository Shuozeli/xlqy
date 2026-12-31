// `window.xlqyReport`: what the WASM client (platform/web/crash_report),
// loading.js and the Electron shell hooks report. `sentry` is the SDK facade
// (page.js) or a test double; nothing here touches the network itself.
import {
  CRASH_TAIL_BYTES,
  DIAG_LOG_MAX_BYTES,
  RENDER_FALLBACK_KEY,
  assetFailureTracker,
  deviceId,
  ignoredError,
  logRingBuffer,
  observeConfig,
  reportingAllowed,
  scrubBreadcrumb,
  scrubEvent,
  scrubText,
  scrubUrl,
  sessionBudget,
  socketTracker,
  validateDiagRequest,
} from "./policy.js";

/** The page's reporting metas (written by web_deploy_tree.py or the Electron shell). */
export function readPageConfig(document) {
  const meta = (name) => {
    const node = document.querySelector(`meta[name="${name}"]`);
    return node ? node.getAttribute("content") || "" : "";
  };
  return observeConfig({
    dsn: meta("xlqy-sentry-dsn"),
    environment: meta("xlqy-sentry-environment"),
    release: meta("xlqy-sentry-release"),
  });
}

/** Shell-visible marker of the 发送错误报告 state (desktop/electron/crash_report.js). */
export const MARKER = "[observe] error reports";

function storageOf(window) {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

function randomBytes(window) {
  return (count) => {
    const bytes = new Uint8Array(count);
    if (window.crypto && window.crypto.getRandomValues) window.crypto.getRandomValues(bytes);
    else for (let index = 0; index < count; index += 1) bytes[index] = Math.floor(Math.random() * 256);
    return bytes;
  };
}

function isAbortTrap(event) {
  const values = (event && event.exception && event.exception.values) || [];
  return values.some((entry) => entry.type === "RuntimeError" && /^unreachable/.test(String(entry.value || "")));
}

function messageOf(error) {
  return scrubText(String((error && (error.message || error.reason)) || error || "unknown"));
}

export function createBridge({ window, config, sentry, now = () => Date.now(), log, fetch: customFetch }) {
  const sayRaw = log || ((line) => window.console && window.console.info(line));
  const storage = storageOf(window);
  const identity = { device: null };
  const budget = sessionBudget();
  const assets = assetFailureTracker();
  const socket = socketTracker(now);
  const diagLogs = logRingBuffer();
  const once = new Set();
  let switchedOn = reportingAllowed(storage);
  let started = false;
  // A Rust panic aborts the module: the trap that follows (RuntimeError:
  // unreachable) repeats the panic already reported.
  let panicked = false;
  // The world compositing path the client chose at start-up (renderPath),
  // kept so a later opt-in still records it.
  let renderPathCrumb = null;
  let lastRenderPath = null;
  let pendingRenderFallback = null;

  const say = (line) => {
    diagLogs.push("info", line, now());
    sayRaw(line);
  };

  // The stored choice at page load, then whatever setEnabled says (the
  // client calls it on every change of 发送错误报告, honoured at once).
  const enabled = () => Boolean(config) && switchedOn;

  function watchConsole() {
    const con = window.console;
    if (!con || con.xlqyDiagWrapped) return;
    for (const level of ["info", "warn", "error"]) {
      const orig = con[level];
      if (typeof orig !== "function") continue;
      con[level] = (...args) => {
        try {
          const text = args.map((item) => (typeof item === "string" ? item : String(item))).join(" ");
          diagLogs.push(level, text, now());
        } catch {
          // never disrupt console logging
        }
        return orig.apply(con, args);
      };
    }
    con.xlqyDiagWrapped = true;
  }

  function flushRenderFallback() {
    if (!pendingRenderFallback || !started || !enabled()) return false;
    const { name, why } = pendingRenderFallback;
    const releaseKey = (config && config.release) || "dev";
    let already = null;
    try {
      already = storage ? storage.getItem(RENDER_FALLBACK_KEY) : null;
    } catch {
      already = null;
    }
    if (already === releaseKey) {
      pendingRenderFallback = null;
      return false;
    }
    try {
      if (storage) storage.setItem(RENDER_FALLBACK_KEY, releaseKey);
    } catch {
      // blocked storage: still deduplicated within this page load
    }
    pendingRenderFallback = null;
    return onlyOnce(`render_fallback:${releaseKey}`, () =>
      report(
        "render_fallback",
        `world compositing fallback: ${name}${why ? `: ${why}` : ""}`,
        { render_path: name, detail: why },
        "info",
      ),
    );
  }

  function start() {
    if (started || !enabled()) return;
    started = true;
    identity.device = deviceId(storage, randomBytes(window));
    sentry.init(config, {
      beforeSend: (event) => (enabled() && !(panicked && isAbortTrap(event)) && budget() ? scrubEvent(event, identity) : null),
      beforeBreadcrumb: (crumb) => scrubBreadcrumb(crumb),
    });
    watchGpu();
    watchSockets();
    if (renderPathCrumb) sentry.addBreadcrumb(renderPathCrumb);
    flushRenderFallback();
  }

  // Every WebSocket the page opens (the wasm-bindgen glue and the companion
  // both call the global constructor): close codes as breadcrumbs, opens
  // end an outage. The socket itself is untouched.
  function watchSockets() {
    const Native = window.WebSocket;
    if (typeof Native !== "function" || Native.xlqyObserved) return;
    function Observed(url, protocols) {
      const socket = protocols === undefined ? new Native(url) : new Native(url, protocols);
      socket.addEventListener("open", () => bridge.socketOpened());
      socket.addEventListener("close", (event) => bridge.socketClosed(event.code, event.wasClean));
      return socket;
    }
    Observed.prototype = Native.prototype;
    for (const key of ["CONNECTING", "OPEN", "CLOSING", "CLOSED"]) Observed[key] = Native[key];
    Observed.xlqyObserved = true;
    window.WebSocket = Observed;
  }

  function report(kind, message, extra = {}, level = "error") {
    if (!started || !enabled()) return false;
    sentry.captureMessage(message, { level, tags: { kind }, extra });
    return true;
  }

  function onlyOnce(key, action) {
    if (once.has(key)) return false;
    once.add(key);
    return action();
  }

  // WebGL2 availability before Bevy starts (wgpu panics later without it),
  // and a lost context on the game canvas.
  function watchGpu() {
    const document = window.document;
    if (!document || !document.createElement) return;
    try {
      const probe = document.createElement("canvas");
      const context = probe.getContext && probe.getContext("webgl2");
      if (!context) bridge.gpuFailed("webgl2 context unavailable");
      else {
        const lose = context.getExtension && context.getExtension("WEBGL_lose_context");
        if (lose) lose.loseContext();
      }
    } catch (error) {
      bridge.gpuFailed(`webgl2 probe threw: ${messageOf(error)}`);
    }
    const attach = () => {
      const canvas = document.getElementById && document.getElementById("game");
      if (canvas && canvas.addEventListener) {
        canvas.addEventListener("webglcontextlost", () => bridge.gpuFailed("webgl context lost"));
      }
    };
    if (document.readyState === "loading" && document.addEventListener) {
      document.addEventListener("DOMContentLoaded", attach);
    } else attach();
  }

  const bridge = {
    enabled,
    /** 发送错误报告 changed in 系统设置 (the client also wrote xlqy.options). */
    setEnabled(on) {
      switchedOn = Boolean(on);
      say(`${MARKER} ${switchedOn ? "on" : "off"}`);
      if (switchedOn) start();
    },
    /** A Rust panic, formatted by the client's panic hook (message, location, backtrace). */
    panic(text) {
      if (!started || !enabled()) return false;
      const body = scrubText(String(text || "panic"));
      diagLogs.push("error", `[panic] ${body.split("\n")[0]}`, now());
      const error = new Error(body.split("\n")[0]);
      error.name = "RustPanic";
      panicked = true;
      const gpu = /webgl|wgpu|adapter|gpu|surface/i.test(body);
      const recent = diagLogs.tail(CRASH_TAIL_BYTES);
      const extra = recent ? { panic: body, recent_logs: recent } : { panic: body };
      sentry.captureException(error, { level: "fatal", tags: { kind: "panic", gpu: gpu ? "yes" : "no" }, extra });
      return true;
    },
    /** loading.js: the startup loading bar failed at `stage`. */
    loadingFailed(stage, error) {
      if (ignoredError(error)) return false;
      return onlyOnce("startup", () => {
        const recent = diagLogs.tail(CRASH_TAIL_BYTES);
        const extra = recent ? { loading_stage: String(stage), recent_logs: recent } : { loading_stage: String(stage) };
        return report("startup", `startup failed at ${stage}: ${messageOf(error)}`, extra);
      });
    },
    gpuFailed(message) {
      return onlyOnce(`gpu:${message}`, () => {
        const recent = diagLogs.tail(CRASH_TAIL_BYTES);
        const extra = recent ? { recent_logs: recent } : {};
        return report("gpu", `gpu: ${scrubText(String(message))}`, extra);
      });
    },
    /** An asset/pack download gave up after its retries. */
    assetFailed(url, reason) {
      if (!started || !enabled()) return false;
      const clean = scrubUrl(String(url || ""));
      sentry.addBreadcrumb({ category: "asset", level: "warning", message: `${reason || "failed"} ${clean}` });
      if (!assets.record(clean)) return false;
      return report("asset", `asset downloads failing (${assets.state.count})`, {
        count: assets.state.count,
        first_url: assets.state.firstUrl,
        reason: String(reason || ""),
      }, "warning");
    },
    /** The world compositing path chosen at start-up (`source-gamma` or `linear-fallback`). */
    renderPath(path, detail) {
      const name = String(path || "unknown").replace(/[^a-z0-9-]/gi, "").slice(0, 40);
      const why = scrubText(String(detail || "")).slice(0, 200);
      lastRenderPath = { name, why };
      renderPathCrumb = { category: "render", level: name === "source-gamma" ? "info" : "warning", message: `world compositing ${name}${why ? `: ${why}` : ""}` };
      say(`[render] ${renderPathCrumb.message}`);
      if (started) sentry.addBreadcrumb(renderPathCrumb);
      if (name !== "source-gamma") {
        pendingRenderFallback = { name, why };
        flushRenderFallback();
      }
    },
    /**
     * Server-pushed on-demand diagnostic log collection (S2cDiagnosticLogRequest).
     * Silently skips when the player turned off 发送错误报告.
     */
    async handleDiagnosticLogRequest(req) {
      if (!switchedOn) return { uploaded: false, reason: "opted_out" };
      const valid = validateDiagRequest(req, now());
      if (!valid.ok) return { uploaded: false, reason: valid.reason };

      // Inside Electron desktop shell: delegate to main process over IPC so it
      // can read xlqy.log / launcher.log without giving the page disk access.
      if (window.xlqyDesktop && typeof window.xlqyDesktop.uploadDiagnosticLog === "function") {
        try {
          return await window.xlqyDesktop.uploadDiagnosticLog({
            request_id: valid.requestId,
            upload_url: valid.uploadUrl,
            token: valid.token,
            expires_unix_ms: valid.expiresUnixMs,
            max_bytes: valid.maxBytes,
            include: valid.include,
          });
        } catch {
          return { uploaded: false, reason: "ipc_error" };
        }
      }

      const fetchImpl = customFetch || window.fetch;
      if (typeof fetchImpl !== "function") return { uploaded: false, reason: "no_fetch" };

      const headerLine = [
        `# xlqy diag-log client=web`,
        `release=${(config && config.release) || "dev"}`,
        `render_path=${lastRenderPath ? lastRenderPath.name : "unknown"}`,
        `sent_at=${new Date(now()).toISOString()}`,
      ].join(" ");
      const rawCap = Math.min(DIAG_LOG_MAX_BYTES, valid.maxBytes * 2);
      const bodyText = `${headerLine}\n${diagLogs.dump(rawCap)}\n`;
      const encoder = new TextEncoder();
      let payload = encoder.encode(bodyText);
      let isGzip = false;

      if (typeof CompressionStream === "function") {
        try {
          const stream = new Blob([payload]).stream().pipeThrough(new CompressionStream("gzip"));
          const gz = new Uint8Array(await new Response(stream).arrayBuffer());
          if (gz.byteLength <= valid.maxBytes) {
            payload = gz;
            isGzip = true;
          }
        } catch {
          // Fall back to bounded plain text below.
        }
      }

      if (!isGzip && payload.byteLength > valid.maxBytes) {
        payload = payload.slice(payload.byteLength - valid.maxBytes);
      }
      if (payload.byteLength === 0 || payload.byteLength > valid.maxBytes) {
        return { uploaded: false, reason: "oversized" };
      }

      const headers = {
        "Content-Type": "text/plain; charset=utf-8",
        "X-Diag-Request-Id": valid.requestId,
        "X-Diag-Token": valid.token,
        "X-Diag-Client": "web",
      };
      if (isGzip) headers["Content-Encoding"] = "gzip";

      try {
        const res = await fetchImpl(valid.uploadUrl, { method: "POST", headers, body: payload });
        return { uploaded: Boolean(res && res.ok), status: res ? res.status : 0, bytes: payload.byteLength, gzip: isGzip };
      } catch {
        return { uploaded: false, reason: "network_error" };
      }
    },
    /** Read-only view of the scrubbed diagnostic ring buffer for tests/debugging. */
    recentLogs: (limitBytes = CRASH_TAIL_BYTES) => diagLogs.tail(limitBytes),
    socketOpened() {
      socket.opened();
      if (started) sentry.addBreadcrumb({ category: "websocket", message: "open" });
    },
    socketClosed(code, clean) {
      if (started) sentry.addBreadcrumb({ category: "websocket", level: "warning", message: `close ${code}${clean ? " clean" : ""}` });
      return bridge.reconnectCheck(socket.closed(code, clean));
    },
    /** Also run on a timer: an outage without further closes still reports. */
    reconnectCheck(due = socket.check()) {
      if (!due) return false;
      return report("websocket", `reconnect failing for ${Math.round(due.failingMs / 60000)} min`, {
        closes: due.closes,
        last_close_code: due.lastCode,
      }, "warning");
    },
    /** Test and diagnostics view (no secrets in it). */
    state: () => ({ configured: Boolean(config), enabled: enabled(), started, assets: { ...assets.state }, socket: { ...socket.state } }),
  };

  watchConsole();
  start();
  say(`${MARKER} ${enabled() ? "on" : config ? "off" : "unconfigured"}`);
  if (config && window.setInterval) window.setInterval(() => bridge.reconnectCheck(), 30 * 1000);
  return bridge;
}
