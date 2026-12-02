// Slow and lossy link check of the web client's startup loader
// (client/web/loading.js) and asset stream (platform/web/package_source):
// a finished deploy tree is served twice (a primary and a mirror origin,
// e.g. two serve-lib routes; a same-origin mirror route needs no CORS), and
// one task-owned tab on the dedicated
// headless E2E Chromium opens the primary page with `?mirror-bases=<mirror>`
// under a throttled link while the script injects failures into requests
// to the PRIMARY origin only:
//   * WASM parts: the 1st, 4th, 7th... request is reset (ConnectionReset),
//     the 2nd, 5th... is answered with the first half of its body (a
//     dropped connection mid-transfer: the loader must resume the rest with
//     Range from the mirror), the rest pass;
//   * the JS glue: its first request is reset;
//   * asset files (`/assets/...`): every --asset-reset-every'th is reset.
// The mirror is never touched, so every injected failure must be absorbed
// by retries, Range resume or the mirror fallback. The page must reach its
// first frame (the loading bar removed) within --timeout seconds without
// showing the failure message.
//
// Prints one JSON report line (test-only observability) and exits non-zero
// on failure.
//
//   node lossy-loader-cdp.mjs --page http://host:p1/ --mirror http://host:p2 \
//     [--cdp http://127.0.0.1:9223] [--download-kbps 4000] [--latency-ms 150] \
//     [--asset-reset-every 5] [--timeout 300] [--keep-tab]

function option(name, fallback) {
  const index = process.argv.indexOf(name);
  return index > 0 ? process.argv[index + 1] : fallback;
}

const cdp = option("--cdp", process.env.XLQY_CDP_URL ?? "http://127.0.0.1:9223").replace(/\/$/, "");
const page = option("--page");
const mirror = option("--mirror");
const downloadKbps = Number(option("--download-kbps", "4000"));
const latencyMs = Number(option("--latency-ms", "150"));
const assetResetEvery = Number(option("--asset-reset-every", "5"));
const timeoutS = Number(option("--timeout", "300"));
if (!page || !mirror) {
  console.error("usage: --page <primary page URL> --mirror <mirror base URL>");
  process.exit(2);
}
const primaryOrigin = new URL(page).origin;
const pageUrl = new URL(page);
pageUrl.searchParams.set("mirror-bases", mirror);

const version = await (await fetch(`${cdp}/json/version`)).json();
const socket = new WebSocket(version.webSocketDebuggerUrl);
let nextId = 1;
const pending = new Map();
const handlers = [];

function send(method, params = {}, sessionId = undefined) {
  const id = nextId++;
  const message = { id, method, params };
  if (sessionId) message.sessionId = sessionId;
  socket.send(JSON.stringify(message));
  return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
}

socket.addEventListener("message", (event) => {
  const message = JSON.parse(event.data);
  if (message.id && pending.has(message.id)) {
    const { resolve, reject } = pending.get(message.id);
    pending.delete(message.id);
    if (message.error) reject(new Error(JSON.stringify(message.error)));
    else resolve(message.result);
    return;
  }
  for (const handler of handlers) handler(message);
});
await new Promise((resolve) => socket.addEventListener("open", resolve, { once: true }));

const injected = { part_resets: 0, part_truncations: 0, part_passed: 0, glue_resets: 0, asset_resets: 0, asset_passed: 0 };
const seen = { primary_parts: 0, mirror_requests: 0, mirror_bytes: 0, mirror_ranges: 0 };
const mirrorRequests = new Set();
let partCount = 0;
let glueCount = 0;
let assetCount = 0;

const { targetId } = await send("Target.createTarget", { url: "about:blank" });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
const session = (method, params) => send(method, params, sessionId);

handlers.push(async (message) => {
  if (message.sessionId !== sessionId) return;
  if (message.method === "Network.requestWillBeSent") {
    const { request } = message.params;
    if (request.url.startsWith(mirror)) {
      seen.mirror_requests += 1;
      if (request.headers && (request.headers.Range || request.headers.range)) seen.mirror_ranges += 1;
    }
  }
  if (message.method === "Network.loadingFinished" && mirrorRequests.has(message.params.requestId)) {
    seen.mirror_bytes += message.params.encodedDataLength;
  }
  if (message.method === "Network.responseReceived" && message.params.response.url.startsWith(mirror)) {
    mirrorRequests.add(message.params.requestId);
  }
  if (message.method !== "Fetch.requestPaused") return;
  const { requestId, request } = message.params;
  const url = request.url;
  const resume = () => session("Fetch.continueRequest", { requestId }).catch(() => {});
  // The mirror may share the primary's origin (another route of the same
  // file server): it is never failed.
  if (!url.startsWith(primaryOrigin) || url.startsWith(mirror)) return resume();
  const path = new URL(url).pathname;
  try {
    if (/\.part\d+-[0-9a-f]{16}\.wasm$/.test(path)) {
      seen.primary_parts += 1;
      partCount += 1;
      if (partCount % 3 === 1) {
        injected.part_resets += 1;
        return await session("Fetch.failRequest", { requestId, errorReason: "ConnectionReset" });
      }
      if (partCount % 3 === 2) {
        // A connection that drops mid-transfer: only the first half arrives.
        const whole = Buffer.from(await (await fetch(url)).arrayBuffer());
        const half = whole.subarray(0, Math.floor(whole.length / 2));
        injected.part_truncations += 1;
        return await session("Fetch.fulfillRequest", {
          requestId,
          responseCode: 200,
          responseHeaders: [{ name: "Content-Type", value: "application/wasm" }],
          body: half.toString("base64"),
        });
      }
      injected.part_passed += 1;
      return resume();
    }
    if (/^\/xlqy-bevy-[0-9a-f]{16}\.js$/.test(path)) {
      glueCount += 1;
      if (glueCount === 1) {
        injected.glue_resets += 1;
        return await session("Fetch.failRequest", { requestId, errorReason: "ConnectionReset" });
      }
      return resume();
    }
    if (path.startsWith("/assets/")) {
      assetCount += 1;
      if (assetResetEvery > 0 && assetCount % assetResetEvery === 0) {
        injected.asset_resets += 1;
        return await session("Fetch.failRequest", { requestId, errorReason: "ConnectionReset" });
      }
      injected.asset_passed += 1;
      return resume();
    }
    return resume();
  } catch (_error) {
    return resume();
  }
});
await session("Network.enable", {});
await session("Network.setCacheDisabled", { cacheDisabled: true });
await session("Storage.clearDataForOrigin", { origin: primaryOrigin, storageTypes: "all" });
if (new URL(mirror).origin !== primaryOrigin) {
  await session("Storage.clearDataForOrigin", { origin: new URL(mirror).origin, storageTypes: "all" });
}
await session("Network.emulateNetworkConditions", {
  offline: false,
  latency: latencyMs,
  downloadThroughput: (downloadKbps * 1000) / 8,
  uploadThroughput: (1000 * 1000) / 8,
});
await session("Fetch.enable", { patterns: [{ urlPattern: `${primaryOrigin}/*`, requestStage: "Request" }] });
await session("Runtime.enable", {});

const started = Date.now();
await session("Page.navigate", { url: pageUrl.href });

async function evaluate(expression) {
  const result = await session("Runtime.evaluate", { expression, returnByValue: true });
  return result.result && result.result.value;
}

const probe = `(() => {
  const l = window.xlqyLoading;
  const overlay = document.getElementById('xlqy-loading');
  let stream = null;
  try { stream = window.xlqy_render ? JSON.parse(window.xlqy_render()).asset_stream : null; } catch (_e) {}
  return l ? { state: l.state, network: l.network, failedShown: overlay ? overlay.dataset.stage === 'failed' : false,
    overlay: !!overlay, stream: stream && { fetches: stream.fetches, retries: stream.retries,
    mirror_fetches: stream.mirror_fetches, failures: stream.failures } } : null;
})()`;

let last = null;
let sawFailed = false;
let firstFrameMs = null;
for (;;) {
  await new Promise((resolve) => setTimeout(resolve, 500));
  last = await evaluate(probe).catch(() => null);
  if (last && last.failedShown) sawFailed = true;
  if (last && last.state && last.state.done && firstFrameMs === null) firstFrameMs = Date.now() - started;
  // Let the asset stream run a little past the first frame (login screen).
  if (firstFrameMs !== null && Date.now() - started > firstFrameMs + 8000) break;
  if (Date.now() - started > timeoutS * 1000) break;
}

const report = {
  page: pageUrl.href,
  download_kbps: downloadKbps,
  latency_ms: latencyMs,
  first_frame_ms: firstFrameMs,
  saw_failure_message: sawFailed,
  injected,
  seen,
  loader: last && last.network,
  asset_stream: last && last.stream,
};
const problems = [];
if (firstFrameMs === null) problems.push("the page never reached its first frame");
if (sawFailed) problems.push("the loader showed the failure message");
if (injected.part_resets + injected.part_truncations === 0) problems.push("no part failure was injected");
if (injected.glue_resets === 0) problems.push("no glue failure was injected");
if (seen.mirror_requests === 0) problems.push("the mirror was never used");
if (injected.part_truncations > 0 && !(report.loader && report.loader.resumed > 0)) {
  problems.push("a cut part was not resumed with Range");
}
if (report.loader && report.loader.retries === 0) problems.push("the loader never retried");
if (assetResetEvery > 0 && injected.asset_resets === 0) problems.push("no asset failure was injected");
if (report.asset_stream && assetResetEvery > 0 && !report.asset_stream.mirror_fetches) {
  problems.push("the asset stream never fell back to the mirror");
}
report.problems = problems;
console.log(JSON.stringify(report));
await session("Fetch.disable", {}).catch(() => {});
if (!process.argv.includes("--keep-tab")) await send("Target.closeTarget", { targetId }).catch(() => {});
socket.close();
process.exit(problems.length ? 1 : 0);
