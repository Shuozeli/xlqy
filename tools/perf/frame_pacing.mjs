#!/usr/bin/env node
// Frame-pacing probe for the desktop (Electron) and web clients.
//
// Attaches to a running game page over the Chrome DevTools Protocol, injects a
// requestAnimationFrame interval recorder plus a long-task observer, drives a
// fixed scenario through window.xlqy_cmd, and prints per-phase frame-time
// statistics as JSON. It needs no client change, so the same script measures
// an old build and a new one.
//
//   # Electron (development shell), DevTools on a loopback port:
//   XLQY_MODE=offline XLQY_TEST_ACCOUNT=perf1 XLQY_TEST_CHAR=云游侠 \
//     pnpm exec electron . --remote-debugging-port=9334
//   node tools/perf/frame_pacing.mjs --port 9334 --out /tmp/run.json
//
// Phases (each measured separately):
//   idle   standing still in the starting map
//   walk   long walks to points the client has not drawn yet
//   enter_map  (with --portal) the first seconds on a new map
//   fight  attacking the nearest monsters, recast every few seconds
//
// Options: --port <n> (default 9334), --host <h> (default 127.0.0.1),
//          --idle <s> --walk <s> --fight <s> (phase lengths), --out <file>,
//          --walk-to <x,y> (one long walk that ends on arrival),
//          --home <x,y> (spawn point; skips the render report, see below),
//          --cap <fps> (frame cap for this page; builds with 帧率上限),
//          --throttle <n> (CPU slowdown factor, emulates a weaker PC),
//          --portal <region id> (map change before the fight; needs a
//          debug-simulation page), --enter <s> (map-change phase length).

import { writeFileSync } from "node:fs";

const args = Object.fromEntries(
  process.argv.slice(2).reduce((acc, arg, i, all) => {
    if (arg.startsWith("--")) acc.push([arg.slice(2), all[i + 1]]);
    return acc;
  }, []),
);
const host = args.host ?? "127.0.0.1";
const port = Number(args.port ?? 9334);
const phaseSeconds = {
  idle: Number(args.idle ?? 10),
  walk: Number(args.walk ?? 45),
  fight: Number(args.fight ?? 30),
};
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function pageTarget() {
  for (let attempt = 0; attempt < 120; attempt += 1) {
    try {
      const list = await (await fetch(`http://${host}:${port}/json`)).json();
      const page = list.find((t) => t.type === "page" && /index\.html/.test(t.url));
      if (page) return page;
    } catch {
      // DevTools not up yet.
    }
    await sleep(1000);
  }
  throw new Error("no game page on the DevTools port");
}

function connect(wsUrl) {
  const ws = new WebSocket(wsUrl);
  let nextId = 1;
  const waiting = new Map();
  ws.addEventListener("message", (event) => {
    const msg = JSON.parse(event.data);
    if (msg.id && waiting.has(msg.id)) {
      waiting.get(msg.id)(msg);
      waiting.delete(msg.id);
    }
  });
  const ready = new Promise((resolve, reject) => {
    ws.addEventListener("open", resolve, { once: true });
    ws.addEventListener("error", reject, { once: true });
  });
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      const id = nextId++;
      waiting.set(id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });
  const evaluate = async (expression) => {
    const reply = await send("Runtime.evaluate", {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (reply.result?.exceptionDetails) {
      throw new Error(reply.result.exceptionDetails.exception?.description ?? "evaluate failed");
    }
    return reply.result?.result?.value;
  };
  return { ready, send, evaluate, close: () => ws.close() };
}

const PROBE = `(() => {
  if (window.__xlqyPacing) return true;
  const probe = { deltas: [], longTasks: [], last: 0, running: true };
  const tick = (now) => {
    if (probe.last) probe.deltas.push(now - probe.last);
    probe.last = now;
    if (probe.running) requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  try {
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) probe.longTasks.push(entry.duration);
    }).observe({ type: "longtask", buffered: false });
  } catch (error) {
    probe.longTaskError = String(error);
  }
  probe.take = () => {
    const out = { deltas: probe.deltas, longTasks: probe.longTasks };
    probe.deltas = [];
    probe.longTasks = [];
    probe.legFrom = 0;
    return out;
  };
  window.__xlqyPacing = probe;
  return true;
})()`;

function percentile(sorted, p) {
  if (!sorted.length) return 0;
  return sorted[Math.min(sorted.length - 1, Math.floor((p / 100) * sorted.length))];
}

function summarize({ deltas, longTasks }) {
  const sorted = [...deltas].sort((a, b) => a - b);
  const total = deltas.reduce((a, b) => a + b, 0);
  // The refresh interval is the median frame on an idle-capable display.
  const vsync = percentile(sorted, 50);
  const over = (ms) => deltas.filter((d) => d > ms).length;
  // Time lost to late frames: anything beyond one refresh interval.
  const lostMs = deltas.reduce((sum, d) => sum + (d > vsync * 1.5 ? d - vsync : 0), 0);
  const round = (v) => Math.round(v * 10) / 10;
  return {
    frames: deltas.length,
    seconds: round(total / 1000),
    fps: round(deltas.length / (total / 1000 || 1)),
    p50_ms: round(vsync),
    p95_ms: round(percentile(sorted, 95)),
    p99_ms: round(percentile(sorted, 99)),
    max_ms: round(sorted[sorted.length - 1] ?? 0),
    late_frames: over(vsync * 1.5),
    over_33ms: over(33.4),
    over_50ms: over(50),
    over_100ms: over(100),
    lost_ms_per_s: round(lostMs / (total / 1000 || 1)),
    long_tasks: longTasks.length,
    long_task_max_ms: round(Math.max(0, ...longTasks)),
    long_task_total_ms: round(longTasks.reduce((a, b) => a + b, 0)),
  };
}

async function main() {
  const target = await pageTarget();
  const page = connect(target.webSocketDebuggerUrl);
  await page.ready;
  // The render report is rebuilt on request, so ask twice a frame apart.
  const state = async () => {
    try {
      await page.evaluate("window.xlqy_render && window.xlqy_render()");
      await sleep(100);
      const report = JSON.parse(await page.evaluate("window.xlqy_render ? window.xlqy_render() : '{}'"));
      return {
        map: report.map_name ?? "",
        x: report.camera?.player_x,
        y: report.camera?.player_y,
        entities: report.entities ?? [],
      };
    } catch {
      return { map: "", entities: [] };
    }
  };
  // --home x,y: the spawn point (from the server's presence log line).
  // Then the script never asks for the render report: once requested, the
  // client rebuilds it every frame, which would distort the measurement.
  // Without it the report gives the map and position (fight phase too).
  const quiet = Boolean(args.home);
  let world = {};
  if (quiet) {
    const [x, y] = args.home.split(",").map(Number);
    world = { map: args.map ?? "", x, y, entities: [] };
  } else {
    for (let attempt = 0; attempt < 180; attempt += 1) {
      world = await state();
      if (world.map && Number.isFinite(world.x)) break;
      await sleep(1000);
    }
    if (!world.map) throw new Error("character never entered the map");
  }
  // Let the first map load settle before measuring.
  await sleep(12_000);
  // --throttle <n>: slow the page's main thread n times (a weaker PC).
  if (args.throttle) {
    await page.send("Emulation.setCPUThrottlingRate", { rate: Number(args.throttle) });
  }
  // --cap <fps>: the page's frame cap (window.xlqy_frame_cap, at most 60).
  if (args.cap !== undefined) {
    await page.evaluate(`window.xlqy_frame_cap && window.xlqy_frame_cap(${Number(args.cap)})`);
  }
  await page.evaluate(PROBE);
  const result = { map: world.map, phases: {} };
  const measure = async (name, seconds, drive) => {
    await page.evaluate("window.__xlqyPacing.take()");
    const end = Date.now() + seconds * 1000;
    await drive(end);
    const raw = await page.evaluate("window.__xlqyPacing.take()");
    result.phases[name] = summarize(raw);
    console.error(`${name}: ${JSON.stringify(result.phases[name])}`);
  };

  await measure("idle", phaseSeconds.idle, async (end) => {
    while (Date.now() < end) await sleep(250);
  });

  const home = { x: world.x, y: world.y };
  const legs = [
    [1400, 0], [1400, 700], [0, 700], [-1400, 700], [-1400, 0],
    [-1400, -700], [0, -700], [1400, -700], [0, 0],
  ];
  // --walk-to x,y: one long walk (re-issued every few seconds) that ends on
  // arrival; otherwise a loop of legs around the starting point.
  const walkTo = args["walk-to"]?.split(",").map(Number);
  // --profile <file>: a sampling CPU profile of the walk (open it in the
  // DevTools Performance panel; WASM names need a keep-debug build).
  if (args.profile) {
    await page.send("Profiler.enable");
    await page.send("Profiler.setSamplingInterval", { interval: 200 });
    await page.send("Profiler.start");
  }
  // Per-leg log: where the hitches happened.
  result.legs = [];
  await measure("walk", phaseSeconds.walk, async (end) => {
    let leg = 0;
    while (Date.now() < end) {
      let tx;
      let ty;
      if (walkTo) {
        [tx, ty] = walkTo;
      } else {
        const [dx, dy] = legs[leg % legs.length];
        leg += 1;
        tx = Math.max(0, home.x + dx);
        ty = Math.max(0, home.y + dy);
      }
      await page.evaluate(`window.xlqy_cmd("walk ${tx} ${ty}")`);
      const legEnd = Math.min(end, Date.now() + 6000);
      while (Date.now() < legEnd) await sleep(250);
      const late = await page.evaluate(
        "(() => { const p = window.__xlqyPacing; const n = p.deltas.length; const from = p.legFrom ?? 0; p.legFrom = n; return p.deltas.slice(from).filter((d) => d > 33.4).map((d) => Math.round(d)); })()",
      );
      const here = quiet ? { map: world.map, x: tx, y: ty } : await state();
      result.legs.push({ map: here.map, x: Math.round(here.x), y: Math.round(here.y), late });
      if (walkTo) {
        result.walk_end = { x: Math.round(here.x), y: Math.round(here.y) };
        if (!quiet && Math.hypot(here.x - tx, here.y - ty) < 60) break;
      }
    }
  });

  if (args.profile) {
    const { result: profile } = await page.send("Profiler.stop");
    writeFileSync(args.profile, JSON.stringify(profile.profile));
  }

  if (args.portal) {
    // Map change: the portal command (debug-simulation pages only), then
    // the new map's first seconds while its images load.
    await measure("enter_map", Number(args.enter ?? 15), async (end) => {
      await page.evaluate(`window.xlqy_cmd(${JSON.stringify(`portal ${args.portal}`)})`);
      while (Date.now() < end) await sleep(250);
    });
    const there = await state();
    result.field_map = there.map;
  }

  if (!quiet) await measure("fight", phaseSeconds.fight, async (end) => {
    while (Date.now() < end) {
      const now = await state();
      const me = Number.isFinite(now.x) ? now : home;
      const enemies = (now.entities ?? [])
        .filter((e) => e.kind === "enemy" && (e.hp ?? 1) > 0)
        .sort((a, b) => Math.hypot(a.x - me.x, a.y - me.y) - Math.hypot(b.x - me.x, b.y - me.y));
      if (enemies[0]) {
        await page.evaluate(`window.xlqy_cmd(${JSON.stringify(`attacknow ${enemies[0].id}`)})`);
      }
      const stepEnd = Math.min(end, Date.now() + 3000);
      while (Date.now() < stepEnd) await sleep(250);
    }
  });

  if (!quiet) {
    const after = await state();
    result.enemies_seen = (after.entities ?? []).filter((e) => e.kind === "enemy").length;
  }
  page.close();
  const json = JSON.stringify(result, null, 2);
  if (args.out) writeFileSync(args.out, json);
  console.log(json);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
