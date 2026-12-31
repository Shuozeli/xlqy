import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import vm from "node:vm";
import { MARKER, createBridge, readPageConfig } from "../src/bridge.js";

const CONFIG = { dsn: "https://k@o1.ingest.example.test/42", environment: "staging", release: "xlqy@1+abc" };

function fakeSentry() {
  const calls = [];
  return {
    calls,
    hooks: null,
    init(config, hooks) {
      calls.push(["init", config]);
      this.hooks = hooks;
    },
    captureException: (error, hint) => calls.push(["exception", error, hint]),
    captureMessage: (message, hint) => calls.push(["message", message, hint]),
    addBreadcrumb: (crumb) => calls.push(["breadcrumb", crumb]),
  };
}

function fakeWindow(storage = {}) {
  const map = new Map(Object.entries(storage));
  return {
    localStorage: { getItem: (key) => (map.has(key) ? map.get(key) : null), setItem: (key, value) => map.set(key, value) },
    crypto: { getRandomValues: (bytes) => bytes.fill(7) },
    storage: map,
  };
}

function bridgeWith({ config = CONFIG, storage, now } = {}) {
  const sentry = fakeSentry();
  const lines = [];
  const window = fakeWindow(storage);
  const bridge = createBridge({ window, config, sentry, now, log: (line) => lines.push(line) });
  return { bridge, sentry, lines, window };
}

test("without a DSN nothing initialises and every report is a no-op", () => {
  // Arrange
  const { bridge, sentry, lines } = bridgeWith({ config: null });

  // Act
  const results = [bridge.panic("boom"), bridge.assetFailed("https://a/x", "missing"), bridge.loadingFailed("download", new Error("x"))];

  // Assert
  assert.deepEqual(results, [false, false, false]);
  assert.deepEqual(sentry.calls, []);
  assert.deepEqual(lines, [`${MARKER} unconfigured`]);
});

test("with a DSN Sentry starts once with the page configuration", () => {
  // Arrange / Act
  const { sentry, lines } = bridgeWith();

  // Assert
  assert.equal(sentry.calls.filter(([kind]) => kind === "init").length, 1);
  assert.deepEqual(sentry.calls[0][1], CONFIG);
  assert.deepEqual(lines, [`${MARKER} on`]);
});

test("the 发送错误报告 opt-out stored by the client keeps Sentry off", () => {
  // Arrange / Act
  const { bridge, sentry, lines } = bridgeWith({ storage: { "xlqy.options": "opt.25=0\n" } });
  const sent = bridge.panic("boom");

  // Assert
  assert.equal(sent, false);
  assert.deepEqual(sentry.calls, []);
  assert.deepEqual(lines, [`${MARKER} off`]);
});

test("switching reporting off drops events at once", () => {
  // Arrange
  const { bridge, sentry, lines } = bridgeWith();

  // Act
  bridge.setEnabled(false);
  const event = sentry.hooks.beforeSend({ message: "late" });
  const sent = bridge.panic("boom");

  // Assert
  assert.equal(event, null);
  assert.equal(sent, false);
  assert.equal(lines.at(-1), `${MARKER} off`);
});

test("beforeSend scrubs and identifies by the device id only", () => {
  // Arrange
  const { bridge, sentry } = bridgeWith();

  // Act
  const event = sentry.hooks.beforeSend({ message: "x password=hunter2", user: { ip_address: "203.0.113.1" } });

  // Assert
  assert.equal(event.message, "x password=[redacted]");
  assert.deepEqual(event.user, { id: "07".repeat(16) });
  assert.equal(event.tags, undefined);
});

test("a Rust panic becomes a fatal RustPanic exception with its formatted text", () => {
  // Arrange
  const { bridge, sentry } = bridgeWith();
  const text = "panicked at src/main.rs:10:5:\nwgpu adapter not found\nbacktrace:\n  0: f";

  // Act
  bridge.panic(text);

  // Assert
  const [kind, error, hint] = sentry.calls.at(-1);
  assert.equal(kind, "exception");
  assert.equal(error.name, "RustPanic");
  assert.equal(error.message, "panicked at src/main.rs:10:5:");
  assert.equal(hint.level, "fatal");
  assert.deepEqual(hint.tags, { kind: "panic", gpu: "yes" });
  assert.equal(hint.extra.panic, text);
});

test("the wasm abort trap after a reported panic is not reported again", () => {
  // Arrange
  const { bridge, sentry } = bridgeWith();
  const trap = { exception: { values: [{ type: "RuntimeError", value: "unreachable" }] } };
  const before = sentry.hooks.beforeSend(trap);

  // Act
  bridge.panic("panicked at a.rs:1:1:\nboom");
  const after = sentry.hooks.beforeSend(trap);

  // Assert
  assert.notEqual(before, null);
  assert.equal(after, null);
});

test("a loading failure reports once with its stage", () => {
  // Arrange
  const { bridge, sentry } = bridgeWith();

  // Act
  const first = bridge.loadingFailed("download", new Error("wasm part /x.wasm?token=t: HTTP 503"));
  const second = bridge.loadingFailed("start", new Error("again"));

  // Assert
  assert.deepEqual([first, second], [true, false]);
  const [, message, hint] = sentry.calls.at(-1);
  assert.equal(message, "startup failed at download: wasm part /x.wasm?token=[redacted] HTTP 503");
  assert.deepEqual(hint.tags, { kind: "startup" });
});

test("winit's control-flow exception is not a loading failure", () => {
  // Arrange
  const { bridge } = bridgeWith();

  // Act
  const sent = bridge.loadingFailed("start", new Error("Using exceptions for control flow, don't mind me"));

  // Assert
  assert.equal(sent, false);
});

test("asset failures add breadcrumbs and throttle events", () => {
  // Arrange
  const { bridge, sentry } = bridgeWith();

  // Act
  const sent = [];
  for (let index = 0; index < 12; index += 1) sent.push(bridge.assetFailed(`https://a.test/p${index}?k=v`, "read failed"));

  // Assert
  assert.equal(sent.filter(Boolean).length, 2);
  const events = sentry.calls.filter(([kind]) => kind === "message");
  assert.equal(events[0][2].extra.first_url, "https://a.test/p0");
  assert.equal(sentry.calls.filter(([kind]) => kind === "breadcrumb").length, 12);
});

test("the render path is logged and becomes a breadcrumb", () => {
  // Arrange
  const { bridge, sentry, lines } = bridgeWith();

  // Act
  bridge.renderPath("linear-fallback", "Rgba16Float not renderable+blendable");

  // Assert
  assert.equal(lines.at(-1), "[render] world compositing linear-fallback: Rgba16Float not renderable+blendable");
  const crumbs = sentry.calls.filter(([kind]) => kind === "breadcrumb");
  assert.deepEqual(crumbs.at(-1)[1], { category: "render", level: "warning", message: "world compositing linear-fallback: Rgba16Float not renderable+blendable" });
});

test("a render path chosen before reporting starts is recorded once it starts", () => {
  // Arrange
  const { bridge, sentry } = bridgeWith({ storage: { "xlqy.options": "opt.25=0\n" } });

  // Act
  bridge.renderPath("source-gamma");
  const before = sentry.calls.filter(([kind]) => kind === "breadcrumb").length;
  bridge.setEnabled(true);

  // Assert
  assert.equal(before, 0);
  assert.deepEqual(sentry.calls.filter(([kind]) => kind === "breadcrumb").map(([, crumb]) => crumb.message), ["world compositing source-gamma"]);
});

test("a reconnect storm reports once after the window", () => {
  // Arrange
  let clock = 0;
  const { bridge, sentry } = bridgeWith({ now: () => clock });

  // Act
  bridge.socketClosed(1006, false);
  clock = 4 * 60 * 1000;
  const due = bridge.socketClosed(1006, false);
  const again = bridge.reconnectCheck();

  // Assert
  assert.deepEqual([due, again], [true, false]);
  const [, message, hint] = sentry.calls.filter(([kind]) => kind === "message").at(-1);
  assert.equal(message, "reconnect failing for 4 min");
  assert.deepEqual(hint.extra, { closes: 2, last_close_code: 1006 });
});

test("sockets the page opens report their close codes; the socket is the native one", () => {
  // Arrange
  class FakeSocket {
    constructor(url) {
      this.url = url;
      this.listeners = {};
    }
    addEventListener(type, listener) {
      this.listeners[type] = listener;
    }
  }
  FakeSocket.OPEN = 1;
  const sentry = fakeSentry();
  const window = { ...fakeWindow(), WebSocket: FakeSocket };
  createBridge({ window, config: CONFIG, sentry, log: () => {} });

  // Act
  const socket = new window.WebSocket("wss://game.example.com/ws");
  socket.listeners.open();
  socket.listeners.close({ code: 1006, wasClean: false });

  // Assert
  assert.ok(socket instanceof FakeSocket);
  assert.equal(window.WebSocket.OPEN, 1);
  const crumbs = sentry.calls.filter(([kind]) => kind === "breadcrumb").map(([, crumb]) => crumb.message);
  assert.deepEqual(crumbs, ["open", "close 1006"]);
});

test("without a DSN the WebSocket constructor is left alone", () => {
  // Arrange
  function NativeSocket() {}
  const window = { ...fakeWindow(), WebSocket: NativeSocket };

  // Act
  createBridge({ window, config: null, sentry: fakeSentry(), log: () => {} });

  // Assert
  assert.equal(window.WebSocket, NativeSocket);
});

test("readPageConfig reads the reporting metas", () => {
  // Arrange
  const metas = {
    "xlqy-sentry-dsn": "https://k@o1.ingest.example.test/42",
    "xlqy-sentry-environment": "staging",
    "xlqy-sentry-release": "xlqy@1+abc",
  };
  const document = {
    querySelector: (selector) => {
      const name = /name="([^"]+)"/.exec(selector)[1];
      return name in metas ? { getAttribute: () => metas[name] } : null;
    },
  };

  // Act
  const config = readPageConfig(document);

  // Assert
  assert.deepEqual(config, CONFIG);
});

// The shipped bundle itself: an empty DSN meta makes no request at all.
const bundle = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "dist", "xlqy-observe.js");
test("the bundle with an empty DSN never touches the network", { skip: !existsSync(bundle) && "run `pnpm run build` first" }, () => {
  // Arrange
  const requests = [];
  const logs = [];
  const document = { querySelector: () => ({ getAttribute: () => "" }), createElement: () => ({}), readyState: "complete", getElementById: () => null };
  const context = {
    document,
    console: { info: (line) => logs.push(line), log() {}, warn() {}, error() {} },
    fetch: (...args) => requests.push(args),
    XMLHttpRequest: function () { requests.push("xhr"); },
    navigator: { sendBeacon: (...args) => requests.push(args) },
    localStorage: { getItem: () => null, setItem() {} },
    setInterval: () => 0,
    addEventListener() {},
  };
  context.window = context;
  context.globalThis = context;

  // Act
  vm.runInNewContext(readFileSync(bundle, "utf8"), context);
  const sent = context.xlqyReport.panic("boom");

  // Assert
  assert.equal(sent, false);
  assert.deepEqual(requests, []);
  assert.deepEqual(logs, [`${MARKER} unconfigured`]);
});

test("renderPath fallback sends one info diagnostic event per release and skips source-gamma", () => {
  const { bridge, sentry } = bridgeWith();

  bridge.renderPath("source-gamma", "ok");
  assert.equal(sentry.calls.filter(([k, , h]) => k === "message" && h?.tags?.kind === "render_fallback").length, 0);

  bridge.renderPath("linear-fallback", "Rgba16Float unavailable");
  bridge.renderPath("linear-fallback", "Rgba16Float unavailable");
  const fallbackEvents = sentry.calls.filter(([k, , h]) => k === "message" && h?.tags?.kind === "render_fallback");
  assert.equal(fallbackEvents.length, 1);
  assert.equal(fallbackEvents[0][2].level, "info");
  assert.deepEqual(fallbackEvents[0][2].extra, { render_path: "linear-fallback", detail: "Rgba16Float unavailable" });
});

test("handleDiagnosticLogRequest respects opt-out and uploads scrubbed logs with headers", async () => {
  const nowMs = 1_700_000_000_000;
  const posted = [];
  const sentry = fakeSentry();
  const window = fakeWindow();
  const bridge = createBridge({
    window,
    config: CONFIG,
    sentry,
    now: () => nowMs,
    log: () => {},
    fetch: async (url, init) => {
      posted.push({ url, init });
      return { ok: true, status: 200 };
    },
  });

  bridge.renderPath("source-gamma", "ok");
  const res = await bridge.handleDiagnosticLogRequest({
    requestId: "diag-1",
    uploadUrl: "https://diag.example.com/v1/diag-log",
    token: "secret-tok",
    expiresUnixMs: nowMs + 60_000,
    maxBytes: 256 * 1024,
    include: "game",
  });
  assert.equal(res.uploaded, true);
  assert.equal(posted.length, 1);
  assert.equal(posted[0].url, "https://diag.example.com/v1/diag-log");
  assert.equal(posted[0].init.headers["X-Diag-Request-Id"], "diag-1");
  assert.equal(posted[0].init.headers["X-Diag-Token"], "secret-tok");

  bridge.setEnabled(false);
  const blocked = await bridge.handleDiagnosticLogRequest({
    requestId: "diag-2",
    uploadUrl: "https://diag.example.com/v1/diag-log",
    token: "secret-tok-2",
    expiresUnixMs: nowMs + 60_000,
    maxBytes: 256 * 1024,
  });
  assert.deepEqual(blocked, { uploaded: false, reason: "opted_out" });
  assert.equal(posted.length, 1);
});

test("panic attaches scrubbed recent_logs tail (Trigger 2)", () => {
  const { bridge, sentry } = bridgeWith();
  bridge.renderPath("source-gamma", "ok");
  bridge.panic("panicked at src/main.rs:10:5:\nboom");
  const [, , hint] = sentry.calls.filter(([k]) => k === "exception").at(-1);
  assert.match(hint.extra.recent_logs, /world compositing source-gamma/);
});
