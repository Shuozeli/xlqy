// Startup loading bar of the web client (browser web client and Electron page).
//
// Shown from the first paint until the client has drawn its first frame:
//   下载游戏      the WASM parts download (real bytes: each part is read as
//                a stream; the total comes from the page, see
//                tools/web_assets/web_deploy_tree.py),
//   加载资源索引  the client loads the content index,
//   启动中        WASM compile and client start-up.
// The client reports its stages through `window.xlqyLoading.stage(name)`
// and removes the bar with `done()` (platform/web/package_source/startup.rs).
// The download survives a lossy path (docs/web-on-demand-assets.md §3.7):
// every request has a header deadline and a stall deadline, a failed or
// stalled part is retried with growing delays, resumed with `Range` when the
// origin answers 206, and each retry moves to the next origin: the page's own
// origin first, then the mirrors the page names (`xlqy-mirror-bases`). The
// client's JS glue is imported the same way. When every attempt failed the
// bar shows a retry button that resumes in the page (no reload, bytes kept)
// and, when the page names one (`xlqy-fallback-entry`), a link to the backup
// entry page. A start-up crash shows the message and reloads on retry.
// A browser too old for the game is told so: before the download when it lacks
// WebAssembly reference types (Chromium < 96), or when it cannot read the page's
// module (Chromium < 89). One that cannot even read this file gets the same
// text from the small script after it in client/index.html.
// On a phone nothing is fetched until the player has chosen the web version
// (web/phone_gate.js).
// The page also names how many bytes travel (`xlqy-wasm-packed`: servers send
// the WASM compressed): the bar counts those, not the unpacked ones.
// The language follows the client rule (runtime/locale_pref.rs): `?locale=`,
// then the remembered `xlqy.locale`, then the browser language (zh* is
// Chinese, anything else English), Chinese when nothing is known.
(function (root) {
  "use strict";

  const TEXT = {
    zh: {
      name: "仙侣奇缘",
      download: "下载游戏",
      index: "加载资源索引",
      start: "启动中",
      failed: "加载失败，请检查网络后重试",
      noGraphics: "画面打不开：显卡没有响应。请重试，或更新显卡驱动",
      oldBrowser: "这个浏览器太旧，打不开网页版。请用新版的 Edge 或 Chrome，或者下载电脑版。",
      retry: "重试",
      fallback: "切换备用线路",
      step: (n, of) => `第 ${n}/${of} 步`,
      size: (received, total) => `约 ${received} / ${total} MB`,
      rate: (speed, seconds) => `${speed} · 还需约 ${seconds}`,
      seconds: (n) => (n >= 60 ? `${Math.ceil(n / 60)} 分钟` : `${Math.max(1, Math.round(n))} 秒`),
      hintDownload: "首次进入需要下载游戏，进城时再下约 20 MB，之后会快很多",
      hintStart: "正在启动，请稍候，不要关闭页面",
    },
    en: {
      name: "Xian Lv Qi Yuan",
      download: "Downloading game",
      index: "Loading asset index",
      start: "Starting",
      failed: "Loading failed. Check your network and try again.",
      noGraphics: "No picture: the graphics card did not answer. Try again, or update its driver.",
      oldBrowser: "This browser is too old for the web version. Use a current Edge or Chrome, or download the desktop version.",
      retry: "Retry",
      fallback: "Try the backup server",
      step: (n, of) => `Step ${n}/${of}`,
      size: (received, total) => `about ${received} / ${total} MB`,
      rate: (speed, seconds) => `${speed} · about ${seconds} left`,
      seconds: (n) => (n >= 60 ? `${Math.ceil(n / 60)} min` : `${Math.max(1, Math.round(n))} s`),
      hintDownload: "The first visit downloads the game, and about 20 MB more in the city; later visits are much faster",
      hintStart: "Starting, please wait and keep this page open",
    },
  };
  // Share of the bar each stage reaches; the download fills up to its value.
  const STAGE_END = { download: 0.85, index: 0.92, start: 0.97 };
  const STAGE_STEP = { download: 1, index: 2, start: 3 };
  // Speed and time left need this much download time to be meaningful.
  const RATE_MIN_MS = 1500;
  // Shown states kept for browser tests (stage changes and every 1% step).
  const HISTORY_LIMIT = 160;
  const HISTORY_STEP = 0.01;
  // Network policy: attempts per part (each retry moves to the next origin),
  // deadlines for the response headers, for a body that stops delivering
  // and for the glue import, and the waits between attempts.
  const POLICY = {
    attempts: 8,
    headersMs: 12000,
    stallMs: 15000,
    moduleMs: 30000,
    backoffMs: [500, 1000, 2000, 4000, 8000],
  };
  // A module with one table of externref, as the client has.
  const REFERENCE_TYPES = [0, 0x61, 0x73, 0x6d, 1, 0, 0, 0, 4, 4, 1, 0x6f, 0, 0];
  // The page's script waits for it when there is no use going on.
  const NEVER = new Promise(() => {});
  // winit starts its event loop by throwing this on purpose.
  const CONTROL_FLOW = "Using exceptions for control flow";

  function localeCode(code) {
    if (!code) return null;
    // Locale::from_code: the primary subtag decides.
    const primary = String(code).trim().split(/[-_]/)[0].toLowerCase();
    return primary === "zh" || primary === "en" ? primary : null;
  }

  function resolveLocale(search, remembered, language) {
    const argument = new URLSearchParams(search || "").get("locale");
    const chosen = localeCode(argument) || localeCode(remembered);
    if (chosen) return chosen;
    if (language) return String(language).toLowerCase().startsWith("zh") ? "zh" : "en";
    return "zh";
  }

  /** What a browser too old for the game lacks, or null. */
  function missingFeature(window) {
    const wasm = window.WebAssembly;
    if (!wasm || typeof wasm.validate !== "function") return "WebAssembly";
    return wasm.validate(new Uint8Array(REFERENCE_TYPES)) ? null : "WebAssembly reference types";
  }

  /** Whether `error` says that this browser cannot read the game's script.
   * One that knows Object.hasOwn is new enough: there it is another script. */
  function unreadable(error, message, window) {
    const syntax = (error && error.name === "SyntaxError") || /\bSyntaxError\b/.test(message);
    return syntax && !(window.Object && window.Object.hasOwn);
  }

  function megabytes(bytes) {
    return (bytes / (1024 * 1024)).toFixed(1);
  }

  // Slow lines in KB/s: "0.1 MB/s" says too little.
  function speed(perSecond) {
    const kilobytes = perSecond / 1024;
    return kilobytes < 1024 ? `${Math.round(kilobytes)} KB/s` : `${megabytes(perSecond)} MB/s`;
  }

  // The loader's state machine; `view.render(model)` draws it, `view.remove()`
  // takes it off the page; `report(stage, error)` hears a failure (the page's
  // error reporting, web/observe).
  // `options`: `bases` (origins, the page's first), `policy` (POLICY
  // overrides), `reload` (retry after a start-up failure), `noGraphics`
  // (whether the graphics card is why: graphics_card.js), `missing` (what the
  // browser lacks, missingFeature), `engine` (its globals), `fallbackEntry`
  // and `page` (the backup entry page and the current page URL), `packed`
  // (how many bytes of the WASM travel) and `ready` (a promise the downloads
  // wait for).
  function createLoader(view, locale, clock, report, options) {
    const text = TEXT[locale] || TEXT.zh;
    const now = clock || (() => Date.now());
    const config = options || {};
    const bases = config.bases && config.bases.length ? config.bases : [""];
    const policy = Object.assign({}, POLICY, config.policy || {});
    const state = {
      stage: "download",
      received: 0,
      total: 0,
      fraction: 0,
      failed: false,
      noGraphics: false,
      oldBrowser: false,
      resumable: false,
      done: false,
      startedAt: null,
    };
    // The share of `total` that travels; 1 when the page does not say.
    const weight = () => (config.packed > 0 && config.packed < state.total ? config.packed / state.total : 1);
    const history = [];
    // Counters for browser tests; `preferred` is the origin new requests start on.
    const network = { attempts: 0, retries: 0, resumed: 0, restarted: 0, mirrored: 0, preferred: 0, lastError: null };
    let resumeWaiters = [];
    let wasmPromise = null;
    const fallback =
      config.fallbackEntry && !samePage(config.fallbackEntry, config.page)
        ? { href: config.fallbackEntry, label: text.fallback }
        : null;

    function remember(stage) {
      const last = history[history.length - 1];
      const moved = !last || last.stage !== stage || state.fraction - last.fraction >= HISTORY_STEP;
      if (!moved || history.length >= HISTORY_LIMIT) return;
      history.push({ t: now(), stage, fraction: state.fraction, received: state.received, total: state.total });
    }

    function render() {
      remember(state.failed ? "failed" : state.stage);
      let detail = "";
      if (state.stage === "download" && state.total > 0) {
        const [received, total] = [state.received * weight(), state.total * weight()].map(megabytes);
        detail = weight() < 1 ? text.size(received, total) : `${received} / ${total} MB`;
      }
      let rate = "";
      if (!state.failed && state.stage === "download" && state.total > 0 && state.startedAt !== null) {
        const elapsed = now() - state.startedAt;
        if (elapsed >= RATE_MIN_MS && state.received > 0) {
          const perSecond = (state.received * 1000) / elapsed;
          const left = Math.max(0, state.total - state.received) / perSecond;
          rate = text.rate(speed(perSecond * weight()), text.seconds(left));
        }
      }
      view.render({
        name: text.name,
        stage: state.failed ? "failed" : state.stage,
        title: state.failed ? failure() : text[state.stage],
        detail: state.failed ? "" : detail,
        fraction: state.fraction,
        retry: state.failed ? text.retry : null,
        // Another server has the same game.
        fallback: state.failed && !state.oldBrowser ? fallback : null,
        percent: `${Math.floor(state.fraction * 100)}%`,
        step: state.failed ? "" : text.step(STAGE_STEP[state.stage], 3),
        rate,
        hint: state.failed ? "" : state.stage === "download" ? text.hintDownload : text.hintStart,
        busy: !state.failed && state.stage !== "download",
      });
    }

    function failure() {
      if (state.oldBrowser) return text.oldBrowser;
      return state.noGraphics ? text.noGraphics : text.failed;
    }

    function advance(fraction) {
      state.fraction = Math.max(state.fraction, Math.min(1, fraction));
    }

    const loader = {
      state,
      history,
      bytes(received, total) {
        if (state.done || state.failed) return;
        if (state.startedAt === null) state.startedAt = now();
        state.received = received;
        state.total = total;
        if (total > 0) advance((STAGE_END.download * Math.min(received, total)) / total);
        render();
      },
      stage(name) {
        if (state.done || state.failed || !(name in STAGE_END)) return;
        if (name !== "download") advance(STAGE_END.download);
        state.stage = name;
        render();
      },
      network,
      fail(error, resumable) {
        if (state.done || state.failed) return false;
        const message = String((error && (error.message || error.reason)) || error || "");
        if (message.includes(CONTROL_FLOW)) return false;
        state.failed = true;
        state.oldBrowser = !!config.missing || unreadable(error, message, config.engine || root);
        state.noGraphics = !!(config.noGraphics && config.noGraphics());
        state.resumable = !!resumable;
        render();
        if (report) {
          try {
            report(state.stage, error);
          } catch (_error) {
            // reporting never breaks the retry message
          }
        }
        return true;
      },
      done() {
        if (state.done) return;
        state.done = true;
        state.fraction = 1;
        remember("done");
        view.remove();
      },
      // The retry button: resume a failed download in the page, or reload
      // after any other failure.
      retry() {
        if (!state.failed) return;
        if (!state.resumable) {
          if (config.reload) config.reload();
          return;
        }
        state.failed = false;
        state.resumable = false;
        render();
        const waiters = resumeWaiters;
        resumeWaiters = [];
        for (const wake of waiters) wake();
      },
      // Fetch the WASM parts concurrently (each with retries, deadlines,
      // Range resume and origin fallback), reporting received bytes, and
      // join them; the total length must match the page's figure. A part
      // that used up its attempts shows the retry button and waits for it.
      wasm(parts, total, fetchFn) {
        if (config.missing) return NEVER;
        if (!wasmPromise) wasmPromise = downloadWasm(parts, total, fetchFn);
        return wasmPromise;
      },
      // Import the client's JS glue (`path` under the origins) with a
      // deadline per attempt, moving to the next origin on failure; a URL
      // tried before gets a query so the browser does not reuse its failure.
      async module(path, importFn) {
        if (config.missing) return NEVER;
        await config.ready;
        const load = importFn || ((url) => import(url));
        let lastError = null;
        for (let attempt = 0; attempt < policy.attempts; attempt += 1) {
          if (attempt > 0) await sleep(backoff(attempt));
          const origin = (network.preferred + attempt) % bases.length;
          let url = joinUrl(bases[origin], path);
          if (attempt >= bases.length) url += `?attempt=${attempt}`;
          network.attempts += 1;
          try {
            const module = await withDeadline(load(url), policy.moduleMs, `import ${url}`);
            network.preferred = origin;
            return module;
          } catch (error) {
            lastError = error;
            network.retries += 1;
          }
        }
        network.lastError = lastError;
        loader.fail(lastError);
        throw lastError;
      },
    };

    function backoff(attempt) {
      const delays = policy.backoffMs;
      return delays.length ? delays[Math.min(attempt - 1, delays.length - 1)] : 0;
    }

    function resumed() {
      return new Promise((resolve) => resumeWaiters.push(resolve));
    }

    async function downloadWasm(parts, total, fetchFn) {
      await config.ready;
      const get = fetchFn || root.fetch.bind(root);
      const jobs = parts.map((part) =>
        typeof part === "string" ? { path: part, size: null, chunks: [], received: 0 } : { ...part, chunks: [], received: 0 },
      );
      let received = 0;
      const count = (delta) => {
        received += delta;
        loader.bytes(received, total);
      };
      loader.bytes(0, total);
      for (;;) {
        try {
          const buffers = await Promise.all(
            jobs.map((job) => {
              if (!job.promise) {
                job.promise = fetchPart(get, job, count).catch((error) => {
                  job.promise = null;
                  throw error;
                });
              }
              return job.promise;
            }),
          );
          const bytes = new Uint8Array(total);
          let at = 0;
          for (const part of buffers) {
            if (at + part.length > total) throw new Error(`wasm: more than ${total} bytes`);
            bytes.set(part, at);
            at += part.length;
          }
          if (at !== total) throw new Error(`wasm: ${at} of ${total} bytes`);
          loader.stage("start");
          return bytes;
        } catch (error) {
          network.lastError = error;
          if (!loader.fail(error, true) && !state.failed) throw error;
          await resumed();
        }
      }
    }

    // One part: attempts across the origins; keeps the bytes it received
    // and asks for the rest with Range (an origin that answers 200 instead
    // restarts the part).
    async function fetchPart(get, job, count) {
      const start = network.preferred;
      let lastError = null;
      for (let attempt = 0; attempt < policy.attempts; attempt += 1) {
        if (attempt > 0) {
          network.retries += 1;
          await sleep(backoff(attempt));
        }
        const origin = (start + attempt) % bases.length;
        if (origin !== 0) network.mirrored += 1;
        network.attempts += 1;
        try {
          const bytes = await attemptPart(get, joinUrl(bases[origin], job.path), job, count);
          network.preferred = origin;
          return bytes;
        } catch (error) {
          lastError = error;
        }
      }
      throw lastError;
    }

    async function attemptPart(get, url, job, count) {
      const controller = typeof AbortController === "function" ? new AbortController() : null;
      let timer = null;
      const arm = (ms) => {
        clearTimeout(timer);
        if (controller) timer = setTimeout(() => controller.abort(), ms);
      };
      const init = { credentials: "omit" };
      if (controller) init.signal = controller.signal;
      if (job.received > 0) init.headers = { Range: `bytes=${job.received}-` };
      arm(policy.headersMs);
      try {
        const response = await get(url, init);
        if (!response.ok) throw new Error(`wasm part ${url}: HTTP ${response.status}`);
        if (job.received > 0) {
          const from = rangeStart(response);
          if (response.status === 206 && (from === null || from === job.received)) {
            network.resumed += 1;
          } else {
            network.restarted += 1;
            count(-job.received);
            job.chunks = [];
            job.received = 0;
          }
        }
        const accept = (value) => {
          if (job.size !== null && job.received + value.length > job.size) {
            throw new Error(`wasm part ${url}: more than ${job.size} bytes`);
          }
          job.chunks.push(value);
          job.received += value.length;
          count(value.length);
        };
        if (!response.body || typeof response.body.getReader !== "function") {
          arm(policy.stallMs * 4);
          accept(new Uint8Array(await response.arrayBuffer()));
        } else {
          const reader = response.body.getReader();
          for (;;) {
            arm(policy.stallMs);
            const { done, value } = await reader.read();
            if (done) break;
            accept(value);
          }
        }
        if (job.size !== null && job.received !== job.size) {
          throw new Error(`wasm part ${url}: ${job.received} of ${job.size} bytes`);
        }
        return joinChunks(job.chunks, job.received);
      } finally {
        clearTimeout(timer);
      }
    }

    if (config.missing) loader.fail(new Error(`browser too old: no ${config.missing}`));
    else render();
    return loader;
  }

  function joinChunks(chunks, length) {
    const joined = new Uint8Array(length);
    let at = 0;
    for (const chunk of chunks) {
      joined.set(chunk, at);
      at += chunk.length;
    }
    return joined;
  }

  // The first byte of a 206 answer (`Content-Range: bytes N-M/T`), or null
  // when the header is not readable.
  function rangeStart(response) {
    const header = response.headers && typeof response.headers.get === "function" ? response.headers.get("content-range") : null;
    const match = header && /^bytes (\d+)-/.exec(header);
    return match ? Number(match[1]) : null;
  }

  function joinUrl(base, path) {
    return `${String(base || "").replace(/\/+$/, "")}${path}`;
  }

  function sleep(ms) {
    return ms > 0 ? new Promise((resolve) => setTimeout(resolve, ms)) : Promise.resolve();
  }

  function withDeadline(promise, ms, what) {
    let timer = null;
    const deadline = new Promise((_resolve, reject) => {
      timer = setTimeout(() => reject(new Error(`${what}: no answer in ${ms} ms`)), ms);
    });
    return Promise.race([promise, deadline]).finally(() => clearTimeout(timer));
  }

  function samePage(a, b) {
    if (!a || !b) return false;
    try {
      const first = new URL(a);
      const second = new URL(b);
      return first.origin === second.origin && first.pathname === second.pathname;
    } catch (_error) {
      return false;
    }
  }

  // The origins: the page's asset base, then each mirror of the meta
  // (comma-separated absolute http(s) URLs) not already listed.
  function resolveBases(pageBase, mirrors) {
    const bases = [String(pageBase || "").replace(/\/+$/, "")];
    for (const entry of String(mirrors || "").split(",")) {
      const base = entry.trim().replace(/\/+$/, "");
      if (!/^https?:\/\//.test(base) || bases.includes(base)) continue;
      bases.push(base);
    }
    return bases;
  }

  // The page's `xlqy-wasm-parts` meta: "path size, path size".
  function parseParts(content) {
    const parts = [];
    for (const entry of String(content || "").split(",")) {
      const [path, size] = entry.trim().split(/\s+/);
      if (path && /^\d+$/.test(size || "")) parts.push({ path, size: Number(size) });
    }
    return parts;
  }

  // The DOM view: the #xlqy-loading overlay of client/index.html.
  function domView(document, onRetry) {
    const overlay = document.getElementById("xlqy-loading");
    if (!overlay) return null;
    const name = overlay.querySelector(".xlqy-loading-title");
    const title = overlay.querySelector(".xlqy-loading-stage");
    const detail = overlay.querySelector(".xlqy-loading-detail");
    const fill = overlay.querySelector(".xlqy-loading-fill");
    const retry = overlay.querySelector(".xlqy-loading-retry");
    const percent = overlay.querySelector(".xlqy-loading-percent");
    const step = overlay.querySelector(".xlqy-loading-step");
    const rate = overlay.querySelector(".xlqy-loading-rate");
    const hint = overlay.querySelector(".xlqy-loading-hint");
    const backup = overlay.querySelector(".xlqy-loading-fallback");
    const setText = (node, value) => {
      if (node) node.textContent = value || "";
    };
    retry.addEventListener("click", () => onRetry());
    return {
      render(model) {
        overlay.dataset.stage = model.stage;
        overlay.dataset.fraction = model.fraction.toFixed(4);
        name.textContent = model.name;
        title.textContent = model.title;
        detail.textContent = model.detail;
        fill.style.width = `${(model.fraction * 100).toFixed(1)}%`;
        overlay.classList.toggle("xlqy-loading-busy", !!model.busy);
        setText(percent, model.percent);
        setText(step, model.step);
        setText(rate, model.rate);
        setText(hint, model.hint);
        retry.hidden = !model.retry;
        if (model.retry) retry.textContent = model.retry;
        if (backup) {
          backup.hidden = !model.fallback;
          if (model.fallback) {
            backup.href = model.fallback.href;
            backup.textContent = model.fallback.label;
          }
        }
      },
      remove() {
        overlay.dataset.stage = "done";
        overlay.classList.add("xlqy-loading-gone");
        setTimeout(() => overlay.remove(), 300);
      },
    };
  }

  function rememberedLocale(window) {
    try {
      return window.localStorage.getItem("xlqy.locale");
    } catch (_error) {
      return null; // blocked storage only loses the convenience
    }
  }

  function pageMeta(document, name) {
    const node = document.querySelector(`meta[name="${name}"]`);
    return node ? String(node.getAttribute("content") || "").trim() : "";
  }

  function install(window) {
    const document = window.document;
    let loader = null;
    const view = domView(document, () => loader && loader.retry());
    if (!view) return null;
    const locale = resolveLocale(
      window.location.search,
      rememberedLocale(window),
      window.navigator && window.navigator.language,
    );
    document.documentElement.lang = locale === "en" ? "en" : "zh";
    const query = new URLSearchParams(window.location.search || "");
    const pageBase = pageMeta(document, "xlqy-asset-base") || new URL(".", window.location.href).href;
    loader = createLoader(
      view,
      locale,
      undefined,
      (stage, error) => {
        if (window.xlqyReport) window.xlqyReport.loadingFailed(stage, error);
      },
      {
        bases: resolveBases(pageBase, query.get("mirror-bases") || pageMeta(document, "xlqy-mirror-bases")),
        fallbackEntry: pageMeta(document, "xlqy-fallback-entry"),
        page: window.location.href,
        reload: () => window.location.reload(),
        noGraphics: () => !!window.xlqyNoGraphics,
        missing: missingFeature(window),
        packed: Number(pageMeta(document, "xlqy-wasm-packed")),
        ready: window.xlqyPhoneGate && window.xlqyPhoneGate.ask(window, locale),
      },
    );
    // The deployed page lists its WASM parts: start them now, while the
    // glue module is still being fetched; the module script joins them.
    // On desktop (Electron local bundle, no WASM parts), show "Starting"
    // immediately instead of freezing at 0% "Downloading game".
    const parts = parseParts(pageMeta(document, "xlqy-wasm-parts"));
    const total = parts.reduce((sum, part) => sum + part.size, 0);
    loader.wasmFromPage = () => loader.wasm(parts, total);
    window.xlqyLoading = loader;
    if (parts.length) {
      loader.wasmFromPage().catch(() => {});
    } else if (query.get("desktop-shell") === "electron") {
      loader.stage("start");
    }
    window.addEventListener("error", (event) => loader.fail(event.error || event.message));
    window.addEventListener("unhandledrejection", (event) => loader.fail(event.reason));
    return loader;
  }

  const api = {
    TEXT,
    STAGE_END,
    STAGE_STEP,
    POLICY,
    resolveLocale,
    resolveBases,
    parseParts,
    megabytes,
    missingFeature,
    createLoader,
    install,
  };
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  } else if (root.document) {
    install(root);
  }
})(typeof window !== "undefined" ? window : globalThis);
