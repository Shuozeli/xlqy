#!/usr/bin/env node
import { Worker } from 'node:worker_threads';
import { execSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '../..');
const FACADE_DIR = path.join(REPO_ROOT, 'web-companion/src/generated/facade');

const MODE = process.env.MODE ?? 'combat'; // 'login-burst' | 'combat'
const BOTS = Number(process.env.BOTS ?? 1000);
const WORKERS = Math.min(Number(process.env.WORKERS ?? 8), BOTS);
const DURATION_SECS = Number(process.env.DURATION_SECS ?? 60);
const BATCH_SIZE = Number(process.env.BATCH_SIZE ?? (MODE === 'login-burst' ? 25 : 5));
const STAGGER_MS = Number(process.env.STAGGER_MS ?? (MODE === 'login-burst' ? 50 : 250));
const TICK_MS = Number(process.env.TICK_MS ?? 250);
const URL = process.env.WS_URL ?? 'ws://127.0.0.1:17003/ws';
const CONTAINER = process.env.DOCKER_CONTAINER ?? 'xlqy-stress-server';
const DOCKER = process.env.DOCKER_BIN ?? 'docker';

const workerStats = new Map();
const workers = [];
const perWorker = Math.ceil(BOTS / WORKERS);

console.log(
  `[loadtest] mode=${MODE} bots=${BOTS} workers=${WORKERS} duration=${DURATION_SECS}s batch=${BATCH_SIZE}/${STAGGER_MS}ms url=${URL}`
);

for (let w = 0; w < WORKERS; w++) {
  const startId = w * perWorker + 1;
  const count = Math.min(perWorker, BOTS - w * perWorker);
  if (count <= 0) break;
  const worker = new Worker(path.join(__dirname, 'wasm_worker.mjs'), {
    workerData: {
      facadeDir: FACADE_DIR,
      url: URL,
      mode: MODE,
      startId,
      count,
      batchSize: BATCH_SIZE,
      staggerMs: STAGGER_MS,
      tickMs: TICK_MS,
    },
  });
  worker.on('message', (msg) => {
    if (msg.type === 'stats' || msg.type === 'stopped') {
      workerStats.set(w, msg.stats);
    }
  });
  worker.on('error', (err) => console.error(`[worker ${w}] error:`, err));
  workers.push(worker);
}

function sumStats() {
  const s = {
    started: 0,
    open: 0,
    authed: 0,
    inWorld: 0,
    fighting: 0,
    closed: 0,
    errors: 0,
    rxFrames: 0,
    txFrames: 0,
  };
  for (const ws of workerStats.values()) {
    for (const k of Object.keys(s)) s[k] += ws[k];
  }
  return s;
}

function dockerStats() {
  try {
    return execSync(
      `${DOCKER} stats --no-stream --format "cpu={{.CPUPerc}} mem={{.MemUsage}} ({{.MemPerc}}) pids={{.PIDs}}" ${CONTAINER}`,
      { encoding: 'utf8', timeout: 4000 }
    ).trim();
  } catch {
    return 'docker-stats-unavailable';
  }
}

const t0 = Date.now();
const monitor = setInterval(() => {
  const elapsed = ((Date.now() - t0) / 1000).toFixed(0);
  const s = sumStats();
  console.log(
    `[t=${elapsed}s] started=${s.started} open=${s.open} authed=${s.authed} inWorld=${s.inWorld} fighting=${s.fighting} closed=${s.closed} err=${s.errors} rx=${s.rxFrames} tx=${s.txFrames} | ${dockerStats()}`
  );
}, 5000);

setTimeout(() => {
  clearInterval(monitor);
  for (const w of workers) w.postMessage('stop');
  setTimeout(() => {
    const s = sumStats();
    console.log('[loadtest] FINAL:', JSON.stringify(s));
    try {
      const oom = execSync(
        `${DOCKER} inspect ${CONTAINER} --format "OOMKilled={{.State.OOMKilled}} ExitCode={{.State.ExitCode}} Status={{.State.Status}}"`,
        { encoding: 'utf8', timeout: 4000 }
      ).trim();
      console.log('[loadtest] CONTAINER:', oom);
    } catch {}
    process.exit(0);
  }, 2000);
}, DURATION_SECS * 1000);
