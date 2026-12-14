// Resource pack import of the web client in a real Chromium
// (client/web/asset_pack.js, platform/web/package_source/asset_pack.rs).
//
// The script answers every request of https://play.example.test/ from a
// finished deploy tree on disk (CDP Fetch), so no server is needed, the page
// is a secure context like the deployed one, and every asset request is
// counted. Build the tree with a WebSocket URL that leads nowhere
// (`web_deploy_tree.py finish --ws-url wss://game.example.test/ws`): the
// client stays on the login screen.
//
//   1. fresh browser: the login screen loads on demand (requests counted);
//   2. the pack is chosen in the panel and imported;
//   3. reload with the asset cache emptied: the same files come from the pack,
//      and the only asset request left is the content index;
//   4. (--altered-pack) another pack whose files do not match the release is
//      imported: every file is refused and downloaded again;
//   5. the pack is deleted in the panel: files are downloaded again.
//
// The pack paths are paths in the browser's file system; for the Docker
// browser copy the files in first (docker cp). Prints one JSON report line
// (test-only observability) and exits non-zero on failure.
//
//   node asset-pack-cdp.mjs --tree <dir> --pack /tmp/pack.xwrp \
//     [--altered-pack /tmp/altered.xwrp] [--cdp http://127.0.0.1:9223] [--timeout 300]

import { readFile } from "node:fs/promises";
import { join, normalize } from "node:path";

function option(name, fallback) {
  const index = process.argv.indexOf(name);
  return index > 0 ? process.argv[index + 1] : fallback;
}

const cdp = option("--cdp", process.env.XLQY_CDP_URL ?? "http://127.0.0.1:9223").replace(/\/$/, "");
const tree = option("--tree");
const packPath = option("--pack");
const alteredPath = option("--altered-pack");
const timeoutMs = Number(option("--timeout", "300")) * 1000;
if (!tree || !packPath) {
  console.error("usage: --tree <deploy tree> --pack <pack path in the browser's file system>");
  process.exit(2);
}
const ORIGIN = "https://play.example.test";
const TYPES = { html: "text/html", js: "text/javascript", wasm: "application/wasm", png: "image/png", jpg: "image/jpeg", mp3: "audio/mpeg", wav: "audio/wav" };

const version = await (await fetch(`${cdp}/json/version`)).json();
const socket = new WebSocket(version.webSocketDebuggerUrl);
let nextId = 1;
const pending = new Map();
let onEvent = () => {};
socket.addEventListener("message", (event) => {
  const message = JSON.parse(event.data);
  const waiter = message.id && pending.get(message.id);
  if (!waiter) return onEvent(message);
  pending.delete(message.id);
  if (message.error) waiter.reject(new Error(JSON.stringify(message.error)));
  else waiter.resolve(message.result);
});
await new Promise((resolve) => socket.addEventListener("open", resolve, { once: true }));
function send(method, params = {}, sessionId = undefined) {
  const id = nextId++;
  socket.send(JSON.stringify({ id, method, params, sessionId }));
  return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
}

// A normal window, as players use: a private context keeps IndexedDB in memory
// and cannot hold a full pack. The test origin's storage is emptied before
// and after instead.
const { targetId } = await send("Target.createTarget", { url: "about:blank" });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
const session = (method, params) => send(method, params, sessionId);
const clearStorage = () => session("Storage.clearDataForOrigin", { origin: "https://play.example.test", storageTypes: "all" });
await clearStorage();

let requested = [];
onEvent = async (message) => {
  if (message.sessionId !== sessionId || message.method !== "Fetch.requestPaused") return;
  const { requestId, request } = message.params;
  const path = decodeURIComponent(new URL(request.url).pathname);
  if (path.startsWith("/assets/")) requested.push(path.slice("/assets/".length));
  const file = normalize(path === "/" ? "/index.html" : path);
  let body = null;
  if (request.url.startsWith(`${ORIGIN}/`)) body = await readFile(join(tree, file)).catch(() => null);
  await session("Fetch.fulfillRequest", {
    requestId,
    responseCode: body ? 200 : 404,
    responseHeaders: [
      { name: "Content-Type", value: TYPES[file.split(".").pop()] ?? "application/octet-stream" },
      { name: "Cache-Control", value: "no-store" },
    ],
    body: body ? body.toString("base64") : "",
  }).catch(() => {});
};
await session("Page.enable");
await session("DOM.enable");
await session("Runtime.enable");
await session("Network.enable");
await session("Network.setCacheDisabled", { cacheDisabled: true });
await session("Fetch.enable", { patterns: [{ urlPattern: "*" }] });

async function evaluate(expression) {
  const { result, exceptionDetails } = await session("Runtime.evaluate", {
    expression,
    returnByValue: true,
    awaitPromise: true,
  });
  if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
  return result.value;
}

async function until(what, expression, ms = timeoutMs) {
  const deadline = Date.now() + ms;
  for (;;) {
    const value = await evaluate(expression).catch(() => null);
    if (value) return value;
    if (Date.now() > deadline) throw new Error(`timed out: ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
}

const STREAM = "JSON.parse(window.xlqy_render()).asset_stream";
const text = (name) => `document.querySelector('.xlqy-pack-${name}').textContent`;
const click = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`);

// Load the page and wait until the login screen asks for nothing more.
async function visit() {
  await evaluate("indexedDB.deleteDatabase('xlqy-assets') && true").catch(() => {});
  requested = [];
  await session("Page.navigate", { url: `${ORIGIN}/?locale=zh` });
  await until("first frame", "!!window.xlqyLoading && window.xlqyLoading.state.done");
  let quiet = 0;
  let last = -1;
  while (quiet < 12) {
    await new Promise((resolve) => setTimeout(resolve, 500));
    const requests = (await evaluate(STREAM).catch(() => null))?.requests ?? -1;
    quiet = requests === last && requests > 0 ? quiet + 1 : 0;
    last = requests;
  }
  const stream = await evaluate(STREAM);
  // Sounds go straight to the page's audio elements.
  const assets = requested.filter((path) => !path.startsWith("content-index") && !path.endsWith(".wav"));
  return { requests: assets.length, assets, stream };
}

async function choose(path) {
  await click("#xlqy-pack-open");
  const { root } = await session("DOM.getDocument");
  const { nodeId } = await session("DOM.querySelector", { nodeId: root.nodeId, selector: ".xlqy-pack-file" });
  const started = Date.now();
  await session("DOM.setFileInputFiles", { nodeId, files: [path] });
  await until("import started", `document.querySelector('#xlqy-pack').dataset.busy === 'true' || ${text("message")} !== ''`);
  await until("import finished", "document.querySelector('#xlqy-pack').dataset.busy === 'false'");
  const result = { ms: Date.now() - started, message: await evaluate(text("message")), state: await evaluate(text("state")) };
  await click(".xlqy-pack-close");
  return result;
}

const problems = [];
const check = (condition, problem) => condition || problems.push(problem);
const report = {};
const brief = ({ requests, assets, stream }) => ({
  requests,
  sample: assets.slice(0, 3),
  fetches: stream.fetches,
  imported_files: stream.imported_files,
  imported_bytes: stream.imported_bytes,
  imported_stale: stream.imported_stale,
  failures: stream.failures,
});
try {
  await session("Page.navigate", { url: `${ORIGIN}/robots.txt` }); // the origin, before any storage
  const fresh = await visit();
  report.on_demand = brief(fresh);
  check(fresh.requests > 5, "the fresh login screen loaded nothing on demand");
  check(fresh.stream.imported_files === 0, "files came from a pack before any import");
  check(await evaluate("!document.getElementById('xlqy-pack-open').hidden"), "no import button on the login screen");

  report.import = await choose(packPath);
  check(report.import.message.startsWith("导入完成"), `import: ${report.import.message}`);

  const local = await visit();
  report.from_pack = brief(local);
  check(local.requests === 0, `${local.requests} asset requests with the pack: ${local.assets.slice(0, 5)}`);
  check(local.stream.imported_files > 5, "no file was read from the pack");
  check(local.stream.imported_stale === 0, "files of the matching pack were refused");
  check(local.stream.failures <= fresh.stream.failures, "new read failures with the pack");

  report.import_again = await choose(packPath);
  check(report.import_again.ms < report.import.ms, "importing the same pack again copied it again");

  if (alteredPath) {
    report.import_altered = await choose(alteredPath);
    check(report.import_altered.message.startsWith("导入完成"), `altered: ${report.import_altered.message}`);
    const altered = await visit();
    report.from_altered_pack = brief(altered);
    check(altered.stream.imported_stale > 5, "altered files were not refused");
    check(altered.requests === fresh.requests, "altered files were not all downloaded again");
    check(altered.stream.failures <= fresh.stream.failures, "new read failures with the altered pack");
  }

  await click("#xlqy-pack-open");
  await click(".xlqy-pack-remove");
  await click(".xlqy-pack-remove");
  await until("pack removed", `${text("state")} === '还没有导入资源包'`);
  const removed = await visit();
  report.after_removal = brief(removed);
  check(removed.stream.imported_files === 0 && removed.requests === fresh.requests, "the removed pack was still used");
} catch (error) {
  problems.push(String(error.message ?? error));
}
report.problems = problems;
console.log(JSON.stringify(report));
await clearStorage().catch(() => {});
await send("Target.closeTarget", { targetId }).catch(() => {});
socket.close();
process.exit(problems.length ? 1 : 0);
