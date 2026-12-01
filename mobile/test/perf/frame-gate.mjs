// Browser-tier frame gate of the mobile renderer (docs/mobile-redesign.md §6.7, §8).
// Drives the built spike page (mobile/dist/spike.html, served by any static
// file server) in a Chrome reachable over CDP, emulating a Pixel 10a
// (915x412 CSS, DPR 2.625, touch, Android UA) at CPU throttle x1/x4/x6,
// against a live local server started with --debug-simulation, and prints
// frame p50/p90/p99, the share of frames over 33 ms and long tasks.
//
//   XLQY_PAGE=http://<host>:<port>  XLQY_WS=ws://<host>:<port>/ws  XLQY_HTTP=http://<host>:<port> \
//   XLQY_LOGIN='xlqy-login-v1\n<account>\n<character>\n<resume token>' CHAR=<character> \
//   node test/perf/frame-gate.mjs
//
// Test accounts only: the login is a resume token of a throwaway account.
// The report is a test-only JSON file (XLQY_REPORT), never served.
import { writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';

const PAGE = process.env.XLQY_PAGE;
const WS = process.env.XLQY_WS;
const HTTP = process.env.XLQY_HTTP;
const CDP = process.env.XLQY_CDP || 'http://127.0.0.1:9222';
const CHAR = process.env.CHAR;
if (!PAGE || !WS || !HTTP || !CHAR || !process.env.XLQY_LOGIN) throw new Error('set XLQY_PAGE, XLQY_WS, XLQY_HTTP, XLQY_LOGIN and CHAR');
const CPUS = (process.env.CPUS || '1,4,6').split(',').map(Number);
const MEASURE_MS = Number(process.env.MEASURE_MS || 8000);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const ver = await (await fetch(`${CDP}/json/version`)).json();
const ws = new WebSocket(ver.webSocketDebuggerUrl);
await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
let nextId = 1;
const pending = new Map();
const handlers = new Map();
ws.onmessage = (ev) => {
  const msg = JSON.parse(ev.data);
  if (msg.id && pending.has(msg.id)) {
    const { resolve, reject } = pending.get(msg.id);
    pending.delete(msg.id);
    msg.error ? reject(new Error(JSON.stringify(msg.error))) : resolve(msg.result);
  } else if (msg.method) handlers.get(msg.method)?.(msg.params, msg.sessionId);
};
const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
  const id = nextId++;
  pending.set(id, { resolve, reject });
  ws.send(JSON.stringify({ id, method, params, sessionId }));
});


function gpuProcess() {
  try {
    const out = execFileSync('ps', ['-axo', 'pid=,rss=,command='], { encoding: 'utf8' });
    const profile = process.env.XLQY_GPU_PROCESS_MATCH || '';
    const line = out.split('\n').find((l) => l.includes('type=gpu-process') && l.includes(profile));
    if (!line) return null;
    const [pid, rss] = line.trim().split(/\s+/);
    let footprint = null;
    try {
      const fp = execFileSync('footprint', [pid], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
      const m = fp.match(/Footprint:\s+([\d.]+)\s*(KB|MB|GB)/);
      if (m) footprint = Number(m[1]) * ({ KB: 1 / 1024, MB: 1, GB: 1024 }[m[2]]);
    } catch { /* footprint unavailable */ }
    return { pid: Number(pid), rssMB: Number(rss) / 1024, footprintMB: footprint };
  } catch { return null; }
}

function stats(frames) {
  const f = [...frames].sort((a, b) => a - b);
  if (!f.length) return { n: 0 };
  const q = (p) => f[Math.min(f.length - 1, Math.floor(p * f.length))];
  const total = frames.reduce((a, b) => a + b, 0);
  const over33 = frames.filter((x) => x > 33.4).length;
  return { n: f.length, fps: +(1000 * f.length / total).toFixed(1), p50: +q(0.5).toFixed(1), p90: +q(0.9).toFixed(1), p99: +q(0.99).toFixed(1), max: +f[f.length - 1].toFixed(0), over33pct: +(100 * over33 / f.length).toFixed(2) };
}

const gpu0 = gpuProcess();
const { browserContextId } = await send('Target.createBrowserContext', { disposeOnDetach: true });
const { targetId } = await send('Target.createTarget', { url: 'about:blank', browserContextId, newWindow: true });
const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
const s = (m, p) => send(m, p, sessionId);
const evalJs = async (expr) => {
  const r = await s('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(JSON.stringify(r.exceptionDetails).slice(0, 500));
  return r.result.value;
};
const results = { runs: [] };
try {
  await s('Page.enable');
  await s('Runtime.enable');
  await s('Network.enable');
  await s('Network.setCacheDisabled', { cacheDisabled: true });
  await s('Performance.enable');
  await s('Emulation.setDeviceMetricsOverride', { width: 915, height: 412, deviceScaleFactor: 2.625, mobile: true, screenOrientation: { type: 'landscapePrimary', angle: 90 } });
  await s('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  await s('Emulation.setUserAgentOverride', { userAgent: 'Mozilla/5.0 (Linux; Android 17; Pixel 10a; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/152.0.0.0 Mobile Safari/537.36' });
  const url = `${PAGE}/spike.html?ws-url=${encodeURIComponent(WS)}&hud=0${process.env.SPIKE_QS || ''}`;
  await s('Page.navigate', { url });
  {
    for (let i = 0; i < 80; i += 1) { if (await evalJs('Boolean(window.__m0)').catch(() => false)) break; await sleep(250); }
    const ok = await evalJs(`window.__m0.enter(${JSON.stringify(process.env.XLQY_LOGIN.replace(/\\n/g, '\n'))}, ${JSON.stringify(CHAR)}, 0)`);
    if (!ok) throw new Error('spike: did not enter the world');
  }
  await sleep(3000);
  if (process.env.DEBUG_LOGIN) {
    const dbg = 'window.__m0.driver';
    console.log('login state', JSON.stringify(await evalJs(`(() => { const v = ${dbg}.snapshot.view; return { screen: v.screen, status: v.status, chars: (v.characters || []).map((c) => c.name), error: v.error, conn: ${dbg}.snapshot.connected }; })()`)));
  }
  const heroExpr = '(() => { const p = window.__m0.driver.snapshot.scene.player; return { x: p.x, y: p.y, map: window.__m0.driver.snapshot.view.sheet?.map }; })()';
  const me = await evalJs(heroExpr);
  const spawn = async (name, count, dx, dy, reset) => {
    const res = await fetch(`${HTTP}/debug/simulation/combat/showcase?map=${encodeURIComponent(me.map || '杭州城')}&name=${encodeURIComponent(name)}&x=${me.x + dx}&y=${me.y + dy}&count=${count}&reset=${reset}`, { method: 'POST' });
    return `${name}x${count}:${res.status}`;
  };
  const spec = (process.env.SPAWN || '山鸡:20:220:60;蝙蝠:12:-240:40;万年树妖:4:60:-150').split(';').map((x) => x.split(':'));
  const spawned = [];
  for (const [i, [name, count, dx, dy]] of spec.entries()) spawned.push(await spawn(name, Number(count), Number(dx), Number(dy), i === 0));
  results.hero = me;
  results.spawned = spawned;
  await sleep(Number(process.env.WARMUP_MS || 8000)); // map frame, pages, chunks, first decodes
  const actorCount = await evalJs('window.__m0.driver.snapshot.scene.entities.length');
  results.entities = actorCount;
  for (const cpu of CPUS) {
    await s('Emulation.setCPUThrottlingRate', { rate: cpu });
    await sleep(2500);
    await evalJs('window.__m0.perf.reset(); 0');
    await sleep(MEASURE_MS);
    const r = await evalJs('({ frames: window.__m0.perf.frames, render: window.__m0.perf.renderMs, long: window.__m0.perf.long, st: window.__m0.stats(), heap: performance.memory ? performance.memory.usedJSHeapSize : 0 })');
    const metrics = await s('Performance.getMetrics');
    const m = Object.fromEntries(metrics.metrics.map((x) => [x.name, x.value]));
    const run = {
      cpu,
      frame: stats(r.frames),
      longTasks: { n: r.long.length, totalMs: Math.round(r.long.reduce((a, b) => a + b, 0)), maxMs: Math.round(Math.max(0, ...r.long)) },
      jsHeapMB: +(m.JSHeapUsedSize / 1048576).toFixed(1),
      gpuProcess: gpuProcess(),
    };
    if (r.render) run.renderJs = stats(r.render);
    if (r.st) run.renderer = r.st;
    if (r.canvas) run.canvas = r.canvas;
    results.runs.push(run);
    console.log(JSON.stringify({ cpu, frame: run.frame, longTasks: run.longTasks, renderJs: run.renderJs && { p50: run.renderJs.p50, p90: run.renderJs.p90 }, heap: run.jsHeapMB, gpu: run.gpuProcess }));
  }
  if (process.env.WALK === '1') {
    // Walk across the city at the last CPU rate: chunk baking + page streaming under motion.
    await evalJs('window.__m0.perf.reset(); 0');
    const drv = 'window.__m0.driver';
    const here = await evalJs(heroExpr);
    // Several legs so the walk keeps going even when one target is blocked.
    for (const [dx, dy] of JSON.parse(process.env.WALK_LEGS || '[[900,300],[-900,300],[900,-300],[-900,-300]]')) {
      await evalJs(`${drv}.act((f) => f.walk_to_pos(${here.x + dx}, ${here.y + dy}))`);
      await sleep(MEASURE_MS / 4);
    }
    me.x = here.x; me.y = here.y;
    const r = await evalJs('(() => { const p = window.__m0.driver.snapshot.scene.player; return { frames: window.__m0.perf.frames, long: window.__m0.perf.long, st: window.__m0.stats(), p: { x: p.x, y: p.y } }; })()');
    results.walk = { cpu: CPUS[CPUS.length - 1], frame: stats(r.frames), longTasks: { n: r.long.length, totalMs: Math.round(r.long.reduce((a, b) => a + b, 0)) }, moved: Math.round(Math.hypot(r.p.x - me.x, r.p.y - me.y)), renderer: r.st };
    console.log('walk', JSON.stringify({ frame: results.walk.frame, longTasks: results.walk.longTasks, moved: results.walk.moved }));
  }
  results.gpuBefore = gpu0;
  if (process.env.SHOT) {
    const shot = await s('Page.captureScreenshot', { format: 'png' });
    writeFileSync(process.env.SHOT, Buffer.from(shot.data, 'base64'));
  }
} finally {
  if (process.env.XLQY_REPORT) writeFileSync(process.env.XLQY_REPORT, JSON.stringify(results, null, 1));
  const gate = results.runs.find((r) => r.cpu === 4);
  if (gate) console.log(`gate x4: p90 ${gate.frame.p90} ms (<= 20), over 33 ms ${gate.frame.over33pct}% (< 2): ${gate.frame.p90 <= 20 && gate.frame.over33pct < 2 ? 'PASS' : 'FAIL'}`);
  try { await send('Target.closeTarget', { targetId }); } catch {}
  try { await send('Target.disposeBrowserContext', { browserContextId }); } catch {}
  ws.close();
}
process.exit(0);
