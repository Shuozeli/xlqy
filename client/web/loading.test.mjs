// Tests of the startup loading bar (client/web/loading.js):
//   node --test client/web/loading.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const loading = require("./loading.js");

function recordingView() {
  const frames = [];
  return {
    frames,
    removed: false,
    render(model) {
      frames.push(model);
    },
    remove() {
      this.removed = true;
    },
    last() {
      return frames[frames.length - 1];
    },
  };
}

function streamedResponse(chunks, status = 200, headers = {}) {
  let index = 0;
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: { get: (name) => headers[name.toLowerCase()] ?? null },
    body: {
      getReader: () => ({
        read: async () =>
          index < chunks.length ? { done: false, value: chunks[index++] } : { done: true },
      }),
    },
  };
}

test("locale follows argument, then remembered choice, then browser language", () => {
  // Arrange
  const cases = [
    ["?locale=en", "zh", "zh-CN"],
    ["?locale=klingon", "en", "zh-CN"],
    ["", null, "zh-TW"],
    ["", null, "fr-FR"],
    ["", null, undefined],
  ];

  // Act
  const locales = cases.map(([search, remembered, language]) =>
    loading.resolveLocale(search, remembered, language),
  );

  // Assert
  assert.deepEqual(locales, ["en", "en", "zh", "en", "zh"]);
});

test("download stage reports real bytes and fills the bar monotonically", () => {
  // Arrange
  const view = recordingView();
  const loader = loading.createLoader(view, "zh");

  // Act
  loader.bytes(5 * 1024 * 1024, 20 * 1024 * 1024);
  loader.bytes(10 * 1024 * 1024, 20 * 1024 * 1024);

  // Assert
  const fractions = view.frames.map((frame) => frame.fraction);
  assert.deepEqual(fractions, [...fractions].sort((a, b) => a - b));
  assert.equal(view.last().title, "下载游戏");
  assert.equal(view.last().detail, "10.0 / 20.0 MB");
  assert.ok(Math.abs(view.last().fraction - loading.STAGE_END.download / 2) < 1e-9);
});

test("client stages show in English and never move the bar back", () => {
  // Arrange
  const view = recordingView();
  const loader = loading.createLoader(view, "en");
  loader.bytes(100, 100);

  // Act
  loader.stage("index");
  const indexFrame = view.last();
  loader.stage("start");

  // Assert
  assert.equal(indexFrame.title, "Loading asset index");
  assert.equal(view.last().title, "Starting");
  assert.equal(view.last().detail, "");
  assert.ok(view.last().fraction >= indexFrame.fraction);
});

test("done removes the overlay and ignores later stages", () => {
  // Arrange
  const view = recordingView();
  const loader = loading.createLoader(view, "zh");

  // Act
  loader.done();
  loader.stage("index");

  // Assert
  assert.equal(view.removed, true);
  assert.equal(view.frames.length, 1);
  assert.equal(loader.state.fraction, 1);
});

test("wasm parts are streamed, joined and checked against the page total", async () => {
  // Arrange
  const view = recordingView();
  const loader = loading.createLoader(view, "zh");
  const parts = {
    "/a.wasm": [Uint8Array.of(1, 2), Uint8Array.of(3)],
    "/b.wasm": [Uint8Array.of(4, 5)],
  };
  const fetchPart = async (url) => streamedResponse(parts[url]);

  // Act
  const bytes = await loader.wasm(["/a.wasm", "/b.wasm"], 5, fetchPart);

  // Assert
  assert.deepEqual([...bytes], [1, 2, 3, 4, 5]);
  const details = view.frames.filter((frame) => frame.stage === "download").map((frame) => frame.detail);
  assert.ok(details.length >= 4, "a frame per received chunk");
  assert.equal(view.last().title, "启动中");
});

test("winit's control-flow exception is not a start-up failure", () => {
  // Arrange
  const view = recordingView();
  const loader = loading.createLoader(view, "zh");

  // Act
  const failed = loader.fail(new Error("Using exceptions for control flow, don't mind me."));

  // Assert
  assert.equal(failed, false);
  assert.equal(view.last().stage, "download");
});

test("history keeps stage changes and 1% steps for browser tests", () => {
  // Arrange
  const view = recordingView();
  let clock = 0;
  const loader = loading.createLoader(view, "zh", () => clock++);

  // Act
  for (let received = 0; received <= 1000; received += 1) loader.bytes(received, 1000);
  loader.stage("index");
  loader.stage("start");
  loader.done();

  // Assert
  const stages = [...new Set(loader.history.map((entry) => entry.stage))];
  assert.deepEqual(stages, ["download", "index", "start", "done"]);
  const downloads = loader.history.filter((entry) => entry.stage === "download");
  assert.ok(downloads.length > 50 && downloads.length < 120, `${downloads.length} download entries`);
  const received = downloads.map((entry) => entry.received);
  assert.deepEqual(received, [...received].sort((a, b) => a - b));
});

test("download shows percent, step, speed and time left once a rate is known", () => {
  // Arrange
  let clock = 0;
  const view = recordingView();
  const loader = loading.createLoader(view, "zh", () => clock);
  const mb = 1024 * 1024;

  // Act: 10 of 50 MB after 2 seconds = 5 MB/s, 8 s left.
  loader.bytes(0, 50 * mb);
  const early = view.last();
  clock = 2000;
  loader.bytes(10 * mb, 50 * mb);

  // Assert
  assert.equal(early.rate, "", "no rate before enough time has passed");
  assert.equal(view.last().percent, "17%");
  assert.equal(view.last().step, "第 1/3 步");
  assert.equal(view.last().rate, "5.0 MB/s · 还需约 8 秒");
  assert.equal(view.last().hint, "首次进入需要下载游戏，进城时再下约 20 MB，之后会快很多");
  assert.equal(view.last().busy, false);
});

test("the bar counts the bytes that travel, not the unpacked ones", () => {
  // Arrange: 50 MB of WASM that travel as 15 MB.
  let clock = 0;
  const view = recordingView();
  const mb = 1024 * 1024;
  const loader = loading.createLoader(view, "zh", () => clock, undefined, { packed: 15 * mb });

  // Act: a fifth after 20 seconds.
  loader.bytes(0, 50 * mb);
  clock = 20_000;
  loader.bytes(10 * mb, 50 * mb);

  // Assert
  assert.equal(view.last().detail, "约 3.0 / 15.0 MB");
  assert.equal(view.last().rate, "154 KB/s · 还需约 2 分钟");
  assert.equal(view.last().percent, "17%");
});

test("a page that does not name the packed size counts as before", () => {
  // Arrange
  const mb = 1024 * 1024;
  const views = [undefined, Number(""), Number("x"), 60 * mb].map((packed) => {
    const view = recordingView();
    loading.createLoader(view, "zh", () => 0, undefined, { packed }).bytes(10 * mb, 50 * mb);
    return view;
  });

  // Act
  const details = views.map((view) => view.last().detail);

  // Assert
  assert.deepEqual(details, Array(4).fill("10.0 / 50.0 MB"));
});

test("nothing is downloaded before a phone's player has chosen the web version", async () => {
  // Arrange
  const asked = [];
  let choose;
  const ready = new Promise((resolve) => (choose = resolve));
  const loader = loading.createLoader(recordingView(), "zh", () => 0, undefined, { ready });
  const wasm = loader.wasm(["/a.wasm"], 1, async (url) => {
    asked.push(url);
    return streamedResponse([new Uint8Array(1)]);
  });
  const glue = loader.module("/a.js", async (url) => {
    asked.push(url);
    return {};
  });
  await new Promise((resolve) => setTimeout(resolve, 20));
  const before = asked.length;

  // Act
  choose();
  await Promise.all([wasm, glue]);

  // Assert
  assert.equal(before, 0);
  assert.deepEqual(asked.sort(), ["/a.js", "/a.wasm"]);
});

test("start-up stages are busy and the failure clears step and hint", () => {
  // Arrange
  const view = recordingView();
  const loader = loading.createLoader(view, "en", () => 0);

  // Act
  loader.stage("start");
  const starting = view.last();
  loader.fail(new Error("boom"));

  // Assert
  assert.equal(starting.step, "Step 3/3");
  assert.equal(starting.busy, true);
  assert.equal(starting.hint, "Starting, please wait and keep this page open");
  assert.equal(view.last().step, "");
  assert.equal(view.last().hint, "");
  assert.equal(view.last().busy, false);
});

test("a failure is reported once with its stage, the control-flow throw never", () => {
  // Arrange
  const reports = [];
  const loader = loading.createLoader(recordingView(), "zh", () => 0, (stage, error) => reports.push([stage, error.message]));

  // Act
  loader.fail(new Error("Using exceptions for control flow, don't mind me"));
  loader.stage("index");
  loader.fail(new Error("index HTTP 503"));
  loader.fail(new Error("second"));

  // Assert
  assert.deepEqual(reports, [["index", "index HTTP 503"]]);
});

test("a start that failed for want of the graphics card says so", () => {
  // Arrange
  const view = recordingView();
  const loader = loading.createLoader(view, "zh", () => 0, null, { noGraphics: () => true });

  // Act
  loader.fail(new Error("unreachable"));

  // Assert
  assert.equal(view.last().title, "画面打不开：显卡没有响应。请重试，或更新显卡驱动");
  assert.equal(view.last().retry, "重试");
});

test("a browser without reference types is told at once, before any download", () => {
  // Arrange
  const view = recordingView();
  const reports = [];
  let fetches = 0;
  const old = { WebAssembly: { validate: () => false } };

  // Act
  const missing = loading.missingFeature(old);
  const loader = loading.createLoader(view, "zh", () => 0, (stage, error) => reports.push([stage, error.message]), {
    missing,
    fallbackEntry: "https://backup.example.com/",
    page: "https://play.example.com/",
  });
  void loader.wasm([{ path: "/a.wasm", size: 1 }], 1, () => (fetches += 1));
  void loader.module("/app.js", () => (fetches += 1));

  // Assert
  assert.equal(view.last().title, loading.TEXT.zh.oldBrowser);
  assert.equal(view.last().fallback, null);
  assert.deepEqual(reports, [["download", "browser too old: no WebAssembly reference types"]]);
  assert.equal(fetches, 0);
});

test("this browser has what the game needs, one without WebAssembly has not", () => {
  // Arrange
  const browsers = [globalThis, {}];

  // Act
  const missing = browsers.map((browser) => loading.missingFeature(browser));

  // Assert
  assert.deepEqual(missing, [null, "WebAssembly"]);
});

test("a page script that an old browser cannot read names the browser, not the network", () => {
  // Arrange
  const cases = [
    [new SyntaxError("Unexpected reserved word"), { Object: {} }, "oldBrowser"],
    ["Uncaught SyntaxError: Unexpected reserved word", { Object: {} }, "oldBrowser"],
    // Somebody else's broken script in a browser that is new enough.
    [new SyntaxError("Unexpected token '<'"), globalThis, "failed"],
    [new TypeError("Failed to fetch"), { Object: {} }, "failed"],
  ];

  // Act
  const titles = cases.map(([error, engine]) => {
    const view = recordingView();
    loading.createLoader(view, "en", () => 0, null, { engine }).fail(error);
    return view.last().title;
  });

  // Assert
  assert.deepEqual(titles, cases.map(([, , key]) => loading.TEXT.en[key]));
});

test("a throwing reporter does not break the failure message", () => {
  // Arrange
  const view = recordingView();
  const loader = loading.createLoader(view, "en", () => 0, () => {
    throw new Error("reporter down");
  });

  // Act
  const failed = loader.fail(new Error("boom"));

  // Assert
  assert.equal(failed, true);
  assert.equal(view.last().stage, "failed");
  assert.equal(view.last().retry, "Retry");
});

// --- Network robustness (retries, deadlines, Range resume, mirrors) ---

// Fast policy for tests: tiny deadlines and no real waiting.
const FAST = { attempts: 4, headersMs: 30, stallMs: 30, moduleMs: 30, backoffMs: [0] };

// A response whose body delivers `chunks` and then hangs until aborted.
function stallingResponse(chunks, signal, status = 200, headers = {}) {
  let index = 0;
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: { get: (name) => headers[name.toLowerCase()] ?? null },
    body: {
      getReader: () => ({
        read: () =>
          index < chunks.length
            ? Promise.resolve({ done: false, value: chunks[index++] })
            : new Promise((_resolve, reject) => {
                signal.addEventListener("abort", () => reject(new Error("aborted")));
              }),
      }),
    },
  };
}

function never(signal) {
  return new Promise((_resolve, reject) => signal.addEventListener("abort", () => reject(new Error("aborted"))));
}

function mirrored(view, locale = "zh", extra = {}) {
  return loading.createLoader(view, locale, () => 0, undefined, {
    bases: ["https://cdn.test", "https://mirror.test/web"],
    policy: FAST,
    ...extra,
  });
}

test("mirror bases are parsed, trimmed and never repeat the page origin", () => {
  // Arrange
  const meta = " https://mirror.test/web/ ,https://cdn.test, ftp://bad.test,,http://lan.test:81";

  // Act
  const bases = loading.resolveBases("https://cdn.test/", meta);

  // Assert
  assert.deepEqual(bases, ["https://cdn.test", "https://mirror.test/web", "http://lan.test:81"]);
});

test("a stalled part is aborted and resumed with Range from the mirror", async () => {
  // Arrange
  const view = recordingView();
  const loader = mirrored(view);
  const calls = [];
  const get = async (url, init) => {
    calls.push([url, init.headers && init.headers.Range]);
    if (url.startsWith("https://cdn.test")) return stallingResponse([Uint8Array.of(1, 2)], init.signal);
    return streamedResponse([Uint8Array.of(3, 4)], 206, { "content-range": "bytes 2-3/4" });
  };

  // Act
  const bytes = await loader.wasm([{ path: "/a.wasm", size: 4 }], 4, get);

  // Assert
  assert.deepEqual([...bytes], [1, 2, 3, 4]);
  assert.deepEqual(calls, [
    ["https://cdn.test/a.wasm", undefined],
    ["https://mirror.test/web/a.wasm", "bytes=2-"],
  ]);
  assert.equal(loader.network.resumed, 1);
  assert.equal(view.last().title, "启动中");
});

test("a full answer to a Range request restarts the part without duplicate bytes", async () => {
  // Arrange
  const view = recordingView();
  const loader = mirrored(view);
  let call = 0;
  const get = async (_url, init) =>
    call++ === 0
      ? stallingResponse([Uint8Array.of(1, 2)], init.signal)
      : streamedResponse([Uint8Array.of(1, 2, 3, 4)]);

  // Act
  const bytes = await loader.wasm([{ path: "/a.wasm", size: 4 }], 4, get);

  // Assert
  assert.deepEqual([...bytes], [1, 2, 3, 4]);
  assert.equal(loader.network.restarted, 1);
  assert.equal(loader.state.received, 4, "the discarded bytes are not counted twice");
});

test("a 206 starting at the wrong offset is discarded", async () => {
  // Arrange
  const loader = mirrored(recordingView());
  let call = 0;
  const get = async (_url, init) => {
    call += 1;
    if (call === 1) return stallingResponse([Uint8Array.of(1, 2)], init.signal);
    if (call === 2) return streamedResponse([Uint8Array.of(9, 9)], 206, { "content-range": "bytes 0-1/4" });
    return streamedResponse([Uint8Array.of(1, 2, 3, 4)]);
  };

  // Act
  const bytes = await loader.wasm([{ path: "/a.wasm", size: 4 }], 4, get);

  // Assert
  assert.deepEqual([...bytes], [1, 2, 3, 4]);
});

test("a request whose headers never arrive moves to the next origin", async () => {
  // Arrange
  const loader = mirrored(recordingView());
  const urls = [];
  const get = async (url, init) => {
    urls.push(url);
    return url.startsWith("https://cdn.test") ? never(init.signal) : streamedResponse([Uint8Array.of(7)]);
  };

  // Act
  const bytes = await loader.wasm([{ path: "/a.wasm", size: 1 }], 1, get);

  // Assert
  assert.deepEqual([...bytes], [7]);
  assert.deepEqual(urls, ["https://cdn.test/a.wasm", "https://mirror.test/web/a.wasm"]);
});

test("after a part completes on the mirror the next part starts there", async () => {
  // Arrange
  const loader = mirrored(recordingView());
  const urls = [];
  const get = async (url) => {
    urls.push(url);
    if (url === "https://cdn.test/a.wasm") return streamedResponse([], 503);
    return streamedResponse([Uint8Array.of(1)]);
  };

  // Act
  await loader.wasm([{ path: "/a.wasm", size: 1 }], 1, get);
  await loader.module("/b.js", async (url) => ({ url }));

  // Assert
  assert.deepEqual(urls, ["https://cdn.test/a.wasm", "https://mirror.test/web/a.wasm"]);
  assert.equal(loader.network.preferred, 1);
});

test("exhausted attempts show retry; retry resumes in the page without reloading", async () => {
  // Arrange
  const view = recordingView();
  let reloads = 0;
  const loader = mirrored(view, "zh", { reload: () => reloads++ });
  let online = false;
  const get = async () => (online ? streamedResponse([Uint8Array.of(5, 6)]) : streamedResponse([], 503));
  const result = loader.wasm([{ path: "/a.wasm", size: 2 }], 2, get);
  await waitFor(() => view.last().stage === "failed");
  const failed = view.last();

  // Act
  online = true;
  loader.retry();
  const bytes = await result;

  // Assert
  assert.equal(failed.title, "加载失败，请检查网络后重试");
  assert.equal(failed.retry, "重试");
  assert.deepEqual([...bytes], [5, 6]);
  assert.equal(reloads, 0);
  assert.equal(view.last().stage, "start");
});

test("a part that always ends short is never handed to the compiler", async () => {
  // Arrange
  const view = recordingView();
  const loader = mirrored(view, "en");
  const get = async () => streamedResponse([Uint8Array.of(1, 2)]);

  // Act
  loader.wasm([{ path: "/a.wasm", size: 3 }], 3, get);
  await waitFor(() => view.last().stage === "failed");

  // Assert
  assert.equal(view.last().retry, "Retry");
  assert.match(String(loader.network.lastError), /2 of 3 bytes/);
});

test("the failure offers the backup entry page when it is another page", async () => {
  // Arrange
  const view = recordingView();
  const loader = mirrored(view, "zh", {
    fallbackEntry: "https://mirror.test/web/",
    page: "https://cdn.test/",
  });

  // Act
  loader.fail(new Error("boom"));

  // Assert
  assert.deepEqual(view.last().fallback, { href: "https://mirror.test/web/", label: "切换备用线路" });
});

test("the backup entry is not offered on the backup page itself", () => {
  // Arrange
  const view = recordingView();
  const loader = mirrored(view, "en", {
    fallbackEntry: "https://mirror.test/web/",
    page: "https://mirror.test/web/?locale=en",
  });

  // Act
  loader.fail(new Error("boom"));

  // Assert
  assert.equal(view.last().fallback, null);
});

test("a start-up crash retry reloads the page", () => {
  // Arrange
  let reloads = 0;
  const loader = mirrored(recordingView(), "zh", { reload: () => reloads++ });
  loader.stage("start");
  loader.fail(new Error("panic"));

  // Act
  loader.retry();

  // Assert
  assert.equal(reloads, 1);
});

test("the glue module is imported from the mirror when the CDN fails", async () => {
  // Arrange
  const loader = mirrored(recordingView());
  const urls = [];
  const importer = async (url) => {
    urls.push(url);
    if (url.startsWith("https://cdn.test")) throw new TypeError("Failed to fetch dynamically imported module");
    return { default: "init", url };
  };

  // Act
  const module = await loader.module("/glue-0123456789abcdef.js", importer);

  // Assert
  assert.equal(module.url, "https://mirror.test/web/glue-0123456789abcdef.js");
  assert.deepEqual(urls, ["https://cdn.test/glue-0123456789abcdef.js", "https://mirror.test/web/glue-0123456789abcdef.js"]);
});

test("a hanging glue import times out and a repeated URL is cache-busted", async () => {
  // Arrange
  const loader = loading.createLoader(recordingView(), "zh", () => 0, undefined, { bases: [""], policy: FAST });
  const urls = [];
  const importer = (url) => {
    urls.push(url);
    return urls.length === 1 ? new Promise(() => {}) : Promise.resolve({ url });
  };

  // Act
  const module = await loader.module("/glue.js", importer);

  // Assert
  assert.deepEqual(urls, ["/glue.js", "/glue.js?attempt=1"]);
  assert.equal(module.url, "/glue.js?attempt=1");
});

test("page parts meta lists paths with sizes", () => {
  // Arrange
  const content = "/a.part0-0123456789abcdef.wasm 16777216, /a.part1-fedcba9876543210.wasm 12";

  // Act
  const parts = loading.parseParts(content);

  // Assert
  assert.deepEqual(parts, [
    { path: "/a.part0-0123456789abcdef.wasm", size: 16777216 },
    { path: "/a.part1-fedcba9876543210.wasm", size: 12 },
  ]);
  assert.deepEqual(loading.parseParts(""), []);
});

test("electron desktop shell without wasm parts starts immediately in the start stage", () => {
  const nodes = {
    ".xlqy-loading-title": { textContent: "" },
    ".xlqy-loading-stage": { textContent: "" },
    ".xlqy-loading-detail": { textContent: "" },
    ".xlqy-loading-fill": { style: { width: "" } },
    ".xlqy-loading-retry": { hidden: true, textContent: "", addEventListener() {} },
    ".xlqy-loading-percent": { textContent: "" },
    ".xlqy-loading-step": { textContent: "" },
    ".xlqy-loading-rate": { textContent: "" },
    ".xlqy-loading-hint": { textContent: "" },
    ".xlqy-loading-fallback": { hidden: true, href: "", textContent: "" },
  };
  const classes = new Set();
  const overlay = {
    dataset: {},
    classList: {
      toggle: (name, on) => (on ? classes.add(name) : classes.delete(name)),
      add: (name) => classes.add(name),
    },
    querySelector: (sel) => nodes[sel] || null,
    remove() {},
  };
  const win = {
    location: { href: "app://xlqy.local/xlqy-bevy-native/index.html?desktop-shell=electron&asset-store=off", search: "?desktop-shell=electron&asset-store=off", reload() {} },
    navigator: { language: "zh-CN" },
    WebAssembly,
    localStorage: { getItem: () => null },
    document: {
      documentElement: { lang: "" },
      getElementById: (id) => (id === "xlqy-loading" ? overlay : null),
      querySelector: () => null,
    },
    addEventListener() {},
  };

  const loader = loading.install(win);

  assert.ok(loader);
  assert.equal(overlay.dataset.stage, "start");
  assert.equal(nodes[".xlqy-loading-stage"].textContent, "启动中");
  assert.equal(classes.has("xlqy-loading-busy"), true);
});

async function waitFor(condition) {
  for (let i = 0; i < 200; i += 1) {
    if (condition()) return;
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
  throw new Error("condition not reached");
}
