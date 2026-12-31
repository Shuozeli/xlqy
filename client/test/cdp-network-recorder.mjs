// Record one Chrome tab's HTTP traffic through CDP Network events.
//
// Attaches to the exact page target (the task-owned Pwright tab) on the
// headless E2E Chromium (tools/e2e/headless-chrome.sh), enables the Network domain and writes one
// JSONL line when a request starts ({"kind":"start","t","id","url"}) and when
// it finishes or fails:
//   {"kind":"done","t":<ms epoch>,"id":..,"url":..,"status":..,"type":..,
//    "start":<ms>,"bytes":<encoded>,"from_cache":bool,"failed":bool}
// The first line is {"ready":true}. SIGTERM/SIGINT flushes and exits.
//
// Usage: node cdp-network-recorder.mjs --target <id> --out <file.jsonl>
//          [--cdp http://127.0.0.1:9223] [--disable-cache] [--clear-origin <origin>]
//          [--silent-storage]  IndexedDB never answers, neither success nor error
import { createWriteStream } from "node:fs";

function option(name, fallback) {
  const index = process.argv.indexOf(name);
  return index > 0 ? process.argv[index + 1] : fallback;
}

const cdp = option("--cdp", process.env.XLQY_CDP_URL ?? "http://127.0.0.1:9223").replace(/\/$/, "");
const target = option("--target");
const outPath = option("--out");
const disableCache = process.argv.includes("--disable-cache");
if (!target || !outPath) {
  console.error("usage: --target <id> --out <file> [--cdp url] [--disable-cache]");
  process.exit(2);
}

const out = createWriteStream(outPath, { flags: "w" });
const write = (value) => out.write(JSON.stringify(value) + "\n");

const version = await (await fetch(`${cdp}/json/version`)).json();
const socket = new WebSocket(version.webSocketDebuggerUrl);
let nextId = 1;
const pending = new Map();
let sessionId = null;
const requests = new Map();

function send(method, params = {}, session = undefined) {
  const id = nextId++;
  const message = { id, method, params };
  if (session) message.sessionId = session;
  socket.send(JSON.stringify(message));
  return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
}

function finish(requestId, extra) {
  const request = requests.get(requestId);
  if (!request) return;
  requests.delete(requestId);
  write({ kind: "done", t: Date.now(), ...request, ...extra });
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
  if (message.sessionId !== sessionId) return;
  const params = message.params || {};
  switch (message.method) {
    case "Network.requestWillBeSent":
      if (params.request.url.startsWith("data:")) break;
      requests.set(params.requestId, {
        id: params.requestId,
        url: params.request.url,
        type: params.type || "",
        start: Date.now(),
        status: 0,
        from_cache: false,
      });
      write({ kind: "start", t: Date.now(), id: params.requestId, url: params.request.url });
      break;
    case "Network.responseReceived": {
      const request = requests.get(params.requestId);
      if (request) {
        request.status = params.response.status;
        request.from_cache = Boolean(
          params.response.fromDiskCache || params.response.fromServiceWorker,
        );
        request.mime = params.response.mimeType;
      }
      break;
    }
    case "Network.requestServedFromCache": {
      const request = requests.get(params.requestId);
      if (request) request.from_cache = true;
      break;
    }
    case "Network.loadingFinished":
      finish(params.requestId, { bytes: params.encodedDataLength, failed: false });
      break;
    case "Network.loadingFailed":
      finish(params.requestId, { bytes: 0, failed: true, error: params.errorText });
      break;
    // Game WebSocket traffic (login payload measurement): one line per
    // inbound message with its payload size; binary payloads are base64.
    case "Network.webSocketFrameReceived": {
      const data = params.response?.payloadData || "";
      const binary = params.response?.opcode === 2;
      const padding = data.endsWith("==") ? 2 : data.endsWith("=") ? 1 : 0;
      const bytes = binary ? Math.floor((data.length * 3) / 4) - padding : data.length;
      write({ kind: "ws_in", t: Date.now(), id: params.requestId, bytes, binary });
      break;
    }
    default:
      break;
  }
});

await new Promise((resolve, reject) => {
  socket.addEventListener("open", resolve, { once: true });
  socket.addEventListener("error", reject, { once: true });
});
const attached = await send("Target.attachToTarget", { targetId: target, flatten: true });
sessionId = attached.sessionId;
await send("Network.enable", { maxTotalBufferSize: 0, maxResourceBufferSize: 0 }, sessionId);
if (disableCache) await send("Network.setCacheDisabled", { cacheDisabled: true }, sessionId);
// A cold run also forgets the page's persistent asset store (IndexedDB /
// Cache Storage) for that origin, so every byte must come from the network.
const clearOrigin = option("--clear-origin");
if (clearOrigin) {
  await send(
    "Storage.clearDataForOrigin",
    { origin: clearOrigin, storageTypes: "indexeddb,cache_storage,service_workers" },
    sessionId,
  );
}
if (process.argv.includes("--silent-storage")) {
  await send("Page.enable", {}, sessionId);
  await send(
    "Page.addScriptToEvaluateOnNewDocument",
    { source: "IDBFactory.prototype.open=function(){window.xlqySilentOpens=(window.xlqySilentOpens||0)+1;"
        + "return Object.create(IDBOpenDBRequest.prototype,Object.fromEntries("
        + "['onsuccess','onerror','onupgradeneeded'].map(k=>[k,{value:null,writable:true}])));};" },
    sessionId,
  );
}
write({ ready: true, t: Date.now(), target, disable_cache: disableCache });

function stop() {
  out.end(() => {
    try {
      socket.close();
    } catch {}
    process.exit(0);
  });
}
process.on("SIGTERM", stop);
process.on("SIGINT", stop);
socket.addEventListener("close", stop);
